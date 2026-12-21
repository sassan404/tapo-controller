use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri::async_runtime::spawn_blocking;
use tokio::time::Instant;

use super::beat_detection::{BeatLine, GraphStep, Tempo};
use super::click_player::ClickPlayer;
use super::color_sets::{all_color_sets, palette, ColorSet};
use super::light_delay::{ClickFlashes, LightDelays, MAXIMUM_LIGHT_DELAY_MILLISECONDS};
use super::live_music::{MusicChoices, MusicSettings, MusicSource};
use super::live_output::{LiveOutputReport, OutputLabel};
use super::live_session::{live_output_status, start_live_session, stop_live_session};
use super::sound_analysis::SoundLevels;
use super::sound_devices::{list_microphones, Microphone};
use super::sound_input::{SoundInput, SoundSource};
use crate::commands::{SceneLibraryState, StorageState};
use crate::device::{DeviceManager, RawSegmentData};
use crate::look_history::LookHistory;

const SOUND_EVENT_INTERVAL: Duration = Duration::from_millis(50);

/// The music that plays, which can be changed while it runs. It ends when the strip stops it, and
/// with it the listening.
#[derive(Default)]
pub struct CurrentMusic(Mutex<Option<PlayingMusic>>);

struct PlayingMusic {
    ip: String,
    choices: Weak<Mutex<MusicChoices>>,
    earlier_lights: RawSegmentData,
    segment_count: usize,
}

#[derive(Clone, Serialize)]
struct SoundEvent {
    source: SoundSource,
    levels: SoundLevels,
    spectrum: [f32; 16],
    silent: bool,
    beat_count: u64,
    hit_counts: [u64; 3],
    tempo: Option<Tempo>,
    problem: String,
    /// Every analysis step since the last event.
    steps: Vec<GraphStep>,
    step_milliseconds: f32,
}

#[derive(Deserialize)]
pub struct StripRequest {
    ip: String,
}

#[derive(Deserialize)]
pub struct StartMusicRequest {
    ip: String,
    source: SoundSource,
    settings: MusicSettings,
}

#[derive(Deserialize)]
pub struct LightDelayRequest {
    ip: String,
    milliseconds: u16,
}

/// Tells the interface what the input hears until it is dropped.
fn report_sound(app: AppHandle, input: Weak<SoundInput>) {
    tauri::async_runtime::spawn(async move {
        while let Some(input) = input.upgrade() {
            let sound = input.sound.lock().unwrap().clone();
            let (steps, step_milliseconds) = input.take_steps();
            app.emit("sound-levels", SoundEvent {
                source: input.source.clone(),
                levels: sound.levels,
                spectrum: sound.spectrum,
                silent: sound.silent,
                beat_count: sound.beat_count,
                hit_counts: sound.hits.map(|hit| hit.count),
                tempo: sound.tempo,
                problem: sound.problem,
                steps,
                step_milliseconds,
            }).ok();
            drop(input);
            tokio::time::sleep(SOUND_EVENT_INTERVAL).await;
        }
        app.emit("sound-stopped", ()).ok();
    });
}

fn start_input(app: &AppHandle, source: SoundSource, beat_line: Option<BeatLine>, hit_threshold: f32) -> Arc<SoundInput> {
    let input = Arc::new(SoundInput::start_with_settings(source, beat_line, hit_threshold));
    report_sound(app.clone(), Arc::downgrade(&input));
    input
}

/// The strip that plays music, if any.
fn playing_ip(current: &CurrentMusic) -> Option<String> {
    current.0.lock().unwrap().as_ref().filter(|playing| playing.choices.strong_count() > 0).map(|playing| playing.ip.clone())
}

/// The choices of the music that plays, if any.
fn playing_choices(current: &CurrentMusic) -> Option<(Arc<Mutex<MusicChoices>>, RawSegmentData, usize)> {
    let current = current.0.lock().unwrap();
    let playing = current.as_ref()?;
    Some((playing.choices.upgrade()?, playing.earlier_lights.clone(), playing.segment_count))
}

#[tauri::command]
pub fn music_color_sets() -> Vec<ColorSet> {
    all_color_sets()
}

#[tauri::command]
pub async fn microphones() -> Result<Vec<Microphone>, String> {
    spawn_blocking(list_microphones).await.map_err(|error| error.to_string())?
}

/// Starts listening and lights the strip with the music, until it is stopped.
#[tauri::command]
pub async fn start_music(
    req: StartMusicRequest,
    app: AppHandle,
    history: State<'_, LookHistory>,
) -> Result<(), String> {
    // Only one strip plays music
    let other_ip = playing_ip(&app.state::<CurrentMusic>()).filter(|ip| *ip != req.ip);
    if let Some(other_ip) = other_ip {
        stop_live_session(&app, &other_ip, "another strip started music").await;
    }

    let ip = req.ip.clone();
    let settings = req.settings.corrected();
    let before = crate::look_history::read_look_of(app.state::<DeviceManager>().inner(), &ip).await;
    let (source_app, session_ip) = (app.clone(), ip.clone());
    let result = start_live_session(&app, &session_ip, OutputLabel::music(), move |started| {
        let saved_scenes = source_app.state::<SceneLibraryState>().0.list().unwrap_or_default();
        let palette = palette(&settings.colors, started.segment_count, &started.earlier_lights, &saved_scenes)?;
        let beat_line = settings.beat_line;
        let hit_threshold = settings.hit_threshold;
        let choices = Arc::new(Mutex::new(MusicChoices {
            settings,
            palette,
            input: start_input(&source_app, req.source, beat_line, hit_threshold),
        }));
        *source_app.state::<CurrentMusic>().0.lock().unwrap() = Some(PlayingMusic {
            ip: req.ip,
            choices: Arc::downgrade(&choices),
            earlier_lights: started.earlier_lights.clone(),
            segment_count: started.segment_count,
        });
        Ok(MusicSource::new(choices))
    }, |_| {}).await;
    if result.is_ok() {
        if let Some(look) = before {
            history.remember(&ip, look);
        }
    }
    result
}

/// Changes the style, colors or sliders of the music that plays. Not async, so that the many
/// changes of a slider keep their order.
#[tauri::command]
pub fn update_music(settings: MusicSettings, current: State<'_, CurrentMusic>, library: State<'_, SceneLibraryState>) -> Result<(), String> {
    change_playing_music(settings, &current, &library)
}

/// Gives the music that plays another look or a surprise, which is a step to go back over.
#[tauri::command]
pub async fn change_music_look(
    settings: MusicSettings,
    current: State<'_, CurrentMusic>,
    library: State<'_, SceneLibraryState>,
    devices: State<'_, DeviceManager>,
    history: State<'_, LookHistory>,
) -> Result<(), String> {
    let before = match playing_ip(&current) {
        Some(ip) => crate::look_history::read_look_of(&devices, &ip).await.map(|look| (ip, look)),
        None => None,
    };
    change_playing_music(settings, &current, &library)?;
    if let Some((ip, look)) = before {
        history.remember(&ip, look);
    }
    Ok(())
}

fn change_playing_music(settings: MusicSettings, current: &CurrentMusic, library: &SceneLibraryState) -> Result<(), String> {
    let settings = settings.corrected();
    let Some((choices, earlier_lights, segment_count)) = playing_choices(current) else { return Ok(()) };
    let mut choices = choices.lock().unwrap();
    if settings.colors != choices.settings.colors {
        let saved_scenes = library.0.list().unwrap_or_default();
        choices.palette = palette(&settings.colors, segment_count, &earlier_lights, &saved_scenes)?;
    }
    let beat_line = settings.beat_line;
    let hit_threshold = settings.hit_threshold;
    choices.settings = settings;
    choices.input.set_beat_line(beat_line);
    choices.input.set_hit_threshold(hit_threshold);
    Ok(())
}

/// Listens to something else while the music plays.
#[tauri::command]
pub fn change_music_source(source: SoundSource, app: AppHandle, current: State<'_, CurrentMusic>) {
    if let Some((choices, _, _)) = playing_choices(&current) {
        let (beat_line, hit_threshold) = {
            let choices = choices.lock().unwrap();
            (choices.settings.beat_line, choices.settings.hit_threshold)
        };
        let input = start_input(&app, source, beat_line, hit_threshold);
        choices.lock().unwrap().input = input;
    }
}

/// Plays a click every 2 seconds and flashes the strip with it, until the music is stopped.
#[tauri::command]
pub async fn start_calibration(req: StripRequest, app: AppHandle) -> Result<(), String> {
    let last_click = Arc::new(Mutex::new(None));
    let click_time = last_click.clone();
    let click_player = spawn_blocking(move || ClickPlayer::start(move |heard_at| {
        *click_time.lock().unwrap() = Some(Instant::from_std(heard_at));
    })).await.map_err(|error| error.to_string())??;
    start_live_session(&app, &req.ip, OutputLabel::music(), |started| Ok(ClickFlashes::new(last_click, Some(click_player), started.segment_count)), |_| {}).await
}

#[tauri::command]
pub async fn stop_music(req: StripRequest, app: AppHandle) -> Result<(), String> {
    stop_live_session(&app, &req.ip, "Stop").await;
    Ok(())
}

#[tauri::command]
pub async fn music_status(req: StripRequest, app: AppHandle) -> Result<LiveOutputReport, String> {
    Ok(live_output_status(&app, &req.ip).await)
}

#[tauri::command]
pub fn light_delay(req: StripRequest, light_delays: State<'_, LightDelays>) -> u16 {
    light_delays.get(&req.ip).as_millis() as u16
}

/// Takes effect at once. `save` also keeps it for the next start.
#[tauri::command]
pub fn set_light_delay(req: LightDelayRequest, save: bool, app: AppHandle) -> Result<(), String> {
    let milliseconds = req.milliseconds.min(MAXIMUM_LIGHT_DELAY_MILLISECONDS);
    app.state::<LightDelays>().set(&req.ip, milliseconds);
    if save {
        app.state::<StorageState>().0.save_light_delay(&req.ip, milliseconds)?;
    }
    Ok(())
}
