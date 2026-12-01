#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod store;

use std::{collections::HashMap, path::PathBuf, sync::Mutex};

use nova_download_core::{download_resumable, ResumeProgress};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
struct DownloadTasks(Mutex<HashMap<String, CancellationToken>>);

#[derive(Clone, Serialize)]
struct ProgressEvent {
    task_id: String,
    received_bytes: u64,
    total_bytes: Option<u64>,
    resumed: bool,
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
fn cancel_download(tasks: State<'_, DownloadTasks>, task_id: String) -> Result<(), String> {
    let guard = tasks.0.lock().map_err(|_| "download task lock is poisoned".to_string())?;
    match guard.get(&task_id) {
        Some(token) => { token.cancel(); Ok(()) }
        None => Err("download is not active".to_string()),
    }
}

#[tauri::command]
async fn start_download(
    app: AppHandle,
    tasks: State<'_, DownloadTasks>,
    task_id: String,
    url: String,
    destination: String,
) -> Result<DownloadResult, String> {
    let cancellation = CancellationToken::new();
    {
        let mut guard = tasks.0.lock().map_err(|_| "download task lock is poisoned".to_string())?;
        if guard.contains_key(&task_id) {
            return Err("download task is already active".to_string());
        }
        guard.insert(task_id.clone(), cancellation.clone());
    }

    if let Err(error) = store::upsert(&app, &task_id, &url, &destination, "running", 0, None, None) {
        if let Ok(mut guard) = tasks.0.lock() { guard.remove(&task_id); }
        return Err(error);
    }

    let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel::<ResumeProgress>();
    let app_for_events = app.clone();
    let id_for_events = task_id.clone();

    let event_task = tauri::async_runtime::spawn(async move {
        while let Some(progress) = receiver.recv().await {
            let _ = app_for_events.emit("download-progress", ProgressEvent {
                task_id: id_for_events.clone(),
                received_bytes: progress.received_bytes,
                total_bytes: progress.total_bytes,
                resumed: progress.resumed,
            });
        }
    });

    let result = download_resumable(
        &url, PathBuf::from(&destination), Some(sender), cancellation,
    ).await;
    let _ = event_task.await;
    if let Ok(mut guard) = tasks.0.lock() { guard.remove(&task_id); }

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
            let state = if matches!(&error, nova_download_core::ResumeError::Cancelled) { "cancelled" } else { "failed" };
            let message = error.to_string();
            let _ = store::upsert(&app, &task_id, &url, &destination, state, 0, None, Some(&message));
            Err(message)
        }
    }
}

fn main() {
    tauri::Builder::default()
        .manage(DownloadTasks::default())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![start_download, list_downloads, delete_download, cancel_download])
        .run(tauri::generate_context!())
        .expect("error while running NOVA Download Manager");
}
