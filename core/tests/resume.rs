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
    last_modified: String,
    omit_etag_on_416: bool,
    omit_last_modified_on_416: bool,
    seed_omit_etag: bool,
    seed_omit_last_modified: bool,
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
            last_modified: LAST_MODIFIED.to_string(),
            omit_etag_on_416: false,
            omit_last_modified_on_416: false,
            seed_omit_etag: false,
            seed_omit_last_modified: false,
            requests: AtomicUsize::new(0),
        }
    }
}

fn range_handler(state: Arc<Mutex<Behavior>>) -> impl Fn(&Request) -> Response {
    move |req: &Request| {
        let behavior = state.lock().unwrap();
        behavior.requests.fetch_add(1, Ordering::SeqCst);
        if let Some(chunks) = behavior.chunked.clone() {
            let mut response = Response::new(200, Vec::new()).chunked(chunks);
            if !behavior.seed_omit_etag {
                response = response.header("ETag", &behavior.etag.clone());
            }
            if !behavior.seed_omit_last_modified {
                response = response.header("Last-Modified", &behavior.last_modified.clone());
            }
            return response;
        }
        let range = req.headers.get("range").cloned();
        if behavior.ignore_range || range.is_none() {
            return Response::new(200, BODY.to_vec())
                .header("ETag", &behavior.etag.clone())
                .header("Last-Modified", &behavior.last_modified.clone());
        }
        let range = range.unwrap();
        let start: u64 = range
            .strip_prefix("bytes=")
            .and_then(|r| r.strip_suffix('-'))
            .and_then(|r| r.parse().ok())
            .unwrap_or(u64::MAX);
        if behavior.force_416 || start >= BODY.len() as u64 {
            let mut response = Response::new(416, Vec::new())
                .header("Content-Range", &format!("bytes */{}", BODY.len()));
            if !behavior.omit_etag_on_416 {
                response = response.header("ETag", &behavior.etag.clone());
            }
            if !behavior.omit_last_modified_on_416 {
                response = response.header("Last-Modified", &behavior.last_modified.clone());
            }
            return response;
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
            .header("Last-Modified", &behavior.last_modified.clone());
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

/// Seed a partial, then extend it to the full body by hand: a transfer
/// that received every byte but was cancelled before finalization leaves
/// exactly this on disk. The next resume request therefore gets a 416
/// (its Range start equals the body length).
async fn seed_complete_partial(server: &TestServer, behavior: &Arc<Mutex<Behavior>>, dest: &Path) {
    let seeded = seed_partial(server, behavior, dest, 10).await;
    assert_eq!(seeded, 10);
    let (part, _) = sidecar_paths(
        dest.parent().unwrap(),
        dest.file_name().unwrap().to_str().unwrap(),
    );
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

/// 416 strict-validator regression tests (ChatGPT audit of PR #2):
/// `handle_416` may finalize a complete partial only when every
/// validator stored in the sidecar is present in the 416 response AND
/// equal to the saved value. An omitted or changed validator restarts
/// from byte zero instead of finalizing bytes the server may no longer
/// serve.

#[tokio::test]
async fn etag_omitted_on_416_restarts_from_zero() {
    // The reported bug: the 416 omits the saved ETag. Finalizing on
    // length alone would accept bytes the server may no longer serve.
    let (server, behavior) = start_server().await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    seed_complete_partial(&server, &behavior, &dest).await;
    {
        let mut guard = behavior.lock().unwrap();
        guard.chunked = None;
        guard.omit_etag_on_416 = true;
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
    .expect("a 416 omitting a saved ETag must restart, not fail");
    assert!(!summary.resumed, "the restart is a fresh download");
    assert_eq!(summary.received_bytes, BODY.len() as u64);
    assert_eq!(std::fs::read(&dest).unwrap(), BODY);
    // Two more requests: the 416, then the fresh download from zero.
    assert_eq!(
        behavior.lock().unwrap().requests.load(Ordering::SeqCst),
        requests_before + 2
    );
}

#[tokio::test]
async fn etag_changed_on_416_restarts_from_zero() {
    let (server, behavior) = start_server().await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    seed_complete_partial(&server, &behavior, &dest).await;
    {
        let mut guard = behavior.lock().unwrap();
        guard.chunked = None;
        guard.etag = ETAG_V2.to_string();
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
    .expect("a 416 with a changed ETag must restart, not fail");
    assert!(!summary.resumed, "the restart is a fresh download");
    assert_eq!(summary.received_bytes, BODY.len() as u64);
    assert_eq!(std::fs::read(&dest).unwrap(), BODY);
    assert_eq!(
        behavior.lock().unwrap().requests.load(Ordering::SeqCst),
        requests_before + 2
    );
}

#[tokio::test]
async fn etag_unchanged_on_416_finalizes_without_redownload() {
    let (server, behavior) = start_server().await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    seed_complete_partial(&server, &behavior, &dest).await;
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
    .expect("a 416 with matching validators must finalize");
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
async fn last_modified_changed_on_416_restarts_from_zero() {
    let (server, behavior) = start_server().await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    seed_complete_partial(&server, &behavior, &dest).await;
    {
        let mut guard = behavior.lock().unwrap();
        guard.chunked = None;
        guard.last_modified = "Wed, 02 Dec 2026 01:00:00 GMT".to_string();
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
    .expect("a 416 with a changed Last-Modified must restart, not fail");
    assert!(!summary.resumed, "the restart is a fresh download");
    assert_eq!(summary.received_bytes, BODY.len() as u64);
    assert_eq!(std::fs::read(&dest).unwrap(), BODY);
    assert_eq!(
        behavior.lock().unwrap().requests.load(Ordering::SeqCst),
        requests_before + 2
    );
}

#[tokio::test]
async fn last_modified_only_finalizes_on_416() {
    // The seed sends no ETag, so only Last-Modified is stored; a 416
    // carrying that same value finalizes even though an ETag is present
    // in the response (it was never a stored validator).
    let (server, behavior) = start_server().await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    {
        behavior.lock().unwrap().seed_omit_etag = true;
    }
    seed_complete_partial(&server, &behavior, &dest).await;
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
    .expect("a 416 with the stored Last-Modified matching must finalize");
    assert!(summary.resumed);
    assert_eq!(summary.received_bytes, BODY.len() as u64);
    assert_eq!(std::fs::read(&dest).unwrap(), BODY);
    assert_eq!(
        behavior.lock().unwrap().requests.load(Ordering::SeqCst),
        requests_before + 1
    );
}

#[tokio::test]
async fn last_modified_omitted_on_416_restarts_from_zero() {
    // Mirror of the ETag omission case for the second validator.
    let (server, behavior) = start_server().await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    seed_complete_partial(&server, &behavior, &dest).await;
    {
        let mut guard = behavior.lock().unwrap();
        guard.chunked = None;
        guard.omit_last_modified_on_416 = true;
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
    .expect("a 416 omitting a saved Last-Modified must restart, not fail");
    assert!(!summary.resumed, "the restart is a fresh download");
    assert_eq!(summary.received_bytes, BODY.len() as u64);
    assert_eq!(std::fs::read(&dest).unwrap(), BODY);
    assert_eq!(
        behavior.lock().unwrap().requests.load(Ordering::SeqCst),
        requests_before + 2
    );
}

#[tokio::test]
async fn validatorless_partial_restarts_fresh_without_416_finalize() {
    // The seed sends no validators at all, so the saved metadata holds
    // none. The public loader discards validator-less sidecars before
    // any request is sent, so no 416 finalize can happen here — the
    // download restarts cleanly from zero instead. The 416 length-only
    // finalize for validator-less state itself is covered by the
    // `handle_416` unit tests in core/src/resume.rs.
    let (server, behavior) = start_server().await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    {
        let mut guard = behavior.lock().unwrap();
        guard.seed_omit_etag = true;
        guard.seed_omit_last_modified = true;
    }
    seed_complete_partial(&server, &behavior, &dest).await;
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
    .expect("a validator-less partial must restart fresh, not fail");
    assert!(!summary.resumed, "the restart is a fresh download");
    assert_eq!(summary.received_bytes, BODY.len() as u64);
    assert_eq!(std::fs::read(&dest).unwrap(), BODY);
    // Exactly one more request: a plain 200, no Range request at all.
    assert_eq!(
        behavior.lock().unwrap().requests.load(Ordering::SeqCst),
        requests_before + 1
    );
}
