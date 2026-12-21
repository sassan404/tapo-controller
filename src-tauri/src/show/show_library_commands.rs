use std::io::BufReader;
use std::path::PathBuf;
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri::async_runtime::spawn_blocking;

use super::beat_saber::{read_map_song, MapSong};
use super::map_archive::Limits;
use super::show_commands::{file_name, open_limited, pick_file, read_song_file, replace_show, summary, CurrentShow, ShowSummary, SONG_KINDS};
use super::show_library::{SavedShow, SavedShowSummary, ShowLibrary};

pub struct ShowLibraryState(pub ShowLibrary);

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OpenedSavedShow {
    Show { summary: ShowSummary },
    /// The song is no longer where it was saved.
    SongMissing { song_name: String },
}

fn read_song(saved: &SavedShow) -> Result<MapSong, String> {
    let path = &saved.show.song_file;
    if saved.show.song_in_archive.is_some() {
        let limits = Limits::default();
        read_map_song(BufReader::new(open_limited(path, limits.archive_bytes, "The file is too large for a map")?), limits)
    } else {
        read_song_file(path)
    }
}

/// Opens a copy of a saved show, which stays as it is until it is saved again under a name.
async fn open_saved(app: &AppHandle, library: &ShowLibrary, id: &str) -> Result<OpenedSavedShow, String> {
    let saved = library.load(id)?;
    if !saved.show.song_file.is_file() {
        return Ok(OpenedSavedShow::SongMissing { song_name: file_name(&saved.show.song_file) });
    }
    let (saved, song) = spawn_blocking(move || read_song(&saved).map(|song| (saved, song))).await.map_err(|error| error.to_string())??;
    let summary = summary(&saved.show, format!("Saved show: {}", saved.name), None);
    replace_show(app, saved.show, song.song, song.song_kind, summary.clone(), None).await;
    Ok(OpenedSavedShow::Show { summary })
}

#[tauri::command]
pub fn list_saved_shows(library: State<'_, ShowLibraryState>) -> Result<Vec<SavedShowSummary>, String> {
    library.0.list()
}

/// Saves the open show, with all its changes, as a new saved show.
#[tauri::command]
pub fn save_show(name: String, library: State<'_, ShowLibraryState>, current: State<'_, CurrentShow>) -> Result<String, String> {
    let show = current.0.lock().unwrap().open.as_ref().ok_or("Open a show first")?.shown.lock().unwrap().clone();
    let id = library.0.save(&name, show.as_ref().clone())?;
    if let Some(open) = current.0.lock().unwrap().open.as_mut() {
        open.kept = show;
    }
    Ok(id)
}

#[tauri::command]
pub async fn open_saved_show(id: String, app: AppHandle, library: State<'_, ShowLibraryState>) -> Result<OpenedSavedShow, String> {
    open_saved(&app, &library.0, &id).await
}

/// Asks where a moved song is now, remembers it and opens the show. Returns `None` when no file was chosen.
#[tauri::command]
pub async fn find_saved_song(id: String, app: AppHandle, library: State<'_, ShowLibraryState>) -> Result<Option<OpenedSavedShow>, String> {
    let saved = library.0.load(&id)?;
    let extensions: &'static [&'static str] = if saved.show.song_in_archive.is_some() { &["zip"] } else { &SONG_KINDS };
    let title = format!("Where is {} now?", file_name(&saved.show.song_file));
    let Some(path): Option<PathBuf> = pick_file(&app, title, "Song", extensions).await? else { return Ok(None) };
    library.0.move_song(&id, path)?;
    open_saved(&app, &library.0, &id).await.map(Some)
}

#[tauri::command]
pub fn rename_saved_show(id: String, name: String, library: State<'_, ShowLibraryState>) -> Result<(), String> {
    library.0.rename(&id, &name)
}

#[tauri::command]
pub fn delete_saved_show(id: String, library: State<'_, ShowLibraryState>) -> Result<(), String> {
    library.0.delete(&id)
}
