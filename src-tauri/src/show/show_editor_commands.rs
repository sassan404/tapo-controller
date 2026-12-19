use std::sync::Arc;
use tauri::{AppHandle, State};
use tauri::async_runtime::spawn_blocking;

use super::light_show::{Moment, Show};
use super::midi_notes::{moments_from_notes, read_midi, MidiTrack, TrackAssignment, LARGEST_MIDI_BYTES};
use super::show_commands::{open_limited, pick_file, CurrentShow, ShowSummary};
use super::waveform::waveform;
use std::io::Read;

/// The open show with all its moments, for the editor.
#[tauri::command]
pub fn edited_show(current: State<'_, CurrentShow>) -> Option<Show> {
    current.0.lock().unwrap().open.as_ref().map(|open| open.shown.lock().unwrap().as_ref().clone())
}

/// Replaces the moments of the open copy. A playing show changes at once.
#[tauri::command]
pub fn update_show_moments(moments: Vec<Moment>, current: State<'_, CurrentShow>) -> Result<ShowSummary, String> {
    let mut state = current.0.lock().unwrap();
    let open = state.open.as_mut().ok_or("Open a show first")?;
    let mut show = open.shown.lock().unwrap().as_ref().clone();
    show.moments = moments;
    let show = show.validated()?;
    open.summary.moment_count = show.moments.len();
    *open.shown.lock().unwrap() = Arc::new(show);
    Ok(open.summary.clone())
}

/// The loudness of the song every hundredth of a second, from 0 to 1.
#[tauri::command]
pub async fn song_waveform(current: State<'_, CurrentShow>) -> Result<Arc<Vec<f32>>, String> {
    let (song, song_kind, made) = {
        let state = current.0.lock().unwrap();
        let open = state.open.as_ref().ok_or("Open a show first")?;
        (open.song.clone(), open.song_kind.clone(), open.waveform.clone())
    };
    if let Some(made) = made {
        return Ok(made);
    }
    let points = Arc::new(spawn_blocking(move || waveform(song.clone(), &song_kind)).await.map_err(|error| error.to_string())??);
    if let Some(open) = current.0.lock().unwrap().open.as_mut() {
        open.waveform = Some(points.clone());
    }
    Ok(points)
}

/// Asks for a MIDI file and lists its tracks. Returns `None` when no file was chosen.
#[tauri::command]
pub async fn open_midi(app: AppHandle, current: State<'_, CurrentShow>) -> Result<Option<Vec<MidiTrack>>, String> {
    let Some(path) = pick_file(&app, "Open a notes file".to_string(), "MIDI", &["mid", "midi"]).await? else { return Ok(None) };
    let notes = spawn_blocking(move || {
        let mut bytes = Vec::new();
        open_limited(&path, LARGEST_MIDI_BYTES, "The notes file is too large")?
            .read_to_end(&mut bytes).map_err(|error| format!("The file could not be read: {error}"))?;
        read_midi(&bytes)
    }).await.map_err(|error| error.to_string())??;
    let tracks = notes.tracks.clone();
    current.0.lock().unwrap().midi = Some(notes);
    Ok(Some(tracks))
}

/// The moments for the chosen tracks of the last MIDI file, for the editor to add.
#[tauri::command]
pub fn midi_moments(assignments: Vec<TrackAssignment>, shift_seconds: f64, current: State<'_, CurrentShow>) -> Result<Vec<Moment>, String> {
    let state = current.0.lock().unwrap();
    let notes = state.midi.as_ref().ok_or("Open a notes file first")?;
    let length_seconds = state.open.as_ref().ok_or("Open a show first")?.shown.lock().unwrap().length_seconds;
    let shift_seconds = if shift_seconds.is_finite() { shift_seconds.clamp(-600.0, 600.0) } else { 0.0 };
    Ok(moments_from_notes(notes, &assignments, shift_seconds, length_seconds))
}
