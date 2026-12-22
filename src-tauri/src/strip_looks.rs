//! Describes what is on the strip now, whatever it is: a scene, music, a show, a painted design, a
//! color, something from another app, or nothing at all.
use serde::Serialize;

use crate::color_names::segment_color_name;
use crate::evolving_scenes::evolution::EvolutionProgress;
use crate::device::RawSegmentData;
use crate::play::play_source::PlayMode;
use crate::music::frame::{LIVE_DESIGN_ID, LIVE_DESIGN_NAME};
use crate::music::live_activity::LiveActivity;
use crate::music::live_output::OutputLabel;
use crate::music::music_styles::MusicStyle;
use crate::music::sound_input::SoundSource;
use crate::saved_scenes::SavedScene;
use crate::scene_descriptions::{
    colors_of, describe_settings, description_of, motion_wording, speed_wording, SceneDescription, SceneKind, BUILT_IN_MOTION,
};
use crate::scene_designs::{SURPRISE_ID, SURPRISE_NAME};
use crate::scene_settings::SceneSettings;
use crate::scenes::scenes;
use crate::segments::{
    at_full_brightness, build_segment_view, running_lighting_effect, running_motion, running_segment_effect_rule, SegmentColor,
    SegmentView, PAINTED_DESIGN_ID,
};
use tapo::requests::SegmentEffectType;

const STAYS_ON_THE_STRIP: &str = "Stays on the strip, even with the app closed";
const RUNS_ON_THE_STRIP: &str = "Runs on the strip, even with the app closed";
const NEEDS_THE_WINDOW: &str = "Needs the app: stops when you close the window, but not when you minimize it";
const NEEDS_THE_APP: &str = "Needs the app, and goes on with the window closed";
const STARTED_OUTSIDE: &str = "Started outside this app";
/// Starts the id of every effect that this app sends.
const APP_ID_PREFIX: &str = "TapoController_";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StripLook {
    pub name: String,
    pub description: SceneDescription,
    /// What else there is to say now, such as the step of an evolving scene.
    pub detail: Option<String>,
    /// Whether it goes on without the app.
    pub app_need: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConditionKind {
    Off,
    Unreachable,
    LoginRefused,
}

/// Why the strip shows nothing, or why nobody knows what it shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StripCondition {
    pub kind: ConditionKind,
    pub name: &'static str,
    /// Says what the look that is shown dimmed stands for.
    pub explanation: &'static str,
}

/// The answer to what is on the strip now.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NowOnStrip {
    /// `None` when the strip did not answer, or before the first frame of an output.
    pub view: Option<SegmentView>,
    /// While the strip is off, how it looks when it is on. `None` with a running output, whose
    /// status has its look, and when the strip did not answer.
    pub look: Option<StripLook>,
    /// While the strip is off, its colors when it is on.
    pub lit_segments: Option<Vec<SegmentColor>>,
    /// `None` when the strip is on.
    pub condition: Option<StripCondition>,
    /// The hue and saturation that the strip keeps as its own, also while an effect runs.
    pub own_color: Option<(u16, u16)>,
    /// Whether the app draws what the strip shows, so that the strip itself was not asked.
    pub drawn_by_app: bool,
}

/// What the app knows about its own effects, to describe one that the strip reports.
pub struct KnownEffects<'known> {
    pub last_surprise: Option<SceneSettings>,
    pub saved_scenes: Vec<SavedScene>,
    /// Why the last scene of the app stopped, if the user should know.
    pub stop_message: &'known str,
}

impl StripCondition {
    pub fn new(kind: ConditionKind) -> Self {
        let (name, explanation) = match kind {
            ConditionKind::Off => ("Off", "This is what it shows when you turn it on"),
            ConditionKind::Unreachable => ("Unreachable", "The app keeps trying. This is the last known look"),
            ConditionKind::LoginRefused => ("Login refused", "Reconnect, or sign in again. This is the last known look"),
        };
        Self { kind, name, explanation }
    }
}

impl NowOnStrip {
    /// For a strip that answered.
    pub fn from_strip(raw: &RawSegmentData, known: &KnownEffects) -> Self {
        let mut lit = raw.clone();
        lit.device.device_on = true;
        let is_off = !raw.device.device_on;
        Self {
            view: Some(build_segment_view(raw)),
            look: Some(describe_strip(&lit, known)),
            lit_segments: is_off.then(|| build_segment_view(&lit).segments),
            condition: is_off.then(|| StripCondition::new(ConditionKind::Off)),
            own_color: raw.device.hue.zip(raw.device.saturation),
            drawn_by_app: false,
        }
    }

    /// For a strip that the app draws on. Its status has the rest.
    pub fn from_output(view: Option<SegmentView>) -> Self {
        Self { view, look: None, lit_segments: None, condition: None, own_color: None, drawn_by_app: true }
    }

    pub fn without_answer(login_refused: bool) -> Self {
        let kind = if login_refused { ConditionKind::LoginRefused } else { ConditionKind::Unreachable };
        Self { view: None, look: None, lit_segments: None, condition: Some(StripCondition::new(kind)), own_color: None, drawn_by_app: false }
    }
}

fn strip_look(name: String, description: SceneDescription, detail: Option<String>) -> StripLook {
    let app_need = if description.moves { RUNS_ON_THE_STRIP } else { STAYS_ON_THE_STRIP };
    StripLook { name, description, detail, app_need: app_need.to_string() }
}

/// How a scene spreads its colors, and for a surprise how it chose them.
fn design_detail(description: &SceneDescription) -> Option<String> {
    let color_choice = description.color_choice.as_ref().map(|choice| format!("Colors chosen as {}", choice.to_lowercase()));
    let parts: Vec<String> = description.layout.iter().cloned().chain(color_choice).collect();
    (!parts.is_empty()).then(|| parts.join(". "))
}

/// The first color of each name, as a painted gradient has many colors that are called the same.
fn one_per_name(colors: &[SegmentColor]) -> Vec<SegmentColor> {
    let mut names = Vec::new();
    colors.iter()
        .filter(|color| {
            let name = segment_color_name(color);
            let is_new = !names.contains(&name);
            if is_new {
                names.push(name);
            }
            is_new
        })
        .cloned()
        .collect()
}

/// Describes an effect or a color by what the strip reports about it.
fn describe_reported(raw: &RawSegmentData, layout_of_many: Option<&str>) -> SceneDescription {
    let view = build_segment_view(&at_full_brightness(raw));
    let animation = view.animation.as_ref();
    let cycled_colors = animation.map(|animation| animation.carousel_colors.as_slice()).filter(|colors| !colors.is_empty());
    let colors = one_per_name(cycled_colors.unwrap_or(&view.segments));
    let layout = if colors.len() == 1 { Some("One color over the whole strip") } else { layout_of_many };
    let motion = match running_motion(raw) {
        _ if !view.animated => motion_wording(&SegmentEffectType::None).to_string(),
        _ if cycled_colors.is_some() => "Color cycle: the whole strip takes each color in turn".to_string(),
        Some((motion, _)) => motion_wording(&motion).to_string(),
        None => BUILT_IN_MOTION.to_string(),
    };
    let speed = animation.map(|animation| speed_wording(animation.speed));
    SceneDescription { moves: view.animated, ..description_of(&colors, layout.map(str::to_string), motion, speed, None) }
}

/// The last frame of something that the app ran, which the strip keeps.
fn describe_stopped(name: String, raw: &RawSegmentData, known: &KnownEffects) -> StripLook {
    let reason = if known.stop_message.is_empty() { "Stopped." } else { known.stop_message };
    strip_look(name, describe_reported(raw, None), Some(format!("{reason} The strip keeps the last frame")))
}

fn describe_plain_color(raw: &RawSegmentData) -> StripLook {
    let name = if raw.device.color_temp > 0 {
        format!("White, {} K", raw.device.color_temp)
    } else {
        let color = SegmentColor::Color {
            hue: raw.device.hue.unwrap_or(0), saturation: raw.device.saturation.unwrap_or(0), brightness: 100,
        };
        let name = segment_color_name(&color);
        name[..1].to_uppercase() + &name[1..]
    };
    strip_look(name, describe_reported(raw, None), None)
}

/// Describes what a lit strip shows by itself, from the id of the running effect.
pub fn describe_strip(raw: &RawSegmentData, known: &KnownEffects) -> StripLook {
    let running_effect = running_segment_effect_rule(raw).map(|rule| (&rule.id, &rule.name))
        .or_else(|| running_lighting_effect(raw).map(|effect| (&effect.id, &effect.name)));
    let Some((id, reported_name)) = running_effect else {
        return describe_plain_color(raw);
    };

    let of_settings = |name: String, settings: &SceneSettings| {
        let description = describe_settings(settings);
        if description.kind != SceneKind::Strip {
            return describe_stopped(name, raw, known);
        }
        let detail = design_detail(&description);
        strip_look(name, description, detail)
    };
    if id == PAINTED_DESIGN_ID {
        let description = describe_reported(raw, Some("Each segment in its own color"));
        let detail = design_detail(&description);
        return strip_look("Painted design".to_string(), description, detail);
    }
    if id == LIVE_DESIGN_ID {
        return describe_stopped(LIVE_DESIGN_NAME.to_string(), raw, known);
    }
    if id == SURPRISE_ID {
        return match &known.last_surprise {
            Some(settings) => of_settings(SURPRISE_NAME.to_string(), settings),
            None => strip_look(SURPRISE_NAME.to_string(), describe_reported(raw, None), None),
        };
    }
    if let Some(scene) = scenes().into_iter().find(|scene| scene.id == *id) {
        if scene.description.kind != SceneKind::Strip {
            return describe_stopped(scene.name, raw, known);
        }
        let detail = design_detail(&scene.description);
        return strip_look(scene.name, scene.description, detail);
    }
    if let Some(saved) = known.saved_scenes.iter().find(|saved| saved.strip_id() == *id) {
        return of_settings(saved.name.clone(), &saved.settings);
    }
    // A saved scene that has been deleted is still one of this app
    let detail = (!id.starts_with(APP_ID_PREFIX)).then(|| STARTED_OUTSIDE.to_string());
    let name = if reported_name.trim().is_empty() { "Unnamed effect" } else { reported_name };
    strip_look(name.to_string(), describe_reported(raw, None), detail)
}

fn minutes_wording(seconds: f64) -> String {
    match (seconds / 60.0).round() as u32 {
        0 => "less than a minute".to_string(),
        1 => "1 minute".to_string(),
        minutes => format!("{minutes} minutes"),
    }
}

fn progress_wording(progress: &EvolutionProgress) -> String {
    let &EvolutionProgress { step, step_count, seconds_left, repeats, turns_off_at_end } = progress;
    let time = minutes_wording(seconds_left);
    if repeats {
        return format!("Step {step} of {step_count}, the next in {time}");
    }
    let end = if turns_off_at_end { ", then the strip turns off" } else { "" };
    format!("Step {step} of {step_count}, {time} left{end}")
}

/// Such as "3:07".
fn clock(seconds: f64) -> String {
    let whole = seconds.max(0.0) as u64;
    format!("{}:{:02}", whole / 60, whole % 60)
}

fn style_wording(style: MusicStyle, rules: Option<usize>) -> (String, String) {
    if let Some(count) = rules {
        return ("My rules".to_string(), format!("Your own rules ({count})"));
    }
    let (name, motion) = match style {
        MusicStyle::Pulse => ("Pulse", "The colors brighten on the beat and fade until the next"),
        MusicStyle::Level => ("Level", "The strip fills from the middle as the music gets louder"),
        MusicStyle::Flow => ("Flow", "The colors drift, faster with livelier music"),
        MusicStyle::Spectrum => ("Spectrum", "The bass shows at one end and high sounds at the other"),
        MusicStyle::Wave => ("Wave", "A new color travels along the strip on each beat"),
        MusicStyle::Ripple => ("Ripple", "A beat sends a bright ring along the strip"),
        MusicStyle::Trail => ("Trail", "Recent sound travels along the strip"),
        MusicStyle::Sparkle => ("Sparkle", "High hits light random segments"),
        MusicStyle::Drums => ("Drums", "Bass, middle and high hits light separate parts"),
    };
    (name.to_string(), motion.to_string())
}

/// Describes what the app draws, from what it runs and with which settings.
pub fn describe_output(label: &OutputLabel, activity: &LiveActivity) -> StripLook {
    let drawn = |colors: &[SegmentColor], motion: &str| SceneDescription {
        kind: SceneKind::Live,
        moves: true,
        ..description_of(&one_per_name(colors), None, motion.to_string(), None, None)
    };
    let (name, description, detail, app_need) = match activity {
        LiveActivity::Scene { progress } => {
            let description = match &label.settings {
                Some(settings) => describe_settings(settings),
                None => drawn(&[], "The app draws this scene"),
            };
            (label.name.clone(), description, progress.as_ref().map(progress_wording), NEEDS_THE_WINDOW)
        }
        LiveActivity::Music { style, colors, source, rules } => {
            let (style_name, motion) = style_wording(*style, *rules);
            let listens_to = match source {
                SoundSource::ThisComputer => "Listens to this computer",
                SoundSource::Room { .. } => "Listens to the room with the microphone",
            };
            (format!("Music: {style_name}"), drawn(&colors_of(colors), &motion), Some(listens_to.to_string()), NEEDS_THE_APP)
        }
        LiveActivity::Show { title, colors, seconds, length_seconds, paused } => {
            let state = if *paused { "Paused at" } else { "Playing," };
            let position = format!("{state} {} of {}", clock(*seconds), clock(*length_seconds));
            (title.clone(), drawn(&colors_of(colors), "The lights follow the song"), Some(position), NEEDS_THE_APP)
        }
        LiveActivity::Play { mode, colors } => {
            let motion = match mode {
                PlayMode::Hold => "Colors that you play by hand",
                PlayMode::Blink => "The light blinks from color to color",
                PlayMode::Blend => "Each color turns into the next",
            };
            ("Play".to_string(), drawn(&colors_of(colors), motion), None, NEEDS_THE_APP)
        }
        LiveActivity::LightDelayTest => {
            let warm_white = [SegmentColor::Color { hue: 35, saturation: 40, brightness: 100 }];
            let detail = "Move the light delay under Music in the Studio until both come together".to_string();
            ("Light delay test".to_string(), drawn(&warm_white, "A gentle flash with a click every 2 seconds"), Some(detail), NEEDS_THE_APP)
        }
    };
    StripLook { name, description, detail, app_need: app_need.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use tapo::requests::{LightingEffect, LightingEffectPreset, SegmentEffect, SegmentEffectPreset};
    use crate::evolving_scenes::evolution::EvolvingSettings;
    use crate::live_scenes::live_scene_list::LiveScene;
    use crate::music::fake_strip::strip_data;
    use crate::scene_designs::{design_effect, extra_scenes, ColorChoice, Layout, SceneDesign};
    use crate::segments::{build_design, change_motion, Look, SegmentState};

    const RED: SegmentState = [0, 100, 100, 0];
    const BLUE: SegmentState = [240, 100, 100, 0];

    const NOTHING_KNOWN: KnownEffects = KnownEffects { last_surprise: None, saved_scenes: Vec::new(), stop_message: "" };

    fn color_names(look: &StripLook) -> Vec<&str> {
        look.description.colors.iter().map(|color| color.name.as_str()).collect()
    }

    fn with_effect(effect: SegmentEffect) -> RawSegmentData {
        strip_data(true, 0, serde_json::to_value(effect).unwrap(), Value::Null)
    }

    /// A painted design at a low brightness, which must not turn its colors into dark ones.
    fn painted() -> RawSegmentData {
        with_effect(build_design([vec![RED; 20], vec![BLUE; 30]].concat(), 5, SegmentEffectType::None).unwrap())
    }

    fn design(motion: SegmentEffectType, color_choice: Option<ColorChoice>) -> SceneDesign {
        SceneDesign { colors: vec![RED, BLUE], layout: Layout::Blocks, motion, speed: 2, color_choice }
    }

    fn running(design: &SceneDesign, id: &str, name: &str) -> RawSegmentData {
        with_effect(design_effect(&strip_data(true, 0, Value::Null, Value::Null), design, id, name).unwrap())
    }

    #[test]
    fn a_built_in_scene_of_either_kind_has_its_name() {
        let new_year = describe_strip(&with_effect(SegmentEffect::from(SegmentEffectPreset::NewYear)), &NOTHING_KNOWN);
        assert_eq!((new_year.name.as_str(), new_year.detail.as_deref()), ("New Year", None));
        assert!(new_year.description.moves && !new_year.description.colors.is_empty());
        assert_eq!(new_year.app_need, RUNS_ON_THE_STRIP);

        let cyan = describe_strip(&with_effect(SegmentEffect::from(SegmentEffectPreset::Cyan)), &NOTHING_KNOWN);
        assert_eq!((cyan.name.as_str(), cyan.description.moves, cyan.app_need.as_str()), ("Cyan", false, STAYS_ON_THE_STRIP));

        let aurora = serde_json::to_value(LightingEffect::from(LightingEffectPreset::Aurora)).unwrap();
        let aurora = describe_strip(&strip_data(true, 0, Value::Null, aurora), &NOTHING_KNOWN);
        assert_eq!((aurora.name.as_str(), aurora.description.motion.as_str()), ("Aurora", BUILT_IN_MOTION));
    }

    #[test]
    fn an_extra_scene_has_its_colors_motion_speed_and_layout() {
        let lava = extra_scenes().into_iter().find(|scene| scene.name == "Lava").unwrap();
        let look = describe_strip(&running(&lava.design, "TapoController_Lava", "Lava"), &NOTHING_KNOWN);
        assert_eq!(look.name, "Lava");
        assert!(look.description.moves && look.description.motion.starts_with("Breathe: "));
        assert_eq!(look.description.speed.as_deref(), Some("Slow (3)"));
        assert_eq!(look.detail.as_deref(), Some("Smooth gradient from one end to the other"));
    }

    #[test]
    fn a_saved_scene_has_its_newest_name_and_a_deleted_one_the_name_that_the_strip_keeps() {
        let look = Look { colors: vec![RED; 50], motion: SegmentEffectType::None, speed: 0 };
        let saved = SavedScene { id: "abc".to_string(), name: "Evening".to_string(), saved_at: String::new(), settings: SceneSettings::Look(look) };
        let raw = running(&design(SegmentEffectType::None, None), "TapoController_abc", "Old name");
        let known = KnownEffects { saved_scenes: vec![saved], ..NOTHING_KNOWN };
        let found = describe_strip(&raw, &known);
        assert_eq!((found.name.as_str(), found.description.moves), ("Evening", false));
        assert_eq!(found.app_need, STAYS_ON_THE_STRIP);

        let deleted = describe_strip(&raw, &NOTHING_KNOWN);
        assert_eq!((deleted.name.as_str(), deleted.detail), ("Old name", None));
        assert_eq!(deleted.description.colors.len(), 2);
    }

    #[test]
    fn a_surprise_says_how_it_was_made_while_the_app_remembers() {
        let settings = design(SegmentEffectType::Breathe, Some(ColorChoice::OppositeHues));
        let raw = running(&settings, SURPRISE_ID, SURPRISE_NAME);
        let known = KnownEffects { last_surprise: Some(SceneSettings::Design(settings)), ..NOTHING_KNOWN };
        let remembered = describe_strip(&raw, &known);
        assert_eq!(remembered.name, "Surprise");
        assert_eq!(remembered.detail.as_deref(), Some("Equal blocks. Colors chosen as opposite hues"));

        let forgotten = describe_strip(&raw, &NOTHING_KNOWN);
        assert_eq!((forgotten.name.as_str(), forgotten.detail.as_deref()), ("Surprise", None));
        assert_eq!(color_names(&forgotten), ["red", "blue"]);
        assert!(forgotten.description.moves);
    }

    #[test]
    fn a_painted_design_is_described_with_and_without_a_motion() {
        let still = describe_strip(&painted(), &NOTHING_KNOWN);
        assert_eq!(still.name, "Painted design");
        assert_eq!(color_names(&still), ["red", "blue"], "not dark, although the strip is dim");
        assert_eq!((still.description.moves, still.app_need.as_str()), (false, STAYS_ON_THE_STRIP));
        assert_eq!(still.detail.as_deref(), Some("Each segment in its own color"));

        let moving = with_effect(change_motion(&painted(), SegmentEffectType::Chasing, 8).unwrap());
        let moving = describe_strip(&moving, &NOTHING_KNOWN);
        assert_eq!(moving.name, "Painted design");
        assert!(moving.description.moves && moving.description.motion.starts_with("Chasing: "));
        assert_eq!((moving.description.speed.as_deref(), moving.app_need.as_str()), (Some("Fast (8)"), RUNS_ON_THE_STRIP));
    }

    #[test]
    fn a_painted_gradient_names_each_color_once() {
        let gradient: Vec<SegmentState> = (0..50).map(|position| [position, 100, 100, 0]).collect();
        let look = describe_strip(&with_effect(build_design(gradient, 60, SegmentEffectType::None).unwrap()), &NOTHING_KNOWN);
        assert_eq!(color_names(&look), ["red", "orange", "amber"]);
        assert_eq!(look.description.more_color_count, 0);
    }

    #[test]
    fn a_plain_color_has_its_name_and_a_white_its_temperature() {
        let peach = describe_strip(&strip_data(true, 0, Value::Null, Value::Null), &NOTHING_KNOWN);
        assert_eq!((peach.name.as_str(), color_names(&peach)), ("Orange", vec!["orange"]));
        assert_eq!((peach.description.moves, peach.app_need.as_str()), (false, STAYS_ON_THE_STRIP));

        let white = describe_strip(&strip_data(true, 2700, Value::Null, Value::Null), &NOTHING_KNOWN);
        assert_eq!((white.name.as_str(), color_names(&white)), ("White, 2700 K", vec!["warm white"]));
        assert_eq!(white.description.motion, "Still: the colors stay where they are");
    }

    #[test]
    fn an_unknown_effect_has_the_strips_name_for_it_and_was_started_outside() {
        let from_the_phone = |effect_type: &str, carousel: u8| strip_data(true, 0, json!({
            "id": "TapoStrip_6YfOyx13ew8pUwo4QoWBOY", "name": "Effect 454", "enable": 1, "custom": 1, "brightness": 20,
            "display_colors": [[0, 100, 100, 0]], "type": effect_type, "speed": 6, "carousel": carousel,
            "segments": [24, 49], "states": [[0, 100, 100, 0], [240, 100, 100, 0]]
        }), Value::Null);
        let circulating = describe_strip(&from_the_phone("circulating", 0), &NOTHING_KNOWN);
        assert_eq!((circulating.name.as_str(), circulating.detail.as_deref()), ("Effect 454", Some(STARTED_OUTSIDE)));
        assert_eq!((color_names(&circulating), circulating.app_need.as_str()), (vec!["red", "blue"], RUNS_ON_THE_STRIP));
        assert!(circulating.description.motion.starts_with("Circulating: "));

        let unknown_motion = describe_strip(&from_the_phone("random", 0), &NOTHING_KNOWN);
        assert_eq!((unknown_motion.description.motion.as_str(), unknown_motion.description.moves), (BUILT_IN_MOTION, true));
        let cycle = describe_strip(&from_the_phone("breathe", 1), &NOTHING_KNOWN);
        assert!(cycle.description.motion.starts_with("Color cycle: "));

        let mut older = serde_json::to_value(LightingEffect::from(LightingEffectPreset::Aurora)).unwrap();
        older["id"] = json!("custom_effect");
        older["name"] = json!("Mine");
        let older = describe_strip(&strip_data(true, 0, Value::Null, older), &NOTHING_KNOWN);
        assert_eq!((older.name.as_str(), older.detail.as_deref()), ("Mine", Some(STARTED_OUTSIDE)));
    }

    #[test]
    fn a_strip_that_is_off_says_so_and_keeps_its_look() {
        let mut raw = painted();
        raw.device.device_on = false;
        let now = NowOnStrip::from_strip(&raw, &NOTHING_KNOWN);
        let condition = now.condition.unwrap();
        assert_eq!((condition.kind, condition.name), (ConditionKind::Off, "Off"));
        assert_eq!(now.look.unwrap().name, "Painted design");
        assert!(now.view.unwrap().segments.iter().all(|color| matches!(color, SegmentColor::Color { brightness: 0, .. })));
        assert_eq!(now.lit_segments.unwrap()[0], SegmentColor::Color { hue: 0, saturation: 100, brightness: 5 });

        let lit = NowOnStrip::from_strip(&painted(), &NOTHING_KNOWN);
        assert_eq!((lit.condition, lit.lit_segments, lit.own_color), (None, None, Some((31, 61))));
    }

    #[test]
    fn a_strip_that_does_not_answer_is_unreachable_or_refused_the_login() {
        for (login_refused, kind, name) in [
            (false, ConditionKind::Unreachable, "Unreachable"), (true, ConditionKind::LoginRefused, "Login refused"),
        ] {
            let now = NowOnStrip::without_answer(login_refused);
            let condition = now.condition.unwrap();
            assert_eq!((condition.kind, condition.name), (kind, name));
            assert!(now.view.is_none() && now.look.is_none(), "the interface keeps the last known look");
        }
    }

    fn scene_label(name: &str, settings: SceneSettings) -> OutputLabel {
        OutputLabel { name: name.to_string(), settings: Some(settings), ..OutputLabel::music() }
    }

    #[test]
    fn a_live_scene_needs_the_window_and_is_still_after_it_stops() {
        let settings = SceneSettings::Live { scene: "live:waves".to_string(), colors: vec![RED, BLUE] };
        let waves = describe_output(&scene_label("Waves", settings), &LiveActivity::Scene { progress: None });
        assert_eq!((waves.name.as_str(), waves.description.kind), ("Waves", SceneKind::Live));
        assert_eq!((waves.app_need.as_str(), waves.detail.as_deref()), (NEEDS_THE_WINDOW, None));
        assert!(waves.description.motion.starts_with("Waves: "));

        let last_frame = running(&design(SegmentEffectType::None, None), &LiveScene::Waves.strip_id(), "Waves");
        let stopped = describe_strip(&last_frame, &NOTHING_KNOWN);
        assert_eq!((stopped.name.as_str(), stopped.description.kind, stopped.description.moves), ("Waves", SceneKind::Strip, false));
        assert_eq!(stopped.detail.as_deref(), Some("Stopped. The strip keeps the last frame"));
        assert_eq!(stopped.app_need, STAYS_ON_THE_STRIP);
        let known = KnownEffects { stop_message: "Finished.", ..NOTHING_KNOWN };
        assert_eq!(describe_strip(&last_frame, &known).detail.as_deref(), Some("Finished. The strip keeps the last frame"));
    }

    #[test]
    fn an_evolving_scene_tells_its_step_and_the_time_left() {
        let at = |settings: &EvolvingSettings, seconds: f64| {
            let progress = settings.evolution().progress_at(seconds);
            describe_output(&scene_label("Scene", SceneSettings::Evolving(settings.clone())), &LiveActivity::Scene { progress })
        };
        let sunrise = EvolvingSettings::Sunrise { minutes: 20 };
        let start = at(&sunrise, 0.0);
        assert_eq!((start.description.kind, start.app_need.as_str()), (SceneKind::Evolving, NEEDS_THE_WINDOW));
        assert_eq!(start.detail.as_deref(), Some("Step 1 of 121, 20 minutes left"));
        assert_eq!(at(&sunrise, 605.0).detail.as_deref(), Some("Step 61 of 121, 10 minutes left"));
        assert_eq!(at(&sunrise, 1205.0).detail.as_deref(), Some("Step 121 of 121, less than a minute left"));
        assert_eq!(at(&sunrise, 9999.0).detail, None, "it has ended");

        let sunset = EvolvingSettings::Sunset { minutes: 10, turn_off_at_end: true };
        assert_eq!(at(&sunset, 545.0).detail.as_deref(), Some("Step 55 of 61, 1 minute left, then the strip turns off"));

        let drift = EvolvingSettings::Drift {
            palettes: vec![vec![RED], vec![BLUE]], layout: Layout::Gradient, motion: SegmentEffectType::Breathe, speed: 1, seconds_per_step: 120,
        };
        assert_eq!(at(&drift, 0.0).detail.as_deref(), Some("Step 1 of 2, the next in 2 minutes"));
        assert_eq!(at(&drift, 239.0).detail.as_deref(), Some("Step 2 of 2, the next in less than a minute"));
        assert_eq!(at(&drift, 250.0).detail.as_deref(), Some("Step 1 of 2, the next in 2 minutes"), "it goes around again");
    }

    #[test]
    fn music_tells_its_style_its_colors_and_what_it_listens_to() {
        let music = |style, source| describe_output(&OutputLabel::music(), &LiveActivity::Music { style, colors: [vec![RED; 25], vec![BLUE; 25]].concat(), source, rules: None });
        let pulse = music(MusicStyle::Pulse, SoundSource::ThisComputer);
        assert_eq!((pulse.name.as_str(), color_names(&pulse)), ("Music: Pulse", vec!["red", "blue"]));
        assert_eq!((pulse.detail.as_deref(), pulse.app_need.as_str()), (Some("Listens to this computer"), NEEDS_THE_APP));
        let flow = music(MusicStyle::Flow, SoundSource::Room { microphone_id: None });
        assert_eq!((flow.name.as_str(), flow.detail.as_deref()), ("Music: Flow", Some("Listens to the room with the microphone")));
        for (style, name, wording) in [
            (MusicStyle::Wave, "Music: Wave", "A new color travels along the strip on each beat"),
            (MusicStyle::Ripple, "Music: Ripple", "A beat sends a bright ring along the strip"),
            (MusicStyle::Trail, "Music: Trail", "Recent sound travels along the strip"),
            (MusicStyle::Sparkle, "Music: Sparkle", "High hits light random segments"),
            (MusicStyle::Drums, "Music: Drums", "Bass, middle and high hits light separate parts"),
        ] {
            let look = music(style, SoundSource::ThisComputer);
            assert_eq!(look.name, name);
            assert_eq!(look.description.motion, wording);
        }
    }

    #[test]
    fn music_rules_show_my_rules_and_their_count() {
        let rules = describe_output(&OutputLabel::music(), &LiveActivity::Music {
            style: MusicStyle::Pulse,
            colors: vec![RED, BLUE],
            source: SoundSource::ThisComputer,
            rules: Some(3),
        });
        assert_eq!(rules.name, "Music: My rules");
        assert_eq!(rules.description.motion, "Your own rules (3)");
    }

    #[test]
    fn a_show_tells_its_song_and_position_playing_or_paused() {
        let show = |paused| describe_output(&OutputLabel::music(), &LiveActivity::Show {
            title: "My Song".to_string(), colors: vec![RED], seconds: 83.9, length_seconds: 225.0, paused,
        });
        assert_eq!((show(false).name.as_str(), show(false).detail.as_deref()), ("My Song", Some("Playing, 1:23 of 3:45")));
        assert_eq!(show(true).detail.as_deref(), Some("Paused at 1:23 of 3:45"));
        assert_eq!(show(true).app_need, NEEDS_THE_APP);
    }

    #[test]
    fn the_light_delay_click_is_a_test() {
        let play = describe_output(&OutputLabel::play(), &LiveActivity::Play { mode: PlayMode::Blink, colors: vec![RED, BLUE] });
        assert_eq!((play.name.as_str(), color_names(&play), play.app_need.as_str()), ("Play", vec!["red", "blue"], NEEDS_THE_APP));

        let click = describe_output(&OutputLabel::music(), &LiveActivity::LightDelayTest);
        assert_eq!((click.name.as_str(), click.app_need.as_str()), ("Light delay test", NEEDS_THE_APP));
        let leftover = running(&design(SegmentEffectType::None, None), LIVE_DESIGN_ID, LIVE_DESIGN_NAME);
        assert_eq!(describe_strip(&leftover, &NOTHING_KNOWN).name, "Music", "what a crash leaves behind");
    }
}
