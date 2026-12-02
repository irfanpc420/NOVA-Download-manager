//! M1.2 integration tests: the SSRF policy end to end, against a local
//! HTTP server. The tests use `TransferOptions::for_tests()` (loopback
//! allowed) because the fixture server runs on 127.0.0.1; every other
//! non-public address stays blocked.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{Request, Response, TestServer};
use nova_download_core::{
    download_to_path, download_to_path_with_options, DownloadError, TransferOptions,
};
use tempfile::tempdir;
use tokio_util::sync::CancellationToken;

fn body_bytes() -> Vec<u8> {
    b"hello nova download manager".to_vec()
}

#[tokio::test]
async fn downloads_200_from_local_server() {
    let server = TestServer::start(|req: &Request| match req.path.as_str() {
        "/file" => Response::new(200, body_bytes()),
        _ => Response::new(404, b"not found".to_vec()),
    })
    .await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let summary = download_to_path_with_options(
        &server.url("/file"),
        &dest,
        None,
        TransferOptions::for_tests(),
    )
    .await
    .expect("local download must succeed");
    assert_eq!(summary.received_bytes, body_bytes().len() as u64);
    assert_eq!(std::fs::read(&dest).unwrap(), body_bytes());
}

#[tokio::test]
async fn loopback_url_is_blocked_without_the_test_option() {
    let server = TestServer::start(|_: &Request| Response::new(200, body_bytes())).await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let result = download_to_path(&server.url("/file"), &dest, None).await;
    assert!(
        matches!(result, Err(DownloadError::Url(_))),
        "a loopback URL must be rejected by the default policy, got {result:?}"
    );
    assert!(!dest.exists(), "no file must be created for a blocked URL");
}

#[tokio::test]
async fn redirect_to_private_ip_is_blocked() {
    let server = TestServer::start(|req: &Request| match req.path.as_str() {
        "/go" => Response::new(302, Vec::new()).header("Location", "http://10.255.255.1/file"),
        "/file" => Response::new(200, body_bytes()),
        _ => Response::new(404, b"not found".to_vec()),
    })
    .await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let result = download_to_path_with_options(
        &server.url("/go"),
        &dest,
        None,
        TransferOptions::for_tests(),
    )
    .await;
    assert!(
        matches!(result, Err(DownloadError::InvalidRedirect(_))),
        "a redirect to a private IP must be rejected, got {result:?}"
    );
    assert!(
        !dest.exists(),
        "no file must be created for a blocked redirect"
    );
}

#[tokio::test]
async fn redirect_to_loopback_is_followed_with_the_test_option() {
    let server = TestServer::start(|req: &Request| match req.path.as_str() {
        "/go" => Response::new(302, Vec::new()).header("Location", "/file"),
        "/file" => Response::new(200, body_bytes()),
        _ => Response::new(404, b"not found".to_vec()),
    })
    .await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let summary = download_to_path_with_options(
        &server.url("/go"),
        &dest,
        None,
        TransferOptions::for_tests(),
    )
    .await
    .expect("a same-host redirect must be followed");
    assert_eq!(std::fs::read(&dest).unwrap(), body_bytes());
    assert_eq!(summary.received_bytes, body_bytes().len() as u64);
}

#[tokio::test]
async fn no_sensitive_headers_are_sent() {
    let seen: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let seen_for_handler = seen.clone();
    let server = TestServer::start(move |req: &Request| {
        let mut guard = seen_for_handler.lock().unwrap();
        guard.clear();
        guard.extend(req.headers.iter().map(|(k, v)| (k.clone(), v.clone())));
        Response::new(200, body_bytes())
    })
    .await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    download_to_path_with_options(
        &server.url("/file"),
        &dest,
        None,
        TransferOptions::for_tests(),
    )
    .await
    .expect("download must succeed");
    let guard = seen.lock().unwrap();
    assert!(
        !guard
            .iter()
            .any(|(k, _)| k == "authorization" || k == "cookie"),
        "no authorization/cookie header may be sent, got {guard:?}"
    );
}

#[tokio::test]
async fn unresolvable_hostname_fails_cleanly() {
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let result = download_to_path_with_options(
        "http://nonexistent.invalid/file",
        &dest,
        None,
        TransferOptions::default(),
    )
    .await;
    assert!(
        matches!(result, Err(DownloadError::Http(_))),
        "an unresolvable hostname must fail with an HTTP error, got {result:?}"
    );
    assert!(!dest.exists());
}

#[tokio::test]
async fn cancelled_download_discards_the_temp_file() {
    let server = TestServer::start(|_: &Request| {
        Response::new(200, body_bytes()).delayed(Duration::from_millis(500))
    })
    .await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let cancellation = CancellationToken::new();
    let canceller = cancellation.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(50)).await;
        canceller.cancel();
    });
    let result = nova_download_core::download_to_path_cancellable_with_options(
        &server.url("/file"),
        &dest,
        None,
        cancellation,
        TransferOptions::for_tests(),
    )
    .await;
    assert!(
        matches!(result, Err(DownloadError::Cancelled)),
        "cancelled download must report Cancelled, got {result:?}"
    );
    assert!(!dest.exists());
}
