//! The commands behind the Logs screen: reading the history, clearing it,
//! saving a copy, and switching detailed logging on and off.
use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::logging::{self, ErrorFlag, LogDetail, MAX_READ_BYTES};

const LOG_FILE_NAME: &str = "tapo-controller";

/// Everything the Logs screen shows, read in one call.
#[derive(Serialize)]
pub struct LogsView {
    text: String,
    folder: String,
    total_size_bytes: u64,
    detailed: bool,
    turns_off_at: Option<String>,
}

#[derive(Serialize)]
pub struct DetailStatus {
    detailed: bool,
    turns_off_at: Option<String>,
}

fn detail_status(detail: &LogDetail) -> DetailStatus {
    DetailStatus {
        detailed: detail.is_enabled(),
        turns_off_at: detail.turns_off_at().map(|time| time.format("%Y-%m-%d %H:%M:%S").to_string()),
    }
}

fn log_folder(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_log_dir().map_err(|error| error.to_string())
}

/// Reads the newest history from the log folder, clearing the "new errors" dot.
#[tauri::command]
pub async fn read_logs(app: AppHandle, detail: State<'_, LogDetail>, error_flag: State<'_, ErrorFlag>) -> Result<LogsView, String> {
    let folder = log_folder(&app)?;
    let folder_display = folder.to_string_lossy().into_owned();
    let (text, total_size_bytes) = tauri::async_runtime::spawn_blocking(move || {
        logging::read_log_history(&folder, LOG_FILE_NAME, MAX_READ_BYTES)
    }).await.map_err(|error| error.to_string())?;
    error_flag.take();
    Ok(LogsView {
        text,
        folder: folder_display,
        total_size_bytes,
        detailed: detail.is_enabled(),
        turns_off_at: detail.turns_off_at().map(|time| time.format("%Y-%m-%d %H:%M:%S").to_string()),
    })
}

/// Switches detailed logging, which takes effect at once and turns off after an hour.
#[tauri::command]
pub fn set_log_detail(enabled: bool, detail: State<'_, LogDetail>) -> DetailStatus {
    detail.set_enabled(enabled);
    detail_status(&detail)
}

/// Whether an error was logged since the Logs screen was last opened.
#[tauri::command]
pub fn has_unread_errors(error_flag: State<'_, ErrorFlag>) -> bool {
    error_flag.is_set()
}

/// Removes the history and starts a new file.
#[tauri::command]
pub fn clear_logs(app: AppHandle) -> Result<(), String> {
    let folder = log_folder(&app)?;
    logging::clear_log_history(&folder, LOG_FILE_NAME)?;
    log::info!("Log history cleared");
    Ok(())
}

/// Asks where to save the already hidden history, then writes it there.
#[tauri::command]
pub async fn save_logs_copy(app: AppHandle) -> Result<(), String> {
    let folder = log_folder(&app)?;
    let (text, _) = tauri::async_runtime::spawn_blocking(move || {
        logging::read_log_history(&folder, LOG_FILE_NAME, MAX_READ_BYTES)
    }).await.map_err(|error| error.to_string())?;
    let dialog_app = app.clone();
    let chosen = tauri::async_runtime::spawn_blocking(move || {
        dialog_app.dialog().file()
            .set_title("Save a copy of the logs")
            .add_filter("Log", &["log", "txt"])
            .set_file_name("tapo-controller.log")
            .blocking_save_file()
    }).await.map_err(|error| error.to_string())?;
    let Some(path) = chosen else { return Ok(()) }; // The user cancelled.
    let path = path.into_path().map_err(|error| format!("The log copy could not be saved: {error}"))?;
    std::fs::write(&path, text).map_err(|error| format!("The log copy could not be saved: {error}"))?;
    Ok(())
}
