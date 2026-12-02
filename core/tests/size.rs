//! M1.4 integration tests: transfer-size policy and free-space behavior
//! against a local HTTP server.

mod common;

use std::path::Path;

use common::{Response, TestServer};
use nova_download_core::{
    download_resumable_with_options, download_to_path_with_options, DownloadError, ResumeError,
    TransferOptions,
};
use tempfile::tempdir;
use tokio_util::sync::CancellationToken;

fn body_100() -> Vec<u8> {
    vec![b'x'; 100]
}

fn has_sidecar(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .any(|entry| entry.file_name().to_string_lossy().ends_with(".nova-part"))
        })
        .unwrap_or(false)
}

fn options_with_cap(max_transfer_bytes: u64) -> TransferOptions {
    TransferOptions {
        max_transfer_bytes: Some(max_transfer_bytes),
        ..TransferOptions::for_tests()
    }
}

#[tokio::test]
async fn known_total_above_cap_is_refused_before_any_write() {
    let server = TestServer::start(|_req| Response::new(200, body_100())).await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let result = download_resumable_with_options(
        &server.url("/file"),
        &dest,
        None,
        CancellationToken::new(),
        options_with_cap(50),
    )
    .await;
    assert!(
        matches!(
            result,
            Err(ResumeError::TransferTooLarge {
                limit: 50,
                total: Some(100)
            })
        ),
        "a 100-byte total above a 50-byte cap must be refused, got {result:?}"
    );
    assert!(!dest.exists(), "no destination file may be created");
    assert!(!has_sidecar(dir.path()), "no partial data may be written");
}

#[tokio::test]
async fn unknown_length_above_cap_is_refused_mid_stream() {
    let server = TestServer::start(|_req| {
        Response::new(200, Vec::new())
            .chunked(vec![
                (vec![b'x'; 50], std::time::Duration::ZERO),
                (vec![b'x'; 50], std::time::Duration::ZERO),
            ])
            .without_content_length()
    })
    .await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let result = download_resumable_with_options(
        &server.url("/file"),
        &dest,
        None,
        CancellationToken::new(),
        options_with_cap(50),
    )
    .await;
    assert!(
        matches!(
            result,
            Err(ResumeError::TransferTooLarge {
                limit: 50,
                total: None
            })
        ),
        "an unknown-length transfer passing the cap must be refused mid-stream, got {result:?}"
    );
    assert!(!dest.exists(), "no destination file may be created");
    assert!(
        has_sidecar(dir.path()),
        "the partial must be retained so the transfer can resume if the cap is raised"
    );
}

#[tokio::test]
async fn transfers_under_the_cap_complete() {
    let server = TestServer::start(|_req| Response::new(200, body_100())).await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let summary = download_resumable_with_options(
        &server.url("/file"),
        &dest,
        None,
        CancellationToken::new(),
        options_with_cap(1000),
    )
    .await
    .expect("a transfer under the cap must complete");
    assert_eq!(summary.received_bytes, 100);
    assert_eq!(std::fs::read(&dest).unwrap(), body_100());
}

#[tokio::test]
async fn one_shot_path_enforces_the_cap_too() {
    let server = TestServer::start(|_req| Response::new(200, body_100())).await;
    let dir = tempdir().unwrap();
    let dest = dir.path().join("file.bin");
    let result =
        download_to_path_with_options(&server.url("/file"), &dest, None, options_with_cap(50))
            .await;
    assert!(
        matches!(
            result,
            Err(DownloadError::TransferTooLarge {
                limit: 50,
                total: Some(100)
            })
        ),
        "the one-shot path must enforce the same cap, got {result:?}"
    );
    assert!(!dest.exists(), "no destination file may be created");
    assert!(
        std::fs::read_dir(dir.path()).unwrap().next().is_none(),
        "the one-shot path must leave no temporary file behind"
    );
}
