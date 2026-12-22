use std::sync::{Arc, Mutex, Weak};
use serde::Deserialize;
use tauri::{AppHandle, Manager, State};
use tokio::time::Instant;

use super::play_source::{PlayChoices, PlaySettings, PlaySource};
use crate::device::DeviceManager;
use crate::look_history::{read_look_of, LookHistory};
use crate::music::color_sets::{color_state, corrected_custom_colors};
use crate::music::light_touch::{LightNote, LightNotes};
use crate::music::live_output::OutputLabel;
use crate::music::live_session::{start_live_session, stop_live_session};
use crate::music::music_commands::CurrentMusic;
use crate::segments::SegmentColor;

/// The lights that are played, which can be changed while they run.
#[derive(Default)]
pub struct CurrentPlay(Mutex<Option<Playing>>);

struct Playing {
    ip: String,
    choices: Weak<Mutex<PlayChoices>>,
}

impl CurrentPlay {
    fn running(&self) -> Option<(String, Arc<Mutex<PlayChoices>>)> {
        let current = self.0.lock().unwrap();
        let playing = current.as_ref()?;
        Some((playing.ip.clone(), playing.choices.upgrade()?))
    }
}

#[derive(Deserialize)]
pub struct StartPlayRequest {
    ip: String,
    settings: PlaySettings,
}

#[derive(Deserialize)]
pub struct PressLightRequest {
    ip: String,
    /// The key or pad, for the release.
    id: u32,
    color: SegmentColor,
    /// The part of the strip, from 0 to 1.
    from: f32,
    to: f32,
}

#[derive(Deserialize)]
pub struct ReleaseLightRequest {
    ip: String,
    id: u32,
}

impl PressLightRequest {
    fn note(self, pressed_at: Instant) -> Result<LightNote, String> {
        let color = corrected_custom_colors(vec![self.color]).first().map(color_state).ok_or("No color was chosen")?;
        if !(0.0 <= self.from && self.from < self.to && self.to <= 1.0) {
            return Err("That part of the strip does not exist".to_string());
        }
        Ok(LightNote { id: self.id, color, from: self.from, to: self.to, pressed_at, released_at: None, stays: false })
    }
}

/// Starts blinking, blending or holding colors, until it is stopped.
#[tauri::command]
pub async fn start_play(req: StartPlayRequest, app: AppHandle, history: State<'_, LookHistory>) -> Result<(), String> {
    // Only one strip is played at a time, as with music
    let other_ip = app.state::<CurrentPlay>().running().map(|(ip, _)| ip).filter(|ip| *ip != req.ip);
    if let Some(other_ip) = other_ip {
        stop_live_session(&app, &other_ip, "another strip started Play").await;
    }
    let ip = req.ip;
    let before = read_look_of(app.state::<DeviceManager>().inner(), &ip).await;
    let choices = Arc::new(Mutex::new(PlayChoices { settings: req.settings.corrected(), notes: LightNotes::default() }));
    let playing = Playing { ip: ip.clone(), choices: Arc::downgrade(&choices) };
    let source_app = app.clone();
    start_live_session(&app, &ip, OutputLabel::play(), move |started| {
        *source_app.state::<CurrentPlay>().0.lock().unwrap() = Some(playing);
        Ok(PlaySource::new(choices, started.segment_count))
    }, |_| {}).await?;
    if let Some(look) = before {
        history.remember(&ip, look);
    }
    Ok(())
}

/// Not async, so that the many changes of a slider keep their order.
#[tauri::command]
pub fn update_play(settings: PlaySettings, current: State<'_, CurrentPlay>) {
    if let Some((_, choices)) = current.running() {
        choices.lock().unwrap().settings = settings.corrected();
    }
}

/// Plays a color over the music or in Play, until it is released. Not async, so that a release
/// never overtakes its press.
#[tauri::command]
pub fn press_light(req: PressLightRequest, play: State<'_, CurrentPlay>, music: State<'_, CurrentMusic>) -> Result<(), String> {
    let ip = req.ip.clone();
    let mut note = req.note(Instant::now())?;
    if let Some((_, choices)) = play.running().filter(|(playing_ip, _)| *playing_ip == ip) {
        let mut choices = choices.lock().unwrap();
        note.stays = choices.colors_stay() && note.from <= 0.0 && note.to >= 1.0;
        choices.notes.press(note);
        return Ok(());
    }
    if let Some(choices) = music.choices_on(&ip) {
        choices.lock().unwrap().notes.press(note);
        return Ok(());
    }
    Err("Start the lights first.".to_string())
}

#[tauri::command]
pub fn release_light(req: ReleaseLightRequest, play: State<'_, CurrentPlay>, music: State<'_, CurrentMusic>) {
    let now = Instant::now();
    if let Some((_, choices)) = play.running().filter(|(ip, _)| *ip == req.ip) {
        choices.lock().unwrap().notes.release(req.id, now);
    }
    if let Some(choices) = music.choices_on(&req.ip) {
        choices.lock().unwrap().notes.release(req.id, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(from: f32, to: f32) -> PressLightRequest {
        let color = SegmentColor::Color { hue: 900, saturation: 100, brightness: 100 };
        PressLightRequest { ip: "127.0.0.1".to_string(), id: 1, color, from, to }
    }

    #[test]
    fn a_pressed_key_needs_a_part_of_the_strip() {
        assert_eq!(request(0.2, 0.4).note(Instant::now()).unwrap().color, [360, 100, 100, 0]);
        for (from, to) in [(0.4, 0.2), (-0.1, 0.5), (0.5, 1.5), (f32::NAN, 1.0)] {
            assert!(request(from, to).note(Instant::now()).is_err());
        }
    }
}
