use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri::async_runtime::spawn_blocking;
use tokio::time::Instant;

use super::bass_and_chords::Chord;
use super::beat_detection::{GraphStep, Tempo};
use super::click_player::ClickPlayer;
use super::detect_settings::ListenSettings;
use super::color_sets::{all_color_sets, palette_with, ColorSet, RANDOM_COLORS};
use super::light_delay::{ClickFlashes, LightDelays, MAXIMUM_LIGHT_DELAY_MILLISECONDS};
use super::live_music::{MusicChoices, MusicSettings, MusicSource};
use super::music_rules::{rules_from_style as convert_rules_from_style, RulesFromStyle};
use super::note_analysis::DetectedKey;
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

/// The input that is heard while the Music page is open and no music lights play. The interface
/// asks for it, and for a microphone only after the user chose to listen to it.
#[derive(Default)]
pub struct Listening {
    input: Mutex<Option<Arc<SoundInput>>>,
    /// How many inputs report what they hear, as one can end after the next began.
    reporting: AtomicUsize,
}

impl Listening {
    pub fn stop(&self) {
        self.input.lock().unwrap().take();
    }

    /// Gives the input away if it hears this source, and closes it otherwise.
    fn take(&self, source: &SoundSource) -> Option<Arc<SoundInput>> {
        self.input.lock().unwrap().take().filter(|input| input.source == *source)
    }
}

impl CurrentMusic {
    /// The choices of the music that plays on this strip, if any.
    pub fn choices_on(&self, ip: &str) -> Option<Arc<Mutex<MusicChoices>>> {
        self.0.lock().unwrap().as_ref().filter(|playing| playing.ip == ip)?.choices.upgrade()
    }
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
    note: Option<u8>,
    note_clarity: f32,
    chroma: [f32; 12],
    key: Option<DetectedKey>,
    mood: f32,
    drums: f32,
    melody: f32,
    /// Kick, snare and hi-hat.
    drum_hit_counts: [u64; 3],
    drop_count: u64,
    build_up: f32,
    quiet_break: f32,
    bar_count: u64,
    /// From 1 to 4.
    beat_in_bar: Option<u8>,
    bass_note: Option<u8>,
    bass_note_level: f32,
    chord: Option<Chord>,
    chord_level: f32,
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
    app.state::<Listening>().reporting.fetch_add(1, Ordering::SeqCst);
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
                note: sound.note,
                note_clarity: sound.note_clarity,
                chroma: sound.chroma,
                key: sound.key,
                mood: sound.mood,
                drums: sound.drums,
                melody: sound.melody,
                drum_hit_counts: sound.drum_hits.map(|hit| hit.count),
                drop_count: sound.drop.count,
                build_up: sound.build_up,
                quiet_break: sound.quiet_break,
                bar_count: sound.bar_start.count,
                beat_in_bar: sound.beat_in_bar,
                bass_note: sound.bass_note,
                bass_note_level: sound.bass_note_level,
                chord: sound.chord,
                chord_level: sound.chord_level,
                problem: sound.problem,
                steps,
                step_milliseconds,
            }).ok();
            drop(input);
            tokio::time::sleep(SOUND_EVENT_INTERVAL).await;
        }
        if app.state::<Listening>().reporting.fetch_sub(1, Ordering::SeqCst) == 1 {
            app.emit("sound-stopped", ()).ok();
        }
    });
}

fn start_input(app: &AppHandle, source: SoundSource, settings: ListenSettings) -> Arc<SoundInput> {
    let input = Arc::new(SoundInput::start(source, settings));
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
        let palette = palette_with(&settings.colors, &settings.custom_colors, started.segment_count, &started.earlier_lights, &saved_scenes)?;
        let listening = settings.listening();
        // What is heard already keeps its tempo and key
        let input = match source_app.state::<Listening>().take(&req.source) {
            Some(input) => {
                input.change_settings(listening);
                input
            }
            None => start_input(&source_app, req.source, listening),
        };
        let choices = Arc::new(Mutex::new(MusicChoices {
            settings,
            palette,
            input,
            test_light_rule: None,
            notes: Default::default(),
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
    change_playing_music(settings, &current, &library, false)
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
    change_playing_music(settings, &current, &library, true)?;
    if let Some((ip, look)) = before {
        history.remember(&ip, look);
    }
    Ok(())
}

fn change_playing_music(settings: MusicSettings, current: &CurrentMusic, library: &SceneLibraryState, fresh_random: bool) -> Result<(), String> {
    let settings = settings.corrected();
    let Some((choices, earlier_lights, segment_count)) = playing_choices(current) else { return Ok(()) };
    let mut choices = choices.lock().unwrap();
    let colors_changed = settings.colors != choices.settings.colors || settings.custom_colors != choices.settings.custom_colors;
    let new_random = settings.colors == RANDOM_COLORS && (fresh_random || settings.colors != choices.settings.colors);
    if colors_changed || new_random {
        let saved_scenes = library.0.list().unwrap_or_default();
        choices.palette = palette_with(&settings.colors, &settings.custom_colors, segment_count, &earlier_lights, &saved_scenes)?;
    }
    choices.input.change_settings(settings.listening());
    choices.settings = settings;
    Ok(())
}

/// The rules that play like the chosen style with its color change.
#[tauri::command]
pub fn rules_from_style(settings: MusicSettings) -> RulesFromStyle {
    convert_rules_from_style(&settings)
}

fn request_test_light_rule(current: &CurrentMusic, index: usize) -> Result<(), String> {
    let Some((choices, _, _)) = playing_choices(current) else {
        return Err("No music is playing.".to_string());
    };
    let mut choices = choices.lock().unwrap();
    let Some(rules) = choices.settings.rules.as_ref() else {
        return Err("There are no rules to test.".to_string());
    };
    if index >= rules.len() {
        return Err("That rule was not found.".to_string());
    }
    choices.test_light_rule = Some(index);
    Ok(())
}

/// Fires one rule's sound once while the music plays, without changing the sound analysis.
#[tauri::command]
pub fn test_light_rule(index: usize, current: State<'_, CurrentMusic>) -> Result<(), String> {
    request_test_light_rule(&current, index)
}

/// Listens to something else while the music plays.
#[tauri::command]
pub fn change_music_source(source: SoundSource, app: AppHandle, current: State<'_, CurrentMusic>) {
    if let Some((choices, _, _)) = playing_choices(&current) {
        let settings = choices.lock().unwrap().settings.listening();
        let input = start_input(&app, source, settings);
        choices.lock().unwrap().input = input;
    }
}

/// Shows what can be heard without lighting the strip, until music lights start or the interface
/// stops it. Not async, so that starting and stopping keep their order.
#[tauri::command]
pub fn start_listening(source: SoundSource, settings: MusicSettings, app: AppHandle, listening: State<'_, Listening>, current: State<'_, CurrentMusic>) {
    // The music reports what it hears itself, and a hidden window shows nothing
    let is_hidden = app.get_webview_window("main").is_some_and(|window| !window.is_visible().unwrap_or(true));
    if is_hidden || playing_choices(&current).is_some() {
        return;
    }
    let settings = settings.corrected().listening();
    let mut input = listening.input.lock().unwrap();
    match input.as_ref().filter(|input| input.source == source) {
        Some(input) => input.change_settings(settings),
        None => {
            // Closes the last one first
            *input = None;
            *input = Some(start_input(&app, source, settings));
        }
    }
}

/// Changes how the sound is analyzed while it is only listened to.
#[tauri::command]
pub fn update_listening(settings: MusicSettings, listening: State<'_, Listening>) {
    if let Some(input) = listening.input.lock().unwrap().as_ref() {
        input.change_settings(settings.corrected().listening());
    }
}

#[tauri::command]
pub fn stop_listening(listening: State<'_, Listening>) {
    listening.stop();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::color_reaction::ColorReaction;
    use crate::music::fake_strip::strip_data;
    use crate::music::music_rules::{LightRule, RuleColor, RuleEffect, RuleSound};
    use crate::music::music_styles::MusicStyle;
    use crate::music::sound_input::SoundInput;
    use serde_json::Value;

    fn rule_settings() -> MusicSettings {
        MusicSettings {
            style: MusicStyle::Pulse,
            colors: "disco".to_string(),
            custom_colors: Vec::new(),
            sensitivity: 0.5,
            strength: 0.8,
            color_reaction: ColorReaction::Off,
            beats_per_color: 1,
            color_amount: 0.7,
            beat_line: None,
            flash_shape: None,
            smoothness: None,
            beats_per_flash: 1,
            wave_start: Default::default(),
            wave_speed: 25,
            ripple_tail: 12,
            trail_sounds: Default::default(),
            sparkle_count: 4,
            hit_threshold: 3.0,
            spectrum_bands: 3,
            detect: Default::default(),
            drum_beats: false,
            white_flash: false,
            note_tint: false,
            strict_colors: false,
            touch: Default::default(),
            rules: Some(vec![LightRule::default()]),
        }
    }

    #[test]
    fn test_light_rule_needs_music_and_a_rule_and_passes_the_request_through_choices() {
        let empty = CurrentMusic::default();
        assert!(request_test_light_rule(&empty, 0).is_err(), "no music is playing");

        let choices = Arc::new(Mutex::new(MusicChoices {
            settings: rule_settings(),
            palette: vec![[0, 100, 100, 0]; 50],
            input: Arc::new(SoundInput::start_for_test()),
            test_light_rule: None,
            notes: Default::default(),
        }));
        let current = CurrentMusic(Mutex::new(Some(PlayingMusic {
            ip: "127.0.0.1".to_string(),
            choices: Arc::downgrade(&choices),
            earlier_lights: strip_data(true, 0, Value::Null, Value::Null),
            segment_count: 50,
        })));
        assert!(request_test_light_rule(&current, 1).is_err(), "an unknown rule must fail");
        request_test_light_rule(&current, 0).unwrap();
        assert_eq!(choices.lock().unwrap().test_light_rule, Some(0));
    }

    #[test]
    fn music_takes_over_what_is_listened_to_only_from_the_same_source() {
        let listening = Listening::default();
        assert!(listening.take(&SoundSource::ThisComputer).is_none());
        let input = Arc::new(SoundInput::start_for_test());
        *listening.input.lock().unwrap() = Some(input.clone());
        assert!(Arc::ptr_eq(&listening.take(&SoundSource::ThisComputer).unwrap(), &input));

        *listening.input.lock().unwrap() = Some(input.clone());
        assert!(listening.take(&SoundSource::Room { microphone_id: None }).is_none());
        assert_eq!(Arc::strong_count(&input), 1, "the other source is no longer heard");
    }

    #[test]
    fn rules_from_style_converts_the_chosen_style() {
        let settings = MusicSettings { rules: None, ..rule_settings() };
        let converted = rules_from_style(settings);
        assert_eq!(converted.rules.len(), 1);
        assert_eq!((converted.rules[0].sound, converted.rules[0].effect), (RuleSound::Beat, RuleEffect::Flash));
        assert_eq!(converted.message, None);
    }

    #[test]
    fn rules_from_style_keeps_note_reactions_and_says_follow_mood_is_not_carried_over() {
        let base = MusicSettings { rules: None, ..rule_settings() };

        let mut notes_from_colors = base.clone();
        notes_from_colors.color_reaction = ColorReaction::NotesFromColors;
        notes_from_colors.color_amount = 0.6;
        let converted = rules_from_style(notes_from_colors);
        assert_eq!(converted.message, None);
        assert_eq!(converted.rules.len(), 2);
        assert_eq!((converted.rules[1].sound, converted.rules[1].effect, converted.rules[1].amount),
            (RuleSound::Note, RuleEffect::FollowColor, 0.6));

        let mut notes_as_light = base.clone();
        notes_as_light.color_reaction = ColorReaction::NotesAsLight;
        let converted = rules_from_style(notes_as_light);
        assert_eq!(converted.message, None);
        assert_eq!(converted.rules.len(), 2);
        assert_eq!((converted.rules[1].sound, converted.rules[1].effect, converted.rules[1].color),
            (RuleSound::Note, RuleEffect::Fill, RuleColor::NoteLight));
        assert_eq!((converted.rules[1].area.from_percent, converted.rules[1].area.to_percent), (0.0, 100.0));

        let mut follow_mood = base;
        follow_mood.color_reaction = ColorReaction::FollowMood;
        let converted = rules_from_style(follow_mood);
        assert_eq!(converted.rules.len(), 1, "only the style rule remains");
        assert_eq!(converted.message.as_deref(), Some("Follow mood is not carried over to rules"));
    }
}
