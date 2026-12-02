use std::collections::hash_map::DefaultHasher;
use std::{
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    time::Duration,
};

use futures_util::StreamExt;
use reqwest::header::{HeaderMap, CONTENT_RANGE, ETAG, IF_RANGE, LAST_MODIFIED, LOCATION, RANGE};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::{
    fs,
    io::{AsyncSeekExt, AsyncWriteExt},
    sync::mpsc::UnboundedSender,
};
use tokio_util::sync::CancellationToken;

use crate::net::{build_client, TransferOptions};
use crate::url_policy::validate_download_url_with_policy;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumeProgress {
    pub received_bytes: u64,
    pub total_bytes: Option<u64>,
    pub resumed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumeSummary {
    pub destination: PathBuf,
    pub received_bytes: u64,
    pub total_bytes: Option<u64>,
    pub resumed: bool,
}

#[derive(Debug, Error)]
pub enum ResumeError {
    #[error(transparent)]
    Url(#[from] crate::UrlPolicyError),
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("destination has no parent directory")]
    MissingParent,
    #[error("destination already exists: {0}")]
    DestinationExists(PathBuf),
    #[error("download was cancelled; partial data was retained")]
    Cancelled,
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("server returned unsuccessful status: {0}")]
    HttpStatus(reqwest::StatusCode),
    #[error("redirect target violates URL policy: {0}")]
    InvalidRedirect(String),
    #[error("server returned an invalid Content-Range for the requested offset")]
    InvalidContentRange,
    #[error("server validator changed; partial data was discarded")]
    ValidatorChanged,
    #[error("received byte count did not match the expected length")]
    LengthMismatch,
    #[error("resume metadata is invalid; partial data was discarded")]
    InvalidMetadata,
}

#[derive(Debug, Serialize, Deserialize)]
struct ResumeMetadata {
    url: String,
    etag: Option<String>,
    last_modified: Option<String>,
    total_bytes: Option<u64>,
}

fn sidecar_paths(destination: &Path, input_url: &str) -> Result<(PathBuf, PathBuf), ResumeError> {
    let parent = destination.parent().ok_or(ResumeError::MissingParent)?;
    let name = destination
        .file_name()
        .and_then(|v| v.to_str())
        .unwrap_or("download");
    let mut hasher = DefaultHasher::new();
    input_url.hash(&mut hasher);
    let key = format!("{:016x}", hasher.finish());
    Ok((
        parent.join(format!(".{name}.{key}.nova-part")),
        parent.join(format!(".{name}.{key}.nova-meta")),
    ))
}

fn header_text(headers: &HeaderMap, name: reqwest::header::HeaderName) -> Option<String> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
}

fn strong_etag(value: Option<String>) -> Option<String> {
    value.filter(|tag| !tag.trim_start().starts_with("W/"))
}

fn parse_content_range(value: &str) -> Option<(u64, u64, Option<u64>)> {
    let value = value.strip_prefix("bytes ")?;
    let (range, total) = value.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    let start: u64 = start.parse().ok()?;
    let end: u64 = end.parse().ok()?;
    if end < start {
        return None;
    }
    Some((
        start,
        end,
        if total == "*" {
            None
        } else {
            Some(total.parse().ok()?)
        },
    ))
}

#[derive(Debug, Clone)]
pub struct RetryPolicy {
    pub max_attempts: u32,
    pub initial_delay: Duration,
    pub max_delay: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            initial_delay: Duration::from_secs(1),
            max_delay: Duration::from_secs(20),
        }
    }
}

fn is_retryable(error: &ResumeError) -> bool {
    match error {
        ResumeError::Http(error) => error.is_timeout() || error.is_connect() || error.is_body(),
        ResumeError::HttpStatus(status) => {
            *status == reqwest::StatusCode::REQUEST_TIMEOUT
                || *status == reqwest::StatusCode::TOO_MANY_REQUESTS
                || status.is_server_error()
        }
        _ => false,
    }
}

/// Retries transient network/server failures with bounded exponential backoff.
/// Each attempt re-enters the validator-aware resume path; unsafe partial data is never appended.
pub async fn download_with_retry(
    input_url: &str,
    destination: impl AsRef<Path>,
    progress: Option<UnboundedSender<ResumeProgress>>,
    cancellation: CancellationToken,
    policy: RetryPolicy,
) -> Result<ResumeSummary, ResumeError> {
    download_with_retry_with_options(
        input_url,
        destination,
        progress,
        cancellation,
        policy,
        TransferOptions::default(),
    )
    .await
}

/// Same as [`download_with_retry`] with explicit transfer options.
pub async fn download_with_retry_with_options(
    input_url: &str,
    destination: impl AsRef<Path>,
    progress: Option<UnboundedSender<ResumeProgress>>,
    cancellation: CancellationToken,
    policy: RetryPolicy,
    options: TransferOptions,
) -> Result<ResumeSummary, ResumeError> {
    let attempts = policy.max_attempts.max(1);
    for attempt in 1..=attempts {
        match download_resumable_with_options(
            input_url,
            destination.as_ref(),
            progress.clone(),
            cancellation.clone(),
            options,
        )
        .await
        {
            Ok(summary) => return Ok(summary),
            Err(error) if attempt < attempts && is_retryable(&error) => {
                let multiplier = 1_u32 << attempt.saturating_sub(1).min(10);
                let delay = policy
                    .initial_delay
                    .saturating_mul(multiplier)
                    .min(policy.max_delay);
                tokio::select! {
                    _ = cancellation.cancelled() => return Err(ResumeError::Cancelled),
                    _ = tokio::time::sleep(delay) => {},
                }
            }
            Err(error) => return Err(error),
        }
    }
    unreachable!("max_attempts is normalized to at least one")
}

/// Resumable single-stream download. A partial file is retained on cancellation.
/// Resume is attempted only with a saved strong ETag or Last-Modified validator.
/// A server that ignores Range (200) safely restarts from byte zero.
pub async fn download_resumable(
    input_url: &str,
    destination: impl AsRef<Path>,
    progress: Option<UnboundedSender<ResumeProgress>>,
    cancellation: CancellationToken,
) -> Result<ResumeSummary, ResumeError> {
    download_resumable_with_options(
        input_url,
        destination,
        progress,
        cancellation,
        TransferOptions::default(),
    )
    .await
}

/// Same as [`download_resumable`] with explicit transfer options.
pub async fn download_resumable_with_options(
    input_url: &str,
    destination: impl AsRef<Path>,
    progress: Option<UnboundedSender<ResumeProgress>>,
    cancellation: CancellationToken,
    options: TransferOptions,
) -> Result<ResumeSummary, ResumeError> {
    let url = validate_download_url_with_policy(input_url, options.allow_loopback)?;
    let destination = destination.as_ref().to_path_buf();
    if fs::try_exists(&destination).await? {
        return Err(ResumeError::DestinationExists(destination));
    }
    let (part_path, metadata_path) = sidecar_paths(&destination, input_url)?;
    let mut metadata: Option<ResumeMetadata> = if fs::try_exists(&metadata_path).await? {
        match fs::read(&metadata_path)
            .await
            .ok()
            .and_then(|bytes| serde_json::from_slice::<ResumeMetadata>(&bytes).ok())
        {
            Some(value)
                if value.url == input_url
                    && (value.etag.is_some() || value.last_modified.is_some()) =>
            {
                Some(value)
            }
            _ => {
                let _ = fs::remove_file(&part_path).await;
                let _ = fs::remove_file(&metadata_path).await;
                None
            }
        }
    } else {
        None
    };

    let mut offset = if metadata.is_some() && fs::try_exists(&part_path).await? {
        fs::metadata(&part_path).await?.len()
    } else {
        metadata = None;
        let _ = fs::remove_file(&part_path).await;
        0
    };
    if offset == 0 {
        metadata = None;
    }

    let client = build_client(&options)?;

    let mut request = client.get(url);
    if offset > 0 {
        request = request.header(RANGE, format!("bytes={offset}-"));
        if let Some(tag) = metadata.as_ref().and_then(|m| m.etag.as_ref()) {
            request = request.header(IF_RANGE, tag);
        } else if let Some(modified) = metadata.as_ref().and_then(|m| m.last_modified.as_ref()) {
            request = request.header(IF_RANGE, modified);
        }
    }
    let response = tokio::select! {
        _ = cancellation.cancelled() => return Err(ResumeError::Cancelled),
        result = request.send() => result?,
    };
    validate_download_url_with_policy(response.url().as_str(), options.allow_loopback)
        .map_err(|e| ResumeError::InvalidRedirect(e.to_string()))?;

    let status = response.status();
    let response_length = response.content_length();
    let headers = response.headers().clone();
    let mut resumed = false;
    let total_bytes;
    if offset > 0 && status == reqwest::StatusCode::PARTIAL_CONTENT {
        let range = header_text(&headers, CONTENT_RANGE)
            .and_then(|v| parse_content_range(&v))
            .ok_or(ResumeError::InvalidContentRange)?;
        if range.0 != offset || range.1 < range.0 {
            return Err(ResumeError::InvalidContentRange);
        }
        let old = metadata.as_ref().ok_or(ResumeError::InvalidMetadata)?;
        let new_etag = header_text(&headers, ETAG);
        let new_modified = header_text(&headers, LAST_MODIFIED);
        if old
            .etag
            .as_ref()
            .is_some_and(|v| new_etag.as_ref().is_some_and(|n| n != v))
            || old
                .last_modified
                .as_ref()
                .is_some_and(|v| new_modified.as_ref().is_some_and(|n| n != v))
        {
            let _ = fs::remove_file(&part_path).await;
            let _ = fs::remove_file(&metadata_path).await;
            return Err(ResumeError::ValidatorChanged);
        }
        if let Some(total) = range.2 {
            if range.1.checked_add(1) != Some(total) {
                return Err(ResumeError::InvalidContentRange);
            }
        }
        total_bytes = range.2.or(old.total_bytes);
        resumed = true;
    } else if status == reqwest::StatusCode::OK {
        // Range was ignored or the server changed representation: never append a full 200 body.
        offset = 0;
        total_bytes = response.content_length();
        metadata = None;
    } else if status.is_redirection() {
        // A redirect response only reaches this point when the redirect policy
        // refused to follow it, i.e. the target violated the URL policy.
        // Valid redirects are always followed by the policy.
        let target = header_text(&headers, LOCATION).unwrap_or_else(|| "<unknown target>".into());
        return Err(ResumeError::InvalidRedirect(target));
    } else {
        return Err(ResumeError::HttpStatus(status));
    }

    let new_metadata = ResumeMetadata {
        url: input_url.to_owned(),
        etag: strong_etag(header_text(&headers, ETAG))
            .or_else(|| metadata.as_ref().and_then(|m| m.etag.clone())),
        last_modified: header_text(&headers, LAST_MODIFIED)
            .or_else(|| metadata.as_ref().and_then(|m| m.last_modified.clone())),
        total_bytes,
    };
    let serialized = serde_json::to_vec(&new_metadata).map_err(|_| ResumeError::InvalidMetadata)?;
    fs::write(&metadata_path, serialized).await?;

    // Open without truncating: a fresh download is truncated explicitly with
    // set_len(0) below, while a resume must keep the existing partial bytes
    // and seek to the end. `.truncate(false)` states that intent so clippy's
    // suspicious-open-options lint stays quiet without changing behavior.
    let mut output = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&part_path)
        .await?;
    if offset == 0 {
        output.set_len(0).await?;
    } else {
        output.seek(std::io::SeekFrom::End(0)).await?;
    }
    let mut received = offset;
    let mut stream = response.bytes_stream();
    loop {
        let next = tokio::select! {
            _ = cancellation.cancelled() => {
                output.flush().await?;
                output.sync_all().await?;
                return Err(ResumeError::Cancelled);
            },
            chunk = stream.next() => chunk,
        };
        let Some(chunk) = next else { break };
        let chunk = chunk?;
        if cancellation.is_cancelled() {
            output.flush().await?;
            output.sync_all().await?;
            return Err(ResumeError::Cancelled);
        }
        output.write_all(&chunk).await?;
        received = received.saturating_add(chunk.len() as u64);
        if let Some(tx) = &progress {
            let _ = tx.send(ResumeProgress {
                received_bytes: received,
                total_bytes,
                resumed,
            });
        }
    }
    output.flush().await?;
    output.sync_all().await?;
    drop(output);

    if let Some(expected) = total_bytes {
        if received != expected {
            return Err(ResumeError::LengthMismatch);
        }
    }
    if resumed {
        let expected_range_bytes = response_length.ok_or(ResumeError::InvalidContentRange)?;
        if received.saturating_sub(offset) != expected_range_bytes {
            return Err(ResumeError::LengthMismatch);
        }
    }
    if fs::try_exists(&destination).await? {
        return Err(ResumeError::DestinationExists(destination));
    }
    // Hard-link publication is atomic and fails rather than replacing an existing file.
    fs::hard_link(&part_path, &destination).await?;
    fs::remove_file(&part_path).await?;
    let _ = fs::remove_file(&metadata_path).await;
    Ok(ResumeSummary {
        destination,
        received_bytes: received,
        total_bytes,
        resumed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_content_ranges() {
        assert_eq!(
            parse_content_range("bytes 100-199/500"),
            Some((100, 199, Some(500)))
        );
        assert_eq!(
            parse_content_range("bytes 100-199/*"),
            Some((100, 199, None))
        );
    }

    #[test]
    fn rejects_malformed_content_ranges() {
        assert_eq!(parse_content_range("items 100-199/500"), None);
        assert_eq!(parse_content_range("bytes 199-100/500"), None);
        assert_eq!(parse_content_range("bytes */500"), None);
    }

    #[test]
    fn weak_etags_are_not_resume_validators() {
        assert_eq!(strong_etag(Some("W/\"weak\"".into())), None);
        assert_eq!(
            strong_etag(Some("\"strong\"".into())),
            Some("\"strong\"".into())
        );
    }
}
