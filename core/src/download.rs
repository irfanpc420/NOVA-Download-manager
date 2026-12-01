use std::path::{Path, PathBuf};

use futures_util::StreamExt;
use thiserror::Error;
use tokio::{io::AsyncWriteExt, sync::mpsc::UnboundedSender};
use url::Url;

use crate::validate_download_url;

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
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("server returned unsuccessful status: {0}")]
    HttpStatus(reqwest::StatusCode),
    #[error("redirect target violates URL policy: {0}")]
    InvalidRedirect(String),
    #[error("received byte count did not match Content-Length")]
    LengthMismatch,
}

/// Downloads one HTTP(S) resource into a temporary file in the destination directory.
/// The final name is published atomically without replacing an existing file.
pub async fn download_to_path(
    input_url: &str,
    destination: impl AsRef<Path>,
    progress: Option<UnboundedSender<DownloadProgress>>,
) -> Result<DownloadSummary, DownloadError> {
    let url = validate_download_url(input_url)?;
    let destination = destination.as_ref().to_path_buf();
    let parent = destination.parent().ok_or(DownloadError::MissingParent)?;

    if tokio::fs::try_exists(&destination).await? {
        return Err(DownloadError::DestinationExists(destination));
    }

    let temporary = tempfile::NamedTempFile::new_in(parent)?;
    let (file, temporary_path) = temporary.into_parts();
    let mut output = tokio::fs::File::from_std(file);

    let result = async {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() >= 10 {
                    return attempt.error("too many redirects");
                }
                match validate_download_url(attempt.url().as_str()) {
                    Ok(_) => attempt.follow(),
                    Err(_) => attempt.stop(),
                }
            }))
            .build()?;

        let response = client.get(url).send().await?;
        let final_url: &Url = response.url();
        validate_download_url(final_url.as_str())
            .map_err(|error| DownloadError::InvalidRedirect(error.to_string()))?;

        if !response.status().is_success() {
            return Err(DownloadError::HttpStatus(response.status()));
        }

        let total_bytes = response.content_length();
        let mut received_bytes = 0_u64;
        let mut stream = response.bytes_stream();

        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            output.write_all(&chunk).await?;
            received_bytes = received_bytes.saturating_add(chunk.len() as u64);
            if let Some(sender) = &progress {
                let _ = sender.send(DownloadProgress { received_bytes, total_bytes });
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
    }.await;

    drop(output);

    match result {
        Ok(summary) => {
            temporary_path.persist_noclobber(&destination)
                .map_err(|error| DownloadError::Io(error.error))?;
            Ok(summary)
        }
        Err(error) => {
            // TempPath removes the incomplete file on drop.
            drop(temporary_path);
            Err(error)
        }
    }
}
