use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri::async_runtime::spawn_blocking;
use tokio::time::Instant;

use super::beat_detection::Tempo;
use super::click_player::ClickPlayer;
use super::light_delay::{ClickFlashes, LightDelays, MAXIMUM_LIGHT_DELAY_MILLISECONDS};
use super::live_output::LiveOutputStatus;
use super::live_session::{live_output_status, start_live_session, stop_live_session};
use super::sound_analysis::SoundLevels;
use super::sound_devices::{list_microphones, Microphone};
use super::sound_input::{SoundInput, SoundSource};
use super::speed_test::{SpeedTest, SpeedTestMeasurement, SpeedTestSource};
use crate::commands::StorageState;

const SOUND_EVENT_INTERVAL: Duration = Duration::from_millis(50);

/// The one sound input, while the app listens.
#[derive(Default)]
pub struct Listening(Mutex<Option<Arc<SoundInput>>>);

#[derive(Clone, Serialize)]
struct SoundEvent {
    source: SoundSource,
    levels: SoundLevels,
    silent: bool,
    beat_count: u64,
    tempo: Option<Tempo>,
    problem: String,
}

#[derive(Clone, Serialize)]
struct SpeedTestEvent<'event> {
    ip: &'event str,
    result: super::speed_test::SpeedTestResult,
}

#[derive(Deserialize)]
pub struct StripRequest {
    ip: String,
}

#[derive(Deserialize)]
pub struct SpeedTestRequest {
    ip: String,
    test: SpeedTest,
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
            app.emit("sound-levels", SoundEvent {
                source: input.source.clone(),
                levels: sound.levels,
                silent: sound.silent,
                beat_count: sound.beat_count,
                tempo: sound.tempo,
                problem: sound.problem,
            }).ok();
            drop(input);
            tokio::time::sleep(SOUND_EVENT_INTERVAL).await;
        }
        app.emit("sound-stopped", ()).ok();
    });
}

/// Replaces what the app listens to.
#[tauri::command]
pub fn start_listening(source: SoundSource, app: AppHandle, listening: State<'_, Listening>) {
    let input = Arc::new(SoundInput::start(source));
    report_sound(app, Arc::downgrade(&input));
    *listening.0.lock().unwrap() = Some(input);
}

#[tauri::command]
pub fn stop_listening(listening: State<'_, Listening>) {
    listening.0.lock().unwrap().take();
}

#[tauri::command]
pub async fn microphones() -> Result<Vec<Microphone>, String> {
    spawn_blocking(list_microphones).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn start_speed_test(req: SpeedTestRequest, app: AppHandle) -> Result<(), String> {
    let mut measurement = SpeedTestMeasurement::default();
    let (event_app, ip) = (app.clone(), req.ip.clone());
    start_live_session(&app, &req.ip, |segment_count| SpeedTestSource::new(req.test, segment_count), move |write| {
        event_app.emit("speed-test-result", SpeedTestEvent { ip: &ip, result: measurement.add(write) }).ok();
    }).await
}

/// Plays a click every 2 seconds and flashes the strip with it, until the music is stopped.
#[tauri::command]
pub async fn start_calibration(req: StripRequest, app: AppHandle) -> Result<(), String> {
    let last_click = Arc::new(Mutex::new(None));
    let click_time = last_click.clone();
    let click_player = spawn_blocking(move || ClickPlayer::start(move |heard_at| {
        *click_time.lock().unwrap() = Some(Instant::from_std(heard_at));
    })).await.map_err(|error| error.to_string())??;
    start_live_session(&app, &req.ip, |segment_count| ClickFlashes::new(last_click, Some(click_player), segment_count), |_| {}).await
}

#[tauri::command]
pub async fn stop_music(req: StripRequest, app: AppHandle) -> Result<(), String> {
    stop_live_session(&app, &req.ip).await;
    Ok(())
}

#[tauri::command]
pub async fn music_status(req: StripRequest, app: AppHandle) -> Result<LiveOutputStatus, String> {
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
