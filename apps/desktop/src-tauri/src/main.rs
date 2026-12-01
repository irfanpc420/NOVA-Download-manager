#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod store;

use std::path::PathBuf;

use nova_download_core::{download_to_path, DownloadProgress};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

#[derive(Clone, Serialize)]
struct ProgressEvent {
    task_id: String,
    received_bytes: u64,
    total_bytes: Option<u64>,
}

#[derive(Serialize)]
struct DownloadResult {
    received_bytes: u64,
    total_bytes: Option<u64>,
}

#[tauri::command]
async fn list_downloads(app: AppHandle) -> Result<Vec<store::DownloadRecord>, String> {
    store::list(&app)
}

#[tauri::command]
fn delete_download(app: AppHandle, task_id: String) -> Result<(), String> {
    store::delete(&app, &task_id)
}

#[tauri::command]
async fn start_download(
    app: AppHandle,
    task_id: String,
    url: String,
    destination: String,
) -> Result<DownloadResult, String> {
    store::upsert(&app, &task_id, &url, &destination, "running", 0, None, None)?;

    let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel::<DownloadProgress>();
    let app_for_events = app.clone();
    let id_for_events = task_id.clone();

    let event_task = tauri::async_runtime::spawn(async move {
        while let Some(progress) = receiver.recv().await {
            let _ = app_for_events.emit("download-progress", ProgressEvent {
                task_id: id_for_events.clone(),
                received_bytes: progress.received_bytes,
                total_bytes: progress.total_bytes,
            });
        }
    });

    let result = download_to_path(&url, PathBuf::from(&destination), Some(sender)).await;
    let _ = event_task.await;

    match result {
        Ok(summary) => {
            store::upsert(&app, &task_id, &url, &destination, "completed",
                summary.received_bytes, summary.total_bytes, None)?;
            Ok(DownloadResult {
                received_bytes: summary.received_bytes,
                total_bytes: summary.total_bytes,
            })
        }
        Err(error) => {
            let message = error.to_string();
            let _ = store::upsert(&app, &task_id, &url, &destination, "failed", 0, None, Some(&message));
            Err(message)
        }
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![start_download, list_downloads, delete_download])
        .run(tauri::generate_context!())
        .expect("error while running NOVA Download Manager");
}
