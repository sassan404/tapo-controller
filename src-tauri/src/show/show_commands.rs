use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri::async_runtime::spawn_blocking;
use tauri_plugin_dialog::DialogExt;

use super::automatic_show::{design_show_with, ShowDesignOptions};
use super::beat_saber::{read_map, read_map_song, MapSong, NO_LIGHT_EVENTS};
use super::light_show::Show;
use super::map_archive::Limits;
use super::midi_notes::MidiNotes;
use super::show_playback::{ShowPlayback, ShowSource, ShownShow};
use super::song_analysis::{analyze_song, AnalysisControl, SongAnalysis};
use crate::device::DeviceManager;
use crate::look_history::LookHistory;
use crate::music::live_output::OutputLabel;
use crate::music::live_session::{start_live_session, stop_live_session};
use crate::segments::SegmentColor;

const POSITION_EVENT_INTERVAL: Duration = Duration::from_millis(200);
const LARGEST_SONG_BYTES: u64 = 300 * 1024 * 1024;
pub const SONG_KINDS: [&str; 4] = ["mp3", "ogg", "flac", "wav"];

/// What the interface shows about the opened show.
#[derive(Debug, Clone, Serialize)]
pub struct ShowSummary {
    title: String,
    file_name: String,
    /// Where the lights come from, such as a map's difficulty.
    origin: String,
    length_seconds: f64,
    pub moment_count: usize,
    colors: Vec<SegmentColor>,
    /// Set for an automatic show.
    variation: Option<u32>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OpenedFile {
    Show { summary: ShowSummary },
    /// A map whose song can get an automatic show.
    NoLights { title: String },
}

/// An automatic show, which can be designed again.
pub struct Designed {
    analysis: Arc<SongAnalysis>,
    variation: u32,
}

pub struct OpenShow {
    pub shown: ShownShow,
    /// As it was opened or last saved, to tell whether it has other moments now.
    pub kept: Arc<Show>,
    pub song: Arc<[u8]>,
    pub song_kind: String,
    pub summary: ShowSummary,
    designed: Option<Designed>,
    /// The strip and the playback, while it plays.
    playing: Option<(String, Weak<ShowPlayback>)>,
    /// Where the next playback starts.
    start_seconds: f64,
    /// Made once, when the editor first asks for it.
    pub waveform: Option<Arc<Vec<f32>>>,
}

/// Whether replacing the show would lose moments that were changed in the editor.
fn has_unsaved_edits(shown: &Show, kept: &Show) -> bool {
    shown.moments != kept.moments
}

impl OpenShow {
    fn playback(&self) -> Option<(String, Arc<ShowPlayback>)> {
        let (ip, playback) = self.playing.as_ref()?;
        Some((ip.clone(), playback.upgrade()?))
    }
}

pub struct ShowState {
    pub open: Option<OpenShow>,
    /// The notes of the last MIDI file that was opened.
    pub midi: Option<MidiNotes>,
    volume: f32,
    /// The last map that had no lights, for an automatic show of its song.
    map_without_lights: Option<PathBuf>,
    /// Set to stop the analysis that runs.
    analysis_cancelled: Option<Arc<AtomicBool>>,
}

pub struct CurrentShow(pub Mutex<ShowState>);

impl Default for CurrentShow {
    fn default() -> Self {
        Self(Mutex::new(ShowState { open: None, midi: None, volume: 1.0, map_without_lights: None, analysis_cancelled: None }))
    }
}

#[derive(Clone, Serialize)]
struct ShowPositionEvent {
    seconds: f64,
    length_seconds: f64,
    paused: bool,
}

#[derive(Deserialize)]
pub struct StripRequest {
    ip: String,
}

pub fn open_limited(path: &Path, largest_bytes: u64, too_large: &str) -> Result<File, String> {
    let file = File::open(path).map_err(|error| format!("The file could not be opened: {error}"))?;
    let size = file.metadata().map_err(|error| format!("The file could not be read: {error}"))?.len();
    if size > largest_bytes {
        return Err(too_large.to_string());
    }
    Ok(file)
}

pub fn read_song_file(path: &Path) -> Result<MapSong, String> {
    let mut bytes = Vec::new();
    open_limited(path, LARGEST_SONG_BYTES, "The song file is too large")?
        .read_to_end(&mut bytes).map_err(|error| format!("The file could not be read: {error}"))?;
    let file_name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let song_kind = path.extension().map(|extension| extension.to_string_lossy().to_lowercase()).unwrap_or_default();
    let title = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_else(|| "Song".to_string());
    Ok(MapSong { song: bytes.into(), song_kind, file_name, title })
}

pub fn file_name(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn summary(show: &Show, origin: String, variation: Option<u32>) -> ShowSummary {
    ShowSummary {
        title: show.title.clone(),
        file_name: file_name(&show.song_file),
        origin,
        length_seconds: show.length_seconds,
        moment_count: show.moments.len(),
        colors: show.colors.iter().map(|&[hue, saturation, brightness, _]| SegmentColor::Color { hue, saturation, brightness }).collect(),
        variation,
    }
}

fn automatic_origin(variation: u32) -> String {
    format!("Automatic show, variation {}", variation + 1)
}

/// Tells the interface where the song is until the playback ends.
fn report_position(app: AppHandle, playback: Weak<ShowPlayback>) {
    tauri::async_runtime::spawn(async move {
        while let Some(playback) = playback.upgrade() {
            let snapshot = playback.snapshot();
            app.emit("show-position", ShowPositionEvent {
                seconds: snapshot.heard_seconds,
                length_seconds: playback.length_seconds,
                paused: snapshot.paused,
            }).ok();
            drop(playback);
            tokio::time::sleep(POSITION_EVENT_INTERVAL).await;
        }
        app.emit("show-stopped", ()).ok();
    });
}

pub async fn pick_file(app: &AppHandle, title: String, filter_name: &'static str, extensions: &'static [&'static str]) -> Result<Option<PathBuf>, String> {
    let dialog_app = app.clone();
    let chosen = spawn_blocking(move || dialog_app.dialog().file().set_title(title).add_filter(filter_name, extensions).blocking_pick_file())
        .await.map_err(|error| error.to_string())?;
    chosen.map(|chosen| chosen.into_path().map_err(|error| format!("The file could not be opened: {error}"))).transpose()
}

/// Stops what plays, and opens another show.
pub async fn replace_show(app: &AppHandle, show: Show, song: Arc<[u8]>, song_kind: String, summary: ShowSummary, designed: Option<Designed>) {
    let current = app.state::<CurrentShow>();
    let playing_ip = current.0.lock().unwrap().open.as_ref().and_then(OpenShow::playback).map(|(ip, _)| ip);
    if let Some(ip) = playing_ip {
        stop_live_session(app, &ip, "another show was opened").await;
    }
    let show = Arc::new(show);
    current.0.lock().unwrap().open = Some(OpenShow {
        shown: Arc::new(Mutex::new(show.clone())),
        kept: show,
        song,
        song_kind,
        summary,
        designed,
        playing: None,
        start_seconds: 0.0,
        waveform: None,
    });
}

/// Studies a song in the background, telling the interface how far it got, and opens its show.
async fn open_automatic_show(
    app: &AppHandle,
    song: MapSong,
    song_file: PathBuf,
    in_archive: bool,
    design: ShowDesignOptions,
) -> Result<ShowSummary, String> {
    let cancelled = Arc::new(AtomicBool::new(false));
    if let Some(earlier) = app.state::<CurrentShow>().0.lock().unwrap().analysis_cancelled.replace(cancelled.clone()) {
        earlier.store(true, Ordering::Relaxed);
    }
    let (progress_app, analysis_song, song_kind) = (app.clone(), song.song.clone(), song.song_kind.clone());
    let analysis = spawn_blocking(move || {
        let mut last_reported = -1.0;
        let mut progress = |fraction: f32| {
            if fraction - last_reported >= 0.01 || fraction >= 1.0 {
                last_reported = fraction;
                progress_app.emit("song-analysis-progress", fraction).ok();
            }
        };
        analyze_song(analysis_song, &song_kind, AnalysisControl { cancelled: &cancelled, progress: &mut progress })
    }).await.map_err(|error| error.to_string())??;

    let design = design.corrected();
    let mut show = design_show_with(&analysis, 0, &song.title, song_file, &design);
    if in_archive {
        show.song_in_archive = Some(song.file_name);
    }
    let summary = summary(&show, automatic_origin(0), Some(0));
    replace_show(app, show, song.song, song.song_kind, summary.clone(), Some(Designed { analysis: Arc::new(analysis), variation: 0 })).await;
    Ok(summary)
}

/// Asks for a Beat Saber map and opens it. Returns `None` when no file was chosen.
#[tauri::command]
pub async fn open_map(app: AppHandle, current: State<'_, CurrentShow>) -> Result<Option<OpenedFile>, String> {
    let Some(path) = pick_file(&app, "Open a Beat Saber map".to_string(), "Beat Saber map", &["zip"]).await? else { return Ok(None) };
    let map_path = path.clone();
    let opened = spawn_blocking(move || {
        let limits = Limits::default();
        let file = open_limited(&map_path, limits.archive_bytes, "The file is too large for a map")?;
        read_map(BufReader::new(file), &map_path, limits)
    }).await.map_err(|error| error.to_string())?;
    let map = match opened {
        Ok(map) => map,
        Err(error) if error == NO_LIGHT_EVENTS => {
            current.0.lock().unwrap().map_without_lights = Some(path.clone());
            return Ok(Some(OpenedFile::NoLights { title: file_name(&path) }));
        }
        Err(error) => return Err(error),
    };
    let summary = summary(&map.show, map.difficulty.clone(), None);
    replace_show(&app, map.show, map.song, map.song_kind, summary.clone(), None).await;
    Ok(Some(OpenedFile::Show { summary }))
}

/// Asks for a song and designs a show for it. Returns `None` when no file was chosen.
#[tauri::command]
pub async fn open_song(design: ShowDesignOptions, app: AppHandle) -> Result<Option<ShowSummary>, String> {
    let Some(path) = pick_file(&app, "Open a song".to_string(), "Song", &SONG_KINDS).await? else { return Ok(None) };
    let song_path = path.clone();
    let song = spawn_blocking(move || read_song_file(&song_path)).await.map_err(|error| error.to_string())??;
    open_automatic_show(&app, song, path, false, design).await.map(Some)
}

/// Designs a show for the song of the last map that had no lights.
#[tauri::command]
pub async fn design_show_for_map(
    design: ShowDesignOptions,
    app: AppHandle,
    current: State<'_, CurrentShow>,
) -> Result<ShowSummary, String> {
    let path = current.0.lock().unwrap().map_without_lights.clone().ok_or("Open the map again")?;
    let map_path = path.clone();
    let song = spawn_blocking(move || {
        let limits = Limits::default();
        let file = open_limited(&map_path, limits.archive_bytes, "The file is too large for a map")?;
        read_map_song(BufReader::new(file), limits)
    }).await.map_err(|error| error.to_string())??;
    open_automatic_show(&app, song, path, true, design).await
}

#[tauri::command]
pub fn cancel_song_analysis(current: State<'_, CurrentShow>) {
    if let Some(cancelled) = current.0.lock().unwrap().analysis_cancelled.take() {
        cancelled.store(true, Ordering::Relaxed);
    }
}

/// Designs another show for the same song. A playing show changes at once.
#[tauri::command]
pub fn next_variation(design: ShowDesignOptions, current: State<'_, CurrentShow>) -> Result<ShowSummary, String> {
    let mut state = current.0.lock().unwrap();
    let open = state.open.as_mut().ok_or("Open a song first")?;
    let designed = open.designed.as_mut().ok_or("Only an automatic show has variations")?;
    designed.variation = designed.variation.wrapping_add(1);
    let earlier = open.shown.lock().unwrap().clone();
    let design = design.corrected();
    let mut show = design_show_with(&designed.analysis, designed.variation, &earlier.title, earlier.song_file.clone(), &design);
    show.song_in_archive = earlier.song_in_archive.clone();
    open.summary = summary(&show, automatic_origin(designed.variation), Some(designed.variation));
    let show = Arc::new(show);
    open.kept = show.clone();
    *open.shown.lock().unwrap() = show;
    Ok(open.summary.clone())
}

/// The title of the open show if it has changes that are not saved, so that the interface asks
/// before it replaces the show.
#[tauri::command]
pub fn unsaved_show_title(current: State<'_, CurrentShow>) -> Option<String> {
    let state = current.0.lock().unwrap();
    let open = state.open.as_ref()?;
    let shown = open.shown.lock().unwrap().clone();
    has_unsaved_edits(&shown, &open.kept).then(|| shown.title.clone())
}

/// The show that is open, for an interface that was closed meanwhile.
#[tauri::command]
pub fn open_show(current: State<'_, CurrentShow>) -> Option<ShowSummary> {
    current.0.lock().unwrap().open.as_ref().map(|open| open.summary.clone())
}

/// Plays the open show on this strip, or goes on after a pause.
#[tauri::command]
pub async fn play_show(
    req: StripRequest,
    app: AppHandle,
    current: State<'_, CurrentShow>,
    history: State<'_, LookHistory>,
) -> Result<(), String> {
    let (shown, song, song_kind, start_seconds, volume, playing) = {
        let state = current.0.lock().unwrap();
        let open = state.open.as_ref().ok_or("Open a map or a song first")?;
        (open.shown.clone(), open.song.clone(), open.song_kind.clone(), open.start_seconds, state.volume, open.playback())
    };
    if let Some((playing_ip, playback)) = playing {
        if playing_ip == req.ip {
            playback.resume();
            return Ok(());
        }
        stop_live_session(&app, &playing_ip, "another strip started the show").await;
    }

    let before = crate::look_history::read_look_of(app.state::<DeviceManager>().inner(), &req.ip).await;
    let length_seconds = shown.lock().unwrap().length_seconds;
    let playback = Arc::new(spawn_blocking(move || ShowPlayback::start(song, song_kind, start_seconds, volume, length_seconds))
        .await.map_err(|error| error.to_string())??);
    let source_playback = playback.clone();
    start_live_session(&app, &req.ip, OutputLabel::music(), move |started| Ok(ShowSource::new(source_playback, shown, started.segment_count)), |_| {}).await?;
    if let Some(look) = before {
        history.remember(&req.ip, look);
    }
    // Only now, as starting reads the strip first
    playback.resume();
    if let Some(open) = current.0.lock().unwrap().open.as_mut() {
        open.playing = Some((req.ip, Arc::downgrade(&playback)));
        open.start_seconds = 0.0;
    }
    report_position(app, Arc::downgrade(&playback));
    Ok(())
}

#[tauri::command]
pub fn pause_show(current: State<'_, CurrentShow>) {
    if let Some((_, playback)) = current.0.lock().unwrap().open.as_ref().and_then(OpenShow::playback) {
        playback.pause();
    }
}

/// Moves in the song, also before it plays.
#[tauri::command]
pub fn seek_show(seconds: f64, current: State<'_, CurrentShow>) -> Result<(), String> {
    let mut state = current.0.lock().unwrap();
    let Some(open) = state.open.as_mut() else { return Ok(()) };
    let length_seconds = open.shown.lock().unwrap().length_seconds;
    let seconds = if seconds.is_finite() { seconds.clamp(0.0, length_seconds) } else { 0.0 };
    match open.playback() {
        Some((_, playback)) => playback.seek(seconds),
        None => {
            open.start_seconds = seconds;
            Ok(())
        }
    }
}

/// From 0 to 1.
#[tauri::command]
pub fn set_show_volume(volume: f32, current: State<'_, CurrentShow>) {
    let mut state = current.0.lock().unwrap();
    state.volume = if volume.is_finite() { volume.clamp(0.0, 1.0) } else { 1.0 };
    if let Some((_, playback)) = state.open.as_ref().and_then(OpenShow::playback) {
        playback.set_volume(state.volume);
    }
}

/// Stops the song and gives the lights back.
#[tauri::command]
pub async fn stop_show(req: StripRequest, app: AppHandle, current: State<'_, CurrentShow>) -> Result<(), String> {
    stop_live_session(&app, &req.ip, "Stop").await;
    if let Some(open) = current.0.lock().unwrap().open.as_mut() {
        open.start_seconds = 0.0;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::light_show::{Action, Moment, StripPart};

    #[test]
    fn only_moments_that_differ_from_the_kept_show_are_unsaved() {
        let moment = |seconds| Moment {
            seconds, part: StripPart { start: 0.0, end: 1.0 }, action: Action::Flash, color: [0, 100, 100, 0], strength: 0.7, priority: 3,
        };
        let kept = Show {
            title: "Song".to_string(), song_file: PathBuf::from("song.mp3"), song_in_archive: None, length_seconds: 60.0,
            colors: vec![[0, 100, 100, 0]], beats: vec![1.0], moments: vec![moment(1.0), moment(1.1)],
        };
        assert!(!has_unsaved_edits(&kept, &kept));

        // The editor sends every moment back, which alone is no change
        let sent = serde_json::from_str::<Show>(&serde_json::to_string(&kept).unwrap()).unwrap().validated().unwrap();
        assert!(!has_unsaved_edits(&sent, &kept));

        let mut edited = sent.clone();
        edited.moments.push(moment(2.0));
        assert!(has_unsaved_edits(&edited, &kept));
        edited.moments.pop();
        assert!(!has_unsaved_edits(&edited, &kept), "undone");
    }
}
