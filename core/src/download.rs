use std::path::{Path, PathBuf};

use futures_util::StreamExt;
use thiserror::Error;
use tokio::{io::AsyncWriteExt, sync::mpsc::UnboundedSender};
use tokio_util::sync::CancellationToken;
use url::Url;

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
            response = client.get(url).send() => response?,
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
        let mut received_bytes = 0_u64;
        let mut stream = response.bytes_stream();

        loop {
            let next = tokio::select! {
                _ = cancellation.cancelled() => return Err(DownloadError::Cancelled),
                chunk = stream.next() => chunk,
            };
            let Some(chunk) = next else { break };
            let chunk = chunk?;
            tokio::select! {
                _ = cancellation.cancelled() => return Err(DownloadError::Cancelled),
                result = output.write_all(&chunk) => result?,
            }
            received_bytes = received_bytes.saturating_add(chunk.len() as u64);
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
