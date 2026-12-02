use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use futures_util::StreamExt;
use reqwest::header::{HeaderMap, CONTENT_RANGE, ETAG, IF_RANGE, LAST_MODIFIED, LOCATION, RANGE};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::{
    fs,
    io::{AsyncSeekExt, AsyncWriteExt},
    sync::mpsc::UnboundedSender,
};
use tokio_util::sync::CancellationToken;

use crate::limits::{check_free_space, exceeded_limit, SPACE_CHECK_INTERVAL_BYTES};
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
    #[error("transfer exceeds the configured size limit of {limit} bytes")]
    TransferTooLarge { limit: u64, total: Option<u64> },
    #[error("not enough free space: {needed} bytes needed, {available} bytes available")]
    InsufficientSpace { needed: u64, available: u64 },
    #[error("no data received for {0:?}; the transfer stalled")]
    IdleTimeout(Duration),
}

impl From<crate::limits::LimitsError> for ResumeError {
    fn from(error: crate::limits::LimitsError) -> Self {
        match error {
            crate::limits::LimitsError::InsufficientSpace { needed, available } => {
                ResumeError::InsufficientSpace { needed, available }
            }
            crate::limits::LimitsError::Io(error) => ResumeError::Io(error),
        }
    }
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
    let key = sidecar_key(input_url);
    Ok((
        parent.join(format!(".{name}.{key}.nova-part")),
        parent.join(format!(".{name}.{key}.nova-meta")),
    ))
}

/// Stable, explicitly versioned identity for a download's resume sidecars.
///
/// The previous scheme used `std::collections::hash_map::DefaultHasher`,
/// whose output is NOT guaranteed stable across Rust versions — a toolchain
/// upgrade could silently orphan (or, worse, mix up) resume state. This
/// scheme hashes the URL with SHA-256 and takes the first 8 bytes (16 hex
/// chars); the `v1-` prefix versions the scheme so a future change can tell
/// old sidecars apart from current ones. A collision only mixes up resume
/// state for two URLs sharing a destination name — it cannot corrupt the
/// file, because validators are still checked before any resume.
///
/// Migration: sidecars written by the DefaultHasher scheme have a bare
/// 16-hex-char key (no `v1-` prefix). They are NOT readable under the new
/// scheme — a download with an old partial simply starts from byte zero —
/// and `remove_legacy_sidecars` deletes them on the next resumable attempt
/// for the same destination name.
fn sidecar_key(input_url: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input_url.as_bytes());
    let digest = hasher.finalize();
    let hex: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
    format!("v1-{hex}")
}

/// Remove sidecars left by the pre-v1 identity scheme (DefaultHasher-based
/// 16-hex keys) for this destination name. They are identifiable because
/// the new scheme prefixes keys with `v1-`; a same-name download with a
/// different URL keeps its own current sidecar, so only unprefixed 16-hex
/// keys are removed. Legacy sidecars for other destination names are left
/// alone — they are cleaned when a download targets that name.
async fn remove_legacy_sidecars(destination: &Path) {
    let Some(parent) = destination.parent() else {
        return;
    };
    let Some(name) = destination.file_name().and_then(|v| v.to_str()) else {
        return;
    };
    let Ok(mut entries) = fs::read_dir(parent).await else {
        return;
    };
    let prefix = format!(".{name}.");
    while let Ok(Some(entry)) = entries.next_entry().await {
        let file_name = entry.file_name();
        let Some(file_name) = file_name.to_str() else {
            continue;
        };
        let Some(rest) = file_name.strip_prefix(&prefix) else {
            continue;
        };
        for suffix in [".nova-part", ".nova-meta"] {
            if let Some(key) = rest.strip_suffix(suffix) {
                if key.len() == 16 && key.bytes().all(|b| b.is_ascii_hexdigit()) {
                    let _ = fs::remove_file(entry.path()).await;
                }
            }
        }
    }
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

/// Parse `Content-Range: bytes */N` from a 416 (Range Not Satisfiable)
/// response, returning the server's total size N.
fn parse_unsatisfied_range(value: &str) -> Option<u64> {
    value.strip_prefix("bytes */")?.parse().ok()
}

/// Outcome of handling a 416 response to a resume request.
enum Range416 {
    /// The partial file was already complete; it was finalized.
    Finalized(ResumeSummary),
    /// Invalid partial state was discarded; the caller must restart from
    /// byte zero.
    Restart,
}

/// Handle a 416 (Range Not Satisfiable) response to a resume request.
///
/// A 416 means the saved offset is past the end of the server's current
/// representation. If the partial file is already exactly complete (its
/// length equals the total the server reports) and every validator saved
/// in the sidecar is present in the 416 response and equal to the saved
/// value, the download is finalized directly — this is the crash-recovery
/// case (all bytes arrived, finalization never ran). A stored validator
/// that the response omits or contradicts is treated the same as a
/// mismatch: the partial state is discarded so the next attempt restarts
/// cleanly from byte zero instead of finalizing bytes the server may no
/// longer serve. When no validators were ever stored (the server never
/// sent any), the length check alone finalizes, preserving crash recovery
/// for validator-less servers.
async fn handle_416(
    headers: &HeaderMap,
    metadata: &Option<ResumeMetadata>,
    part_path: &Path,
    metadata_path: &Path,
    destination: &Path,
) -> Result<Range416, ResumeError> {
    let total = header_text(headers, CONTENT_RANGE).and_then(|v| parse_unsatisfied_range(&v));
    let part_len = fs::metadata(part_path).await.map(|m| m.len()).unwrap_or(0);
    if total.is_some_and(|n| n == part_len) && part_len > 0 {
        let new_etag = header_text(headers, ETAG);
        let new_modified = header_text(headers, LAST_MODIFIED);
        // Strict validator match: every validator stored in the sidecar
        // must be present in the 416 response AND equal to the saved
        // value before the partial may be finalized. A response that
        // OMITS a stored validator proves nothing about the server's
        // current representation — the resource may have been replaced by
        // one that simply does not send that validator — so an omission
        // is treated exactly like a mismatch: discard the partial and
        // restart from byte zero. When no validators were ever stored
        // (the server never sent any), there is nothing to match
        // against and the length check alone finalizes; this preserves
        // crash recovery for validator-less servers.
        let validators_match = match metadata.as_ref() {
            None => true,
            Some(old) => {
                let etag_ok = match &old.etag {
                    None => true,
                    Some(saved) => new_etag.as_deref() == Some(saved.as_str()),
                };
                let modified_ok = match &old.last_modified {
                    None => true,
                    Some(saved) => new_modified.as_deref() == Some(saved.as_str()),
                };
                etag_ok && modified_ok
            }
        };
        if validators_match {
            if fs::try_exists(destination).await? {
                return Err(ResumeError::DestinationExists(destination.to_path_buf()));
            }
            fs::hard_link(part_path, destination).await?;
            fs::remove_file(part_path).await?;
            let _ = fs::remove_file(metadata_path).await;
            return Ok(Range416::Finalized(ResumeSummary {
                destination: destination.to_path_buf(),
                received_bytes: part_len,
                total_bytes: total,
                resumed: true,
            }));
        }
    }
    let _ = fs::remove_file(part_path).await;
    let _ = fs::remove_file(metadata_path).await;
    Ok(Range416::Restart)
}

/// Remove the resume sidecar files (`.nova-part` / `.nova-meta`) for a
/// download, so the next attempt starts cleanly from byte zero. Used by the
/// desktop UI/API ("retry fresh") and when a history row is removed. This
/// never touches the destination file itself: sidecars only exist for
/// incomplete transfers (they are removed when a download finalizes), so a
/// completed user file is never deleted by this function.
pub async fn discard_resume_state(
    destination: impl AsRef<Path>,
    input_url: &str,
) -> Result<(), ResumeError> {
    let (part_path, metadata_path) = sidecar_paths(destination.as_ref(), input_url)?;
    let _ = fs::remove_file(&part_path).await;
    let _ = fs::remove_file(&metadata_path).await;
    Ok(())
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
        // A stalled transfer is transient: the partial data is retained, so
        // the retry resumes from where it stopped instead of starting over.
        ResumeError::IdleTimeout(_) => true,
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
/// The loop always returns through the match arms below — there is no
/// fall-through path, so no `unreachable!` is needed.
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
    let mut attempt = 0;
    loop {
        attempt += 1;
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
    // Drop sidecars from the pre-v1 identity scheme (see `sidecar_key`).
    // They are unusable under the new identity, and leaving them would
    // strand dead files next to every resumed download.
    remove_legacy_sidecars(&destination).await;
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

    // The request/response round may run twice: a 416 (Range Not
    // Satisfiable) discards invalid partial state and restarts from byte
    // zero, and a 416 for an already-complete partial finalizes it directly.
    // Any other status is handled once.
    let mut response;
    let mut headers;
    let mut resumed = false;
    let total_bytes;
    let mut expected_range_bytes: Option<u64> = None;
    loop {
        let mut request = client.get(url.clone());
        if offset > 0 {
            request = request.header(RANGE, format!("bytes={offset}-"));
            if let Some(tag) = metadata.as_ref().and_then(|m| m.etag.as_ref()) {
                request = request.header(IF_RANGE, tag);
            } else if let Some(modified) = metadata.as_ref().and_then(|m| m.last_modified.as_ref())
            {
                request = request.header(IF_RANGE, modified);
            }
        }
        // The request must produce headers within the idle timeout: a server
        // that accepts the connection and then never responds is a stall,
        // not a slow download. The partial data is retained, so the retry
        // resumes from where it stopped.
        response = tokio::select! {
            _ = cancellation.cancelled() => return Err(ResumeError::Cancelled),
            result = tokio::time::timeout(options.idle_timeout, request.send()) => match result {
                Ok(Ok(response)) => response,
                Ok(Err(error)) => return Err(error.into()),
                Err(_) => return Err(ResumeError::IdleTimeout(options.idle_timeout)),
            },
        };
        validate_download_url_with_policy(response.url().as_str(), options.allow_loopback)
            .map_err(|e| ResumeError::InvalidRedirect(e.to_string()))?;

        let status = response.status();
        headers = response.headers().clone();
        if offset > 0 && status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
            match handle_416(
                &headers,
                &metadata,
                &part_path,
                &metadata_path,
                &destination,
            )
            .await?
            {
                Range416::Finalized(summary) => return Ok(summary),
                Range416::Restart => {
                    offset = 0;
                    metadata = None;
                    continue;
                }
            }
        }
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
            // Expected body length for this response: prefer Content-Length, but
            // a 206 without Content-Length is still verifiable from the
            // Content-Range itself (end - start + 1). If both are present and
            // disagree, the response is malformed.
            let range_len = range.1 - range.0 + 1;
            match response.content_length() {
                Some(len) if len != range_len => {
                    return Err(ResumeError::InvalidContentRange);
                }
                Some(len) => expected_range_bytes = Some(len),
                None => expected_range_bytes = Some(range_len),
            }
            total_bytes = range.2.or(old.total_bytes);
            resumed = true;
            break;
        } else if status == reqwest::StatusCode::OK {
            // Range was ignored or the server changed representation: never append a full 200 body.
            offset = 0;
            total_bytes = response.content_length();
            metadata = None;
            break;
        } else if status.is_redirection() {
            // A redirect response only reaches this point when the redirect policy
            // refused to follow it, i.e. the target violated the URL policy.
            // Valid redirects are always followed by the policy.
            let target =
                header_text(&headers, LOCATION).unwrap_or_else(|| "<unknown target>".into());
            return Err(ResumeError::InvalidRedirect(target));
        } else {
            return Err(ResumeError::HttpStatus(status));
        }
    }

    let new_metadata = ResumeMetadata {
        url: input_url.to_owned(),
        etag: strong_etag(header_text(&headers, ETAG))
            .or_else(|| metadata.as_ref().and_then(|m| m.etag.clone())),
        last_modified: header_text(&headers, LAST_MODIFIED)
            .or_else(|| metadata.as_ref().and_then(|m| m.last_modified.clone())),
        total_bytes,
    };
    // Size policy: a known total (or an already-held partial) above the
    // configured cap is refused before any byte is written. An unknown total
    // is enforced as bytes arrive, in the stream loop below.
    if let Some(limit) = exceeded_limit(total_bytes, offset, options.max_transfer_bytes) {
        return Err(ResumeError::TransferTooLarge {
            limit,
            total: total_bytes,
        });
    }
    // Preflight free-space check on the destination filesystem. A failed
    // check leaves the partial data in place, so the user can free space
    // and resume.
    check_free_space(
        &destination,
        total_bytes.map(|t| t.saturating_sub(offset)),
        options.free_space_reserve_bytes,
    )?;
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
    let mut next_space_check_at = offset.saturating_add(SPACE_CHECK_INTERVAL_BYTES);
    loop {
        // No data for `idle_timeout` means the transfer stalled: fail
        // instead of hanging forever. The partial file is flushed and kept,
        // so a retry resumes instead of truncating valid partial data.
        let next = tokio::select! {
            _ = cancellation.cancelled() => {
                output.flush().await?;
                output.sync_all().await?;
                return Err(ResumeError::Cancelled);
            },
            chunk = tokio::time::timeout(options.idle_timeout, stream.next()) => match chunk {
                Ok(chunk) => chunk,
                Err(_) => {
                    output.flush().await?;
                    output.sync_all().await?;
                    return Err(ResumeError::IdleTimeout(options.idle_timeout));
                }
            },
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
        // Size policy for unknown totals: refuse as soon as the received
        // bytes pass the cap. The partial is retained, so the transfer can
        // resume if the cap is raised — but it will hit the same refusal
        // while the cap stays below the total.
        if let Some(limit) = exceeded_limit(total_bytes, received, options.max_transfer_bytes) {
            output.flush().await?;
            output.sync_all().await?;
            return Err(ResumeError::TransferTooLarge {
                limit,
                total: total_bytes,
            });
        }
        // The disk can fill up mid-transfer; re-check free space as bytes
        // arrive instead of trusting the preflight check alone.
        if received >= next_space_check_at {
            if let Err(error) = check_free_space(
                &destination,
                total_bytes.map(|t| t.saturating_sub(received)),
                options.free_space_reserve_bytes,
            ) {
                output.flush().await?;
                output.sync_all().await?;
                return Err(error.into());
            }
            next_space_check_at = received.saturating_add(SPACE_CHECK_INTERVAL_BYTES);
        }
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
        if let Some(expected) = expected_range_bytes {
            if received.saturating_sub(offset) != expected {
                return Err(ResumeError::LengthMismatch);
            }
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

    #[test]
    fn sidecar_key_is_stable_and_versioned() {
        let first = sidecar_key("https://example.com/a.bin");
        assert_eq!(first, sidecar_key("https://example.com/a.bin"));
        assert_ne!(first, sidecar_key("https://example.com/b.bin"));
        assert!(
            first.starts_with("v1-"),
            "the key must carry its scheme version, got {first}"
        );
    }

    #[tokio::test]
    async fn legacy_sidecars_are_removed_but_current_ones_kept() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("file.bin");
        // Legacy (DefaultHasher-era) sidecars: bare 16-hex key.
        tokio::fs::write(
            dir.path().join(".file.bin.0123456789abcdef.nova-part"),
            b"x",
        )
        .await
        .unwrap();
        tokio::fs::write(
            dir.path().join(".file.bin.0123456789abcdef.nova-meta"),
            b"{}",
        )
        .await
        .unwrap();
        // Current sidecar for this destination + URL.
        let (part, meta) = sidecar_paths(&dest, "https://example.com/file.bin").unwrap();
        tokio::fs::write(&part, b"y").await.unwrap();
        tokio::fs::write(&meta, b"{}").await.unwrap();
        // A legacy sidecar for a different destination name must survive.
        tokio::fs::write(
            dir.path().join(".other.bin.0123456789abcdef.nova-part"),
            b"z",
        )
        .await
        .unwrap();
        // The destination file itself must survive.
        tokio::fs::write(&dest, b"done").await.unwrap();
        remove_legacy_sidecars(&dest).await;
        assert!(!dir
            .path()
            .join(".file.bin.0123456789abcdef.nova-part")
            .exists());
        assert!(!dir
            .path()
            .join(".file.bin.0123456789abcdef.nova-meta")
            .exists());
        assert!(part.exists() && meta.exists());
        assert!(dir
            .path()
            .join(".other.bin.0123456789abcdef.nova-part")
            .exists());
        assert!(dest.exists());
    }

    /// Run `handle_416` against a part file of 16 bytes and a 416
    /// response whose `Content-Range` total is 16, with the given
    /// response validators. Returns the outcome and the temp dir (for
    /// existence checks on the part/destination files).
    async fn run_handle_416(
        metadata: Option<ResumeMetadata>,
        etag: Option<&str>,
        last_modified: Option<&str>,
    ) -> (Range416, tempfile::TempDir) {
        const PART_LEN: u64 = 16;
        let dir = tempfile::tempdir().unwrap();
        let part_path = dir.path().join("file.bin.nova-part");
        let metadata_path = dir.path().join("file.bin.nova-meta");
        let destination = dir.path().join("file.bin");
        tokio::fs::write(&part_path, vec![b'x'; PART_LEN as usize])
            .await
            .unwrap();
        let mut headers = HeaderMap::new();
        headers.insert(
            CONTENT_RANGE,
            format!("bytes */{PART_LEN}").parse().unwrap(),
        );
        if let Some(tag) = etag {
            headers.insert(ETAG, tag.parse().unwrap());
        }
        if let Some(modified) = last_modified {
            headers.insert(LAST_MODIFIED, modified.parse().unwrap());
        }
        let outcome = handle_416(
            &headers,
            &metadata,
            &part_path,
            &metadata_path,
            &destination,
        )
        .await
        .unwrap();
        (outcome, dir)
    }

    fn metadata_with(etag: Option<&str>, last_modified: Option<&str>) -> ResumeMetadata {
        ResumeMetadata {
            url: "http://127.0.0.1/file".to_string(),
            etag: etag.map(str::to_owned),
            last_modified: last_modified.map(str::to_owned),
            total_bytes: Some(16),
        }
    }

    const LM: &str = "Wed, 02 Dec 2026 00:00:00 GMT";

    #[tokio::test]
    async fn handle_416_finalizes_when_no_metadata_exists() {
        let (outcome, dir) = run_handle_416(None, None, None).await;
        let Range416::Finalized(summary) = outcome else {
            panic!("with no stored validators the length check alone finalizes");
        };
        assert_eq!(summary.received_bytes, 16);
        assert!(summary.resumed);
        assert!(dir.path().join("file.bin").exists());
        assert!(!dir.path().join("file.bin.nova-part").exists());
    }

    #[tokio::test]
    async fn handle_416_finalizes_when_stored_metadata_has_no_validators() {
        let (outcome, dir) = run_handle_416(Some(metadata_with(None, None)), None, None).await;
        let Range416::Finalized(summary) = outcome else {
            panic!("stored metadata without validators finalizes on length alone");
        };
        assert_eq!(summary.received_bytes, 16);
        assert!(dir.path().join("file.bin").exists());
    }

    #[tokio::test]
    async fn handle_416_restarts_when_a_stored_etag_is_omitted() {
        // The reported bug: the 416 omits the saved ETag. The old
        // `contradicted` check only fired when both values existed and
        // differed, so this silently finalized a possibly-replaced file.
        let meta = metadata_with(Some("\"v1\""), Some(LM));
        let (outcome, dir) = run_handle_416(Some(meta), None, Some(LM)).await;
        assert!(
            matches!(outcome, Range416::Restart),
            "a stored ETag omitted from the 416 response must restart, not finalize"
        );
        assert!(!dir.path().join("file.bin").exists());
        assert!(!dir.path().join("file.bin.nova-part").exists());
    }

    #[tokio::test]
    async fn handle_416_finalizes_when_stored_validators_match() {
        let meta = metadata_with(Some("\"v1\""), Some(LM));
        let (outcome, dir) = run_handle_416(Some(meta), Some("\"v1\""), Some(LM)).await;
        let Range416::Finalized(summary) = outcome else {
            panic!("a 416 whose validators match the saved ones must finalize");
        };
        assert_eq!(summary.received_bytes, 16);
        assert!(dir.path().join("file.bin").exists());
    }
}
