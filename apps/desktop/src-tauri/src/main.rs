#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod store;

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use nova_download_core::{download_with_retry, ResumeProgress, RetryPolicy};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

struct DownloadTasks {
    active: Mutex<HashMap<String, CancellationToken>>,
    slots: Arc<Semaphore>,
}

impl Default for DownloadTasks {
    fn default() -> Self {
        Self {
            active: Mutex::new(HashMap::new()),
            slots: Arc::new(Semaphore::new(3)),
        }
    }
}

#[derive(Clone, Serialize)]
struct ProgressEvent {
    task_id: String,
    received_bytes: u64,
    total_bytes: Option<u64>,
    resumed: bool,
}

#[derive(Clone, Serialize)]
struct StateEvent {
    task_id: String,
    state: String,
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
    let guard = tasks
        .active
        .lock()
        .map_err(|_| "download task lock is poisoned".to_string())?;
    match guard.get(&task_id) {
        Some(token) => {
            token.cancel();
            Ok(())
        }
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
    let slots = tasks.slots.clone();
    {
        let mut guard = tasks
            .active
            .lock()
            .map_err(|_| "download task lock is poisoned".to_string())?;
        if guard.contains_key(&task_id) {
            return Err("download task is already active".to_string());
        }
        guard.insert(task_id.clone(), cancellation.clone());
    }

    if let Err(error) = store::upsert(&app, &task_id, &url, &destination, "queued", 0, None, None) {
        if let Ok(mut guard) = tasks.active.lock() {
            guard.remove(&task_id);
        }
        return Err(error);
    }

    let _ = app.emit(
        "download-state",
        StateEvent {
            task_id: task_id.clone(),
            state: "queued".into(),
        },
    );
    let permit = tokio::select! {
        _ = cancellation.cancelled() => {
            if let Ok(mut guard) = tasks.active.lock() { guard.remove(&task_id); }
            let _ = store::upsert(&app, &task_id, &url, &destination, "cancelled", 0, None, Some("Cancelled while waiting in queue"));
            let _ = app.emit("download-state", StateEvent { task_id, state: "cancelled".into() });
            return Err("download was cancelled while queued".into());
        }
        permit = slots.acquire_owned() => permit.map_err(|_| "download queue is unavailable".to_string())?,
    };
    if let Err(error) = store::upsert(&app, &task_id, &url, &destination, "running", 0, None, None)
    {
        drop(permit);
        if let Ok(mut guard) = tasks.active.lock() {
            guard.remove(&task_id);
        }
        return Err(error);
    }
    let _ = app.emit(
        "download-state",
        StateEvent {
            task_id: task_id.clone(),
            state: "running".into(),
        },
    );

    let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel::<ResumeProgress>();
    let app_for_events = app.clone();
    let id_for_events = task_id.clone();
    let url_for_events = url.clone();
    let destination_for_events = destination.clone();

    let event_task = tauri::async_runtime::spawn(async move {
        let mut last_persist = tokio::time::Instant::now();
        while let Some(progress) = receiver.recv().await {
            if last_persist.elapsed() >= Duration::from_millis(750) {
                let _ = store::upsert(
                    &app_for_events,
                    &id_for_events,
                    &url_for_events,
                    &destination_for_events,
                    "running",
                    progress.received_bytes,
                    progress.total_bytes,
                    None,
                );
                last_persist = tokio::time::Instant::now();
            }
            let _ = app_for_events.emit(
                "download-progress",
                ProgressEvent {
                    task_id: id_for_events.clone(),
                    received_bytes: progress.received_bytes,
                    total_bytes: progress.total_bytes,
                    resumed: progress.resumed,
                },
            );
        }
    });

    let result = download_with_retry(
        &url,
        PathBuf::from(&destination),
        Some(sender),
        cancellation,
        RetryPolicy::default(),
    )
    .await;
    let _ = event_task.await;
    drop(permit);
    if let Ok(mut guard) = tasks.active.lock() {
        guard.remove(&task_id);
    }

    match result {
        Ok(summary) => {
            store::upsert(
                &app,
                &task_id,
                &url,
                &destination,
                "completed",
                summary.received_bytes,
                summary.total_bytes,
                None,
            )?;
            let _ = app.emit(
                "download-state",
                StateEvent {
                    task_id: task_id.clone(),
                    state: "completed".into(),
                },
            );
            Ok(DownloadResult {
                received_bytes: summary.received_bytes,
                total_bytes: summary.total_bytes,
            })
        }
        Err(error) => {
            let state = if matches!(&error, nova_download_core::ResumeError::Cancelled) {
                "cancelled"
            } else {
                "failed"
            };
            let message = error.to_string();
            let _ = app.emit(
                "download-state",
                StateEvent {
                    task_id: task_id.clone(),
                    state: state.into(),
                },
            );
            let _ = store::set_state(&app, &task_id, state, Some(&message));
            Err(message)
        }
    }
}

fn main() {
    tauri::Builder::default()
        .manage(DownloadTasks::default())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            start_download,
            list_downloads,
            delete_download,
            cancel_download
        ])
        .run(tauri::generate_context!())
        .expect("error while running NOVA Download Manager");
}
