//! M1.5 integration tests: retry loop and bounded idle timeout, against a
//! local HTTP server. A stalled transfer must fail fast with a typed error
//! and keep its partial data, so a retry resumes instead of starting over.

mod common;

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{Response, TestServer};
use nova_download_core::{
    download_resumable_with_options, download_with_retry_with_options, ResumeError, RetryPolicy,
    TransferOptions,
};
use tempfile::tempdir;
use tokio_util::sync::CancellationToken;

const BODY: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

fn has_sidecar_with_len(dir: &Path, expected: u64) -> bool {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries.flatten().any(|entry| {
                entry.file_name().to_string_lossy().ends_with(".nova-part")
                    && std::fs::metadata(entry.path())
                        .map(|m| m.len())
                        .unwrap_or(0)
                        == expected
            })
        })
        .unwrap_or(false)
}

fn fast_retry_policy(max_attempts: u32) -> RetryPolicy {
    RetryPolicy {
        max_attempts,
        initial_delay: Duration::from_millis(1),
        max_delay: Duration::from_millis(10),
    }
}

#[tokio::test]
async fn retry_recovers_from_transient_500s() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let counter = attempts.clone();
    let server = TestServer::start(move |_req| {
        let n = counter.fetch_add(1, Ordering::SeqCst);
        if n < 2 {
            Response::new(500, b"boom".to_vec())
        } else {
            Response::new(200, BODY.to_vec())
        }
    })
    .await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let summary = download_with_retry_with_options(
        &server.url("/file"),
        &dest,
        None,
        CancellationToken::new(),
        fast_retry_policy(3),
        TransferOptions::for_tests(),
    )
    .await
    .expect("two transient 500s must be retried and the download must complete");
    assert_eq!(summary.received_bytes, BODY.len() as u64);
    assert_eq!(std::fs::read(&dest).unwrap(), BODY);
    assert_eq!(attempts.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn retry_gives_up_with_a_typed_error_after_max_attempts() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let counter = attempts.clone();
    let server = TestServer::start(move |_req| {
        counter.fetch_add(1, Ordering::SeqCst);
        Response::new(500, b"boom".to_vec())
    })
    .await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let result = download_with_retry_with_options(
        &server.url("/file"),
        &dest,
        None,
        CancellationToken::new(),
        fast_retry_policy(2),
        TransferOptions::for_tests(),
    )
    .await;
    assert!(
        matches!(result, Err(ResumeError::HttpStatus(status)) if status.as_u16() == 500),
        "exhausting retries must return the typed last error, not panic, got {result:?}"
    );
    assert_eq!(attempts.load(Ordering::SeqCst), 2);
    assert!(!dest.exists(), "no destination file may be created");
}

#[tokio::test]
async fn stalled_response_fails_fast_and_keeps_the_partial() {
    let stall = Arc::new(Mutex::new(true));
    let stall_flag = stall.clone();
    let server = TestServer::start(move |_req| {
        if *stall_flag.lock().unwrap() {
            // First 10 bytes arrive, then the server stalls for 10s.
            Response::new(200, Vec::new()).chunked(vec![
                (BODY[..10].to_vec(), Duration::ZERO),
                (BODY[10..].to_vec(), Duration::from_secs(10)),
            ])
        } else {
            Response::new(200, BODY.to_vec())
        }
    })
    .await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let options = TransferOptions {
        idle_timeout: Duration::from_millis(200),
        ..TransferOptions::for_tests()
    };
    let result = download_resumable_with_options(
        &server.url("/file"),
        &dest,
        None,
        CancellationToken::new(),
        options,
    )
    .await;
    assert!(
        matches!(result, Err(ResumeError::IdleTimeout(_))),
        "a stalled response must fail with IdleTimeout, got {result:?}"
    );
    assert!(!dest.exists(), "no destination file may be created");
    assert!(
        has_sidecar_with_len(dir.path(), 10),
        "the 10 received bytes must still be in the partial file, not truncated"
    );

    // The stall is over: a retry recovers and completes the download.
    *stall.lock().unwrap() = false;
    let summary = download_resumable_with_options(
        &server.url("/file"),
        &dest,
        None,
        CancellationToken::new(),
        TransferOptions::for_tests(),
    )
    .await
    .expect("a retry after a stall must complete");
    assert_eq!(summary.received_bytes, BODY.len() as u64);
    assert_eq!(std::fs::read(&dest).unwrap(), BODY);
}

#[tokio::test]
async fn slow_headers_fail_with_idle_timeout() {
    let server = TestServer::start(|_req| {
        Response::new(200, BODY.to_vec()).delayed(Duration::from_secs(10))
    })
    .await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let options = TransferOptions {
        idle_timeout: Duration::from_millis(200),
        ..TransferOptions::for_tests()
    };
    let result = download_resumable_with_options(
        &server.url("/file"),
        &dest,
        None,
        CancellationToken::new(),
        options,
    )
    .await;
    assert!(
        matches!(result, Err(ResumeError::IdleTimeout(_))),
        "headers slower than the idle timeout must fail with IdleTimeout, got {result:?}"
    );
    assert!(!dest.exists(), "no destination file may be created");
}
