use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt;
use thiserror::Error;
use tokio::{io::AsyncWriteExt, sync::mpsc::UnboundedSender};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::limits::{check_free_space, exceeded_limit, SPACE_CHECK_INTERVAL_BYTES};
use crate::net::{build_client, TransferOptions};
use crate::url_policy::validate_download_url_with_policy;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadProgress {
    pub received_bytes: u64,
    pub total_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadSummary {
    pub destination: PathBuf,
    pub received_bytes: u64,
    pub total_bytes: Option<u64>,
}

#[derive(Debug, Error)]
pub enum DownloadError {
    #[error(transparent)]
    Url(#[from] crate::UrlPolicyError),
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("destination has no parent directory")]
    MissingParent,
    #[error("destination already exists: {0}")]
    DestinationExists(PathBuf),
    #[error("download was cancelled")]
    Cancelled,
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("server returned unsuccessful status: {0}")]
    HttpStatus(reqwest::StatusCode),
    #[error("redirect target violates URL policy: {0}")]
    InvalidRedirect(String),
    #[error("received byte count did not match Content-Length")]
    LengthMismatch,
    #[error("transfer exceeds the configured size limit of {limit} bytes")]
    TransferTooLarge { limit: u64, total: Option<u64> },
    #[error("not enough free space: {needed} bytes needed, {available} bytes available")]
    InsufficientSpace { needed: u64, available: u64 },
    #[error("no data received for {0:?}; the transfer stalled")]
    IdleTimeout(Duration),
}

impl From<crate::limits::LimitsError> for DownloadError {
    fn from(error: crate::limits::LimitsError) -> Self {
        match error {
            crate::limits::LimitsError::InsufficientSpace { needed, available } => {
                DownloadError::InsufficientSpace { needed, available }
            }
            crate::limits::LimitsError::Io(error) => DownloadError::Io(error),
        }
    }
}

/// Convenience entry point for callers that do not need cancellation.
pub async fn download_to_path(
    input_url: &str,
    destination: impl AsRef<Path>,
    progress: Option<UnboundedSender<DownloadProgress>>,
) -> Result<DownloadSummary, DownloadError> {
    download_to_path_cancellable(input_url, destination, progress, CancellationToken::new()).await
}

/// Same as [`download_to_path`] with explicit transfer options.
pub async fn download_to_path_with_options(
    input_url: &str,
    destination: impl AsRef<Path>,
    progress: Option<UnboundedSender<DownloadProgress>>,
    options: TransferOptions,
) -> Result<DownloadSummary, DownloadError> {
    download_to_path_cancellable_with_options(
        input_url,
        destination,
        progress,
        CancellationToken::new(),
        options,
    )
    .await
}

/// Downloads into a temporary file. Cancellation discards the incomplete temporary file;
/// resumable pause is deliberately a separate feature requiring validator-backed range requests.
pub async fn download_to_path_cancellable(
    input_url: &str,
    destination: impl AsRef<Path>,
    progress: Option<UnboundedSender<DownloadProgress>>,
    cancellation: CancellationToken,
) -> Result<DownloadSummary, DownloadError> {
    download_to_path_cancellable_with_options(
        input_url,
        destination,
        progress,
        cancellation,
        TransferOptions::default(),
    )
    .await
}

pub async fn download_to_path_cancellable_with_options(
    input_url: &str,
    destination: impl AsRef<Path>,
    progress: Option<UnboundedSender<DownloadProgress>>,
    cancellation: CancellationToken,
    options: TransferOptions,
) -> Result<DownloadSummary, DownloadError> {
    let url = validate_download_url_with_policy(input_url, options.allow_loopback)?;
    let destination = destination.as_ref().to_path_buf();
    let parent = destination.parent().ok_or(DownloadError::MissingParent)?;

    if tokio::fs::try_exists(&destination).await? {
        return Err(DownloadError::DestinationExists(destination));
    }

    let temporary = tempfile::NamedTempFile::new_in(parent)?;
    let (file, temporary_path) = temporary.into_parts();
    let mut output = tokio::fs::File::from_std(file);

    let result = async {
        let client = build_client(&options)?;

        let response = tokio::select! {
            _ = cancellation.cancelled() => return Err(DownloadError::Cancelled),
            result = tokio::time::timeout(options.idle_timeout, client.get(url).send()) => match result {
                Ok(Ok(response)) => response,
                Ok(Err(error)) => return Err(error.into()),
                Err(_) => return Err(DownloadError::IdleTimeout(options.idle_timeout)),
            },
        };
        let final_url: &Url = response.url();
        validate_download_url_with_policy(final_url.as_str(), options.allow_loopback)
            .map_err(|error| DownloadError::InvalidRedirect(error.to_string()))?;

        if response.status().is_redirection() {
            // A redirect response only reaches this point when the redirect
            // policy refused to follow it, i.e. the target violated the URL
            // policy. Valid redirects are always followed by the policy.
            let target = response
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|value| value.to_str().ok())
                .unwrap_or("<unknown target>");
            return Err(DownloadError::InvalidRedirect(target.to_owned()));
        }

        if !response.status().is_success() {
            return Err(DownloadError::HttpStatus(response.status()));
        }

        let total_bytes = response.content_length();
        // Size policy: a known total above the configured cap is refused
        // before any byte is written. An unknown total is enforced as bytes
        // arrive, in the loop below.
        if let Some(limit) = exceeded_limit(total_bytes, 0, options.max_transfer_bytes) {
            return Err(DownloadError::TransferTooLarge {
                limit,
                total: total_bytes,
            });
        }
        // Preflight free-space check on the destination filesystem.
        check_free_space(&destination, total_bytes, options.free_space_reserve_bytes)?;

        let mut received_bytes = 0_u64;
        let mut stream = response.bytes_stream();
        let mut next_space_check_at = SPACE_CHECK_INTERVAL_BYTES;

        loop {
            let next = tokio::select! {
                _ = cancellation.cancelled() => return Err(DownloadError::Cancelled),
                chunk = tokio::time::timeout(options.idle_timeout, stream.next()) => match chunk {
                    Ok(chunk) => chunk,
                    Err(_) => return Err(DownloadError::IdleTimeout(options.idle_timeout)),
                },
            };
            let Some(chunk) = next else { break };
            let chunk = chunk?;
            tokio::select! {
                _ = cancellation.cancelled() => return Err(DownloadError::Cancelled),
                result = output.write_all(&chunk) => result?,
            }
            received_bytes = received_bytes.saturating_add(chunk.len() as u64);
            // Size policy for unknown totals: refuse as soon as the received
            // bytes pass the cap. The temporary file is discarded by the
            // caller, so nothing is left behind.
            if let Some(limit) =
                exceeded_limit(total_bytes, received_bytes, options.max_transfer_bytes)
            {
                return Err(DownloadError::TransferTooLarge {
                    limit,
                    total: total_bytes,
                });
            }
            // The disk can fill up mid-transfer; re-check free space as
            // bytes arrive instead of trusting the preflight check alone.
            if received_bytes >= next_space_check_at {
                check_free_space(
                    &destination,
                    total_bytes.map(|t| t.saturating_sub(received_bytes)),
                    options.free_space_reserve_bytes,
                )?;
                next_space_check_at = received_bytes.saturating_add(SPACE_CHECK_INTERVAL_BYTES);
            }
            if let Some(sender) = &progress {
                let _ = sender.send(DownloadProgress {
                    received_bytes,
                    total_bytes,
                });
            }
        }

        output.flush().await?;
        output.sync_all().await?;

        if let Some(expected) = total_bytes {
            if received_bytes != expected {
                return Err(DownloadError::LengthMismatch);
            }
        }

        Ok(DownloadSummary {
            destination: destination.clone(),
            received_bytes,
            total_bytes,
        })
    }
    .await;

    drop(output);

    match result {
        Ok(summary) => {
            temporary_path
                .persist_noclobber(&destination)
                .map_err(|error| DownloadError::Io(error.error))?;
            Ok(summary)
        }
        Err(error) => {
            drop(temporary_path);
            Err(error)
        }
    }
}
