//! M1.3 integration tests: resume correctness against a local HTTP server
//! with Range support. Partial downloads are seeded by cancelling a chunked
//! transfer mid-body; the same server then switches to Range-aware mode.

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{Request, Response, TestServer};
use nova_download_core::{
    discard_resume_state, download_resumable_with_options, ResumeError, TransferOptions,
};
use tempfile::tempdir;
use tokio_util::sync::CancellationToken;

const BODY: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const ETAG_V1: &str = "\"v1\"";
const ETAG_V2: &str = "\"v2\"";
const LAST_MODIFIED: &str = "Wed, 02 Dec 2026 00:00:00 GMT";

/// Shared, mutable server behavior. Tests flip `chunked` off and tune the
/// Range knobs between the seeding phase and the resume phase.
struct Behavior {
    chunked: Option<Vec<(Vec<u8>, Duration)>>,
    ignore_range: bool,
    force_416: bool,
    wrong_range_start: Option<u64>,
    omit_content_length_on_206: bool,
    etag: String,
    requests: AtomicUsize,
}

impl Behavior {
    fn new() -> Self {
        Self {
            chunked: None,
            ignore_range: false,
            force_416: false,
            wrong_range_start: None,
            omit_content_length_on_206: false,
            etag: ETAG_V1.to_string(),
            requests: AtomicUsize::new(0),
        }
    }
}

fn range_handler(state: Arc<Mutex<Behavior>>) -> impl Fn(&Request) -> Response {
    move |req: &Request| {
        let behavior = state.lock().unwrap();
        behavior.requests.fetch_add(1, Ordering::SeqCst);
        if let Some(chunks) = behavior.chunked.clone() {
            return Response::new(200, Vec::new())
                .header("ETag", &behavior.etag.clone())
                .header("Last-Modified", LAST_MODIFIED)
                .chunked(chunks);
        }
        let range = req.headers.get("range").cloned();
        if behavior.ignore_range || range.is_none() {
            return Response::new(200, BODY.to_vec())
                .header("ETag", &behavior.etag.clone())
                .header("Last-Modified", LAST_MODIFIED);
        }
        let range = range.unwrap();
        let start: u64 = range
            .strip_prefix("bytes=")
            .and_then(|r| r.strip_suffix('-'))
            .and_then(|r| r.parse().ok())
            .unwrap_or(u64::MAX);
        if behavior.force_416 || start >= BODY.len() as u64 {
            return Response::new(416, Vec::new())
                .header("Content-Range", &format!("bytes */{}", BODY.len()))
                .header("ETag", &behavior.etag.clone())
                .header("Last-Modified", LAST_MODIFIED);
        }
        let start = behavior.wrong_range_start.unwrap_or(start);
        let end = BODY.len() as u64 - 1;
        // The body is always served from the *requested* start; only the
        // Content-Range header lies when `wrong_range_start` is set, which
        // is exactly the malformed-206 case the client must reject.
        let body_start = range
            .strip_prefix("bytes=")
            .and_then(|r| r.strip_suffix('-'))
            .and_then(|r| r.parse::<u64>().ok())
            .unwrap_or(u64::MAX);
        let mut response = Response::new(206, BODY[body_start as usize..].to_vec())
            .header(
                "Content-Range",
                &format!("bytes {start}-{end}/{}", BODY.len()),
            )
            .header("ETag", &behavior.etag.clone())
            .header("Last-Modified", LAST_MODIFIED);
        if behavior.omit_content_length_on_206 {
            response = response.without_content_length();
        }
        response
    }
}

async fn start_server() -> (TestServer, Arc<Mutex<Behavior>>) {
    let behavior = Arc::new(Mutex::new(Behavior::new()));
    let handler_behavior = behavior.clone();
    let server = TestServer::start(range_handler(handler_behavior)).await;
    (server, behavior)
}

fn sidecar_paths(dir: &Path, file_name: &str) -> (Option<PathBuf>, Option<PathBuf>) {
    let mut part = None;
    let mut meta = None;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with(&format!(".{file_name}.")) && name.ends_with(".nova-part") {
                part = Some(entry.path());
            }
            if name.starts_with(&format!(".{file_name}.")) && name.ends_with(".nova-meta") {
                meta = Some(entry.path());
            }
        }
    }
    (part, meta)
}

/// Seed a partial download: the server sends `first_chunk_len` bytes, then
/// stalls for 10s; the test cancels after 300ms. Returns the partial length.
async fn seed_partial(
    server: &TestServer,
    behavior: &Arc<Mutex<Behavior>>,
    dest: &Path,
    first_chunk_len: usize,
) -> u64 {
    {
        let mut guard = behavior.lock().unwrap();
        let first = BODY[..first_chunk_len].to_vec();
        let rest = BODY[first_chunk_len..].to_vec();
        guard.chunked = Some(vec![
            (first, Duration::ZERO),
            (rest, Duration::from_secs(10)),
        ]);
    }
    let cancellation = CancellationToken::new();
    let canceller = cancellation.clone();
    let url = server.url("/file");
    let dest_for_task = dest.to_path_buf();
    let task = tokio::spawn(async move {
        download_resumable_with_options(
            &url,
            &dest_for_task,
            None,
            cancellation,
            TransferOptions::for_tests(),
        )
        .await
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    canceller.cancel();
    let result = task.await.unwrap();
    assert!(
        matches!(result, Err(ResumeError::Cancelled)),
        "seeding must end in Cancelled, got {result:?}"
    );
    let (part, meta) = sidecar_paths(
        dest.parent().unwrap(),
        dest.file_name().unwrap().to_str().unwrap(),
    );
    let part = part.expect("a partial file must remain after cancellation");
    assert!(
        meta.is_some(),
        "resume metadata must remain after cancellation"
    );
    std::fs::metadata(&part).unwrap().len()
}

#[tokio::test]
async fn resume_completes_with_valid_206() {
    let (server, behavior) = start_server().await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let seeded = seed_partial(&server, &behavior, &dest, 10).await;
    assert_eq!(seeded, 10);
    {
        behavior.lock().unwrap().chunked = None;
    }
    let summary = download_resumable_with_options(
        &server.url("/file"),
        &dest,
        None,
        CancellationToken::new(),
        TransferOptions::for_tests(),
    )
    .await
    .expect("resume must complete");
    assert!(summary.resumed);
    assert_eq!(summary.received_bytes, BODY.len() as u64);
    assert_eq!(std::fs::read(&dest).unwrap(), BODY);
    assert_eq!(behavior.lock().unwrap().requests.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn server_ignoring_range_restarts_from_zero() {
    let (server, behavior) = start_server().await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let seeded = seed_partial(&server, &behavior, &dest, 10).await;
    assert_eq!(seeded, 10);
    {
        let mut guard = behavior.lock().unwrap();
        guard.chunked = None;
        guard.ignore_range = true;
    }
    let summary = download_resumable_with_options(
        &server.url("/file"),
        &dest,
        None,
        CancellationToken::new(),
        TransferOptions::for_tests(),
    )
    .await
    .expect("a server ignoring Range must still complete from zero");
    assert!(
        !summary.resumed,
        "an ignored Range is a fresh download, not a resume"
    );
    assert_eq!(summary.received_bytes, BODY.len() as u64);
    // The file must be exactly the body, not the partial + the body.
    assert_eq!(std::fs::read(&dest).unwrap(), BODY);
}

#[tokio::test]
async fn invalid_206_is_rejected() {
    let (server, behavior) = start_server().await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let seeded = seed_partial(&server, &behavior, &dest, 10).await;
    assert_eq!(seeded, 10);
    {
        let mut guard = behavior.lock().unwrap();
        guard.chunked = None;
        guard.wrong_range_start = Some(999);
    }
    let result = download_resumable_with_options(
        &server.url("/file"),
        &dest,
        None,
        CancellationToken::new(),
        TransferOptions::for_tests(),
    )
    .await;
    assert!(
        matches!(result, Err(ResumeError::InvalidContentRange)),
        "a 206 starting at the wrong offset must be rejected, got {result:?}"
    );
}

#[tokio::test]
async fn changed_validator_is_rejected_and_partial_discarded() {
    let (server, behavior) = start_server().await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let seeded = seed_partial(&server, &behavior, &dest, 10).await;
    assert_eq!(seeded, 10);
    {
        let mut guard = behavior.lock().unwrap();
        guard.chunked = None;
        guard.etag = ETAG_V2.to_string();
    }
    let result = download_resumable_with_options(
        &server.url("/file"),
        &dest,
        None,
        CancellationToken::new(),
        TransferOptions::for_tests(),
    )
    .await;
    assert!(
        matches!(result, Err(ResumeError::ValidatorChanged)),
        "a changed ETag must be rejected, got {result:?}"
    );
    let (part, meta) = sidecar_paths(dir.path(), "file.bin");
    assert!(
        part.is_none() && meta.is_none(),
        "partial state must be discarded"
    );
    // A fresh attempt with the new validator completes.
    let summary = download_resumable_with_options(
        &server.url("/file"),
        &dest,
        None,
        CancellationToken::new(),
        TransferOptions::for_tests(),
    )
    .await
    .expect("a fresh attempt after a validator change must complete");
    assert_eq!(std::fs::read(&dest).unwrap(), BODY);
    assert_eq!(summary.received_bytes, BODY.len() as u64);
}

#[tokio::test]
async fn range_without_content_length_completes() {
    let (server, behavior) = start_server().await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let seeded = seed_partial(&server, &behavior, &dest, 10).await;
    assert_eq!(seeded, 10);
    {
        let mut guard = behavior.lock().unwrap();
        guard.chunked = None;
        guard.omit_content_length_on_206 = true;
    }
    let summary = download_resumable_with_options(
        &server.url("/file"),
        &dest,
        None,
        CancellationToken::new(),
        TransferOptions::for_tests(),
    )
    .await
    .expect("a 206 without Content-Length must still complete");
    assert!(summary.resumed);
    assert_eq!(std::fs::read(&dest).unwrap(), BODY);
}

#[tokio::test]
async fn complete_partial_finalizes_on_416_without_redownload() {
    let (server, behavior) = start_server().await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    // Seed an incomplete partial, then extend it to the full body by hand:
    // a transfer that received every byte but was cancelled before the
    // server closed the response leaves exactly this on disk.
    let seeded = seed_partial(&server, &behavior, &dest, 10).await;
    assert_eq!(seeded, 10);
    let (part, _) = sidecar_paths(dir.path(), "file.bin");
    let part = part.expect("a partial file must remain after cancellation");
    {
        use std::io::Write as _;
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&part)
            .unwrap();
        file.write_all(&BODY[10..]).unwrap();
    }
    assert_eq!(
        std::fs::metadata(&part).unwrap().len(),
        BODY.len() as u64,
        "the partial must now hold the complete body"
    );
    {
        behavior.lock().unwrap().chunked = None;
    }
    let requests_before = behavior.lock().unwrap().requests.load(Ordering::SeqCst);
    let summary = download_resumable_with_options(
        &server.url("/file"),
        &dest,
        None,
        CancellationToken::new(),
        TransferOptions::for_tests(),
    )
    .await
    .expect("a complete partial must finalize on 416");
    assert!(summary.resumed);
    assert_eq!(summary.received_bytes, BODY.len() as u64);
    assert_eq!(std::fs::read(&dest).unwrap(), BODY);
    // Exactly one more request (the Range request answered 416) — no body
    // was re-downloaded.
    assert_eq!(
        behavior.lock().unwrap().requests.load(Ordering::SeqCst),
        requests_before + 1
    );
}

#[tokio::test]
async fn incomplete_partial_restarts_from_zero_on_416() {
    let (server, behavior) = start_server().await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let seeded = seed_partial(&server, &behavior, &dest, 10).await;
    assert_eq!(seeded, 10);
    {
        let mut guard = behavior.lock().unwrap();
        guard.chunked = None;
        guard.force_416 = true;
    }
    let summary = download_resumable_with_options(
        &server.url("/file"),
        &dest,
        None,
        CancellationToken::new(),
        TransferOptions::for_tests(),
    )
    .await
    .expect("a 416 for an incomplete partial must restart from zero");
    assert!(!summary.resumed, "the restart is a fresh download");
    assert_eq!(summary.received_bytes, BODY.len() as u64);
    assert_eq!(std::fs::read(&dest).unwrap(), BODY);
}

#[tokio::test]
async fn discard_resume_state_allows_a_fresh_start() {
    let (server, behavior) = start_server().await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let seeded = seed_partial(&server, &behavior, &dest, 10).await;
    assert_eq!(seeded, 10);
    discard_resume_state(&dest, &server.url("/file"))
        .await
        .expect("discarding resume state must succeed");
    let (part, meta) = sidecar_paths(dir.path(), "file.bin");
    assert!(part.is_none() && meta.is_none(), "sidecars must be gone");
    {
        behavior.lock().unwrap().chunked = None;
    }
    let summary = download_resumable_with_options(
        &server.url("/file"),
        &dest,
        None,
        CancellationToken::new(),
        TransferOptions::for_tests(),
    )
    .await
    .expect("a fresh start after discard must complete");
    assert!(!summary.resumed);
    assert_eq!(std::fs::read(&dest).unwrap(), BODY);
}
