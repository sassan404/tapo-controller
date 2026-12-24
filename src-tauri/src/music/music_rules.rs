use serde::{Deserialize, Deserializer, Serialize};

use super::beat_clock::FlashShape;
use super::color_reaction::ColorReaction;
use super::detect_settings::SoundRange;
use super::live_music::MusicSettings;
use super::music_styles::{MusicStyle, TrailSounds, WaveStart, WAVE_FRONT_WIDTH_SEGMENTS};

pub const MAXIMUM_LIGHT_RULES: usize = 8;
/// The distinct palette colors a rule can choose from.
pub const MAXIMUM_RULE_COLORS: usize = 8;
const LOWEST_SPEED: u8 = 10;
const HIGHEST_SPEED: u8 = 45;
const LOWEST_TAIL: u8 = 6;
const HIGHEST_TAIL: u8 = 20;
const LOWEST_COUNT: u8 = 1;
const HIGHEST_COUNT: u8 = 6;
const HIGHEST_SIZE: u8 = 15;
const LOWEST_GROW_SECONDS: f32 = 1.0;
const HIGHEST_GROW_SECONDS: f32 = 8.0;
/// Where a held note is looked for if the rule has no range, which fits voices.
const VOICE_RANGE: SoundRange = SoundRange { lowest: 300, highest: 3000 };
const LOWEST_FADE_MILLISECONDS: u16 = 100;
const HIGHEST_FADE_MILLISECONDS: u16 = 2000;

fn default_whole_area() -> RuleArea {
    RuleArea { from_percent: 0.0, to_percent: 100.0, mirrored: false }
}

fn default_enabled() -> bool { true }
fn default_brightness() -> f32 { 1.0 }
fn default_every_beats() -> u8 { 1 }
fn default_speed() -> u8 { 25 }
fn default_tail() -> u8 { 12 }
fn default_count() -> u8 { 4 }
fn default_fade_milliseconds() -> u16 { 300 }
fn default_bands() -> u8 { 3 }
fn default_amount() -> f32 { 0.7 }
fn default_darkest() -> f32 { 0.1 }
fn default_size() -> u8 { 1 }
fn default_grow_seconds() -> f32 { 3.0 }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleSound {
    Beat,
    BassHit,
    MiddleHit,
    HighHit,
    Kick,
    Snare,
    HiHat,
    BarStart,
    Drop,
    Volume,
    Bass,
    Middle,
    High,
    Tone,
    Note,
    Drums,
    Melody,
    BuildUp,
    QuietBreak,
    BassNote,
    Chord,
    /// A hit in, or the level of, the range that the user picked.
    OwnHit,
    OwnRange,
    LoudJump,
    Energy,
    Left,
    Right,
    Bands,
    /// A note that goes on, such as a long sung one. It grows while the note is held.
    HeldNote,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleEffect {
    Flash,
    Ripple,
    ColorWave,
    Sparkle,
    NextColor,
    Fill,
    Glow,
    Trail,
    Drift,
    FollowColor,
    Spectrum,
    /// Soft spots that wander, grow with the sound and mix where they meet.
    Patches,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleColor {
    Own,
    SetColor(usize),
    White,
    NoteLight,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct RuleArea {
    #[serde(default)]
    pub from_percent: f32,
    #[serde(default = "default_to_percent")]
    pub to_percent: f32,
    #[serde(default)]
    pub mirrored: bool,
}

fn default_to_percent() -> f32 { 100.0 }

impl Default for RuleArea {
    fn default() -> Self {
        default_whole_area()
    }
}

impl RuleArea {
    pub fn corrected(self) -> Self {
        let finite = |value: f32, fallback: f32| if value.is_finite() { value.clamp(0.0, 100.0) } else { fallback };
        let from_percent = finite(self.from_percent, 0.0);
        let to_percent = finite(self.to_percent, 100.0);
        if from_percent > to_percent {
            Self { from_percent: to_percent, to_percent: from_percent, mirrored: self.mirrored }
        } else {
            Self { from_percent, to_percent, mirrored: self.mirrored }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct LightRule {
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default = "default_sound", deserialize_with = "deserialize_rule_sound")]
    pub sound: RuleSound,
    #[serde(default = "default_effect", deserialize_with = "deserialize_rule_effect")]
    pub effect: RuleEffect,
    #[serde(default, deserialize_with = "deserialize_rule_area")]
    pub area: RuleArea,
    #[serde(default = "default_color", deserialize_with = "deserialize_rule_color")]
    pub color: RuleColor,
    #[serde(default = "default_brightness")]
    pub brightness: f32,
    #[serde(default = "default_every_beats")]
    pub every_beats: u8,
    #[serde(default, deserialize_with = "super::music_styles::deserialize_wave_start")]
    pub start: WaveStart,
    #[serde(default = "default_speed")]
    pub speed: u8,
    #[serde(default = "default_tail")]
    pub tail: u8,
    #[serde(default = "default_count")]
    pub count: u8,
    #[serde(default = "default_fade_milliseconds")]
    pub fade_milliseconds: u16,
    #[serde(default = "default_bands")]
    pub bands: u8,
    #[serde(default = "default_amount")]
    pub amount: f32,
    /// From 0 sharp to 100 smooth. `None` keeps the older rule timing.
    #[serde(default)]
    pub smoothness: Option<u8>,
    /// An older Pulse shape carried over when switching to rules.
    #[serde(default)]
    pub flash_shape: Option<FlashShape>,
    /// Set when switching from a Pulse without any chosen timing, to keep its own fade.
    #[serde(default)]
    pub automatic_fade: bool,
    /// Makes a loud hit brighter than a soft one, from `darkest` to `brightness`.
    #[serde(default)]
    pub louder_is_brighter: bool,
    #[serde(default = "default_darkest")]
    pub darkest: f32,
    /// The part of the sound for My range, a hit in it or a held note. `None` uses the one in Detect.
    #[serde(default, deserialize_with = "deserialize_sound_range")]
    pub range: Option<SoundRange>,
    /// How long a held note takes to reach full strength.
    #[serde(default = "default_grow_seconds")]
    pub grow_seconds: f32,
    /// How many lights each spot of Sparkle or Patches covers.
    #[serde(default = "default_size")]
    pub size: u8,
}

/// The different ranges of the rules, each in the place where its sound is measured.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RuleRanges {
    pub ranges: [Option<SoundRange>; MAXIMUM_LIGHT_RULES],
    /// The ones in which a held note is looked for.
    pub held: [bool; MAXIMUM_LIGHT_RULES],
}

impl RuleRanges {
    pub fn of(rules: &[LightRule]) -> Self {
        let mut found = Self::default();
        for rule in rules {
            let Some(range) = rule.heard_range() else { continue };
            let place = found.place_of(range).or_else(|| found.ranges.iter().position(Option::is_none));
            if let Some(place) = place {
                found.ranges[place] = Some(range);
                found.held[place] |= rule.sound == RuleSound::HeldNote;
            }
        }
        found
    }

    fn place_of(&self, range: SoundRange) -> Option<usize> {
        self.ranges.iter().position(|known| *known == Some(range))
    }

    /// Where the sound of this rule is measured, if it has a range of its own.
    pub fn place(&self, rule: &LightRule) -> Option<usize> {
        self.place_of(rule.heard_range()?)
    }
}

fn default_sound() -> RuleSound { RuleSound::Beat }
fn default_effect() -> RuleEffect { RuleEffect::Flash }
fn default_color() -> RuleColor { RuleColor::Own }

fn deserialize_rule_sound<'de, D>(deserializer: D) -> Result<RuleSound, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(match serde_json::Value::deserialize(deserializer).ok().as_ref().and_then(|value| value.as_str()) {
        Some("bass_hit") => RuleSound::BassHit,
        Some("middle_hit") => RuleSound::MiddleHit,
        Some("high_hit") => RuleSound::HighHit,
        Some("kick") => RuleSound::Kick,
        Some("snare") => RuleSound::Snare,
        Some("hi_hat") => RuleSound::HiHat,
        Some("bar_start") => RuleSound::BarStart,
        Some("drop") => RuleSound::Drop,
        Some("build_up") => RuleSound::BuildUp,
        Some("quiet_break") => RuleSound::QuietBreak,
        Some("bass_note") => RuleSound::BassNote,
        Some("chord") => RuleSound::Chord,
        Some("own_hit") => RuleSound::OwnHit,
        Some("own_range") => RuleSound::OwnRange,
        Some("loud_jump") => RuleSound::LoudJump,
        Some("energy") => RuleSound::Energy,
        Some("left") => RuleSound::Left,
        Some("right") => RuleSound::Right,
        Some("volume") => RuleSound::Volume,
        Some("bass") => RuleSound::Bass,
        Some("middle") => RuleSound::Middle,
        Some("high") => RuleSound::High,
        Some("tone") => RuleSound::Tone,
        Some("note") => RuleSound::Note,
        Some("drums") => RuleSound::Drums,
        Some("melody") => RuleSound::Melody,
        Some("bands") => RuleSound::Bands,
        Some("held_note") => RuleSound::HeldNote,
        _ => RuleSound::Beat,
    })
}

/// A range that cannot be read counts as none, like every other wrong value of a rule.
fn deserialize_sound_range<'de, D>(deserializer: D) -> Result<Option<SoundRange>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer).unwrap_or(serde_json::Value::Null);
    Ok(serde_json::from_value(value).ok())
}

fn deserialize_rule_effect<'de, D>(deserializer: D) -> Result<RuleEffect, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(match serde_json::Value::deserialize(deserializer).ok().as_ref().and_then(|value| value.as_str()) {
        Some("ripple") => RuleEffect::Ripple,
        Some("color_wave") => RuleEffect::ColorWave,
        Some("sparkle") => RuleEffect::Sparkle,
        Some("next_color") => RuleEffect::NextColor,
        Some("fill") => RuleEffect::Fill,
        Some("glow") => RuleEffect::Glow,
        Some("trail") => RuleEffect::Trail,
        Some("drift") => RuleEffect::Drift,
        Some("follow_color") => RuleEffect::FollowColor,
        Some("spectrum") => RuleEffect::Spectrum,
        Some("patches") => RuleEffect::Patches,
        _ => RuleEffect::Flash,
    })
}

fn deserialize_rule_color<'de, D>(deserializer: D) -> Result<RuleColor, D::Error>
where
    D: Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer).unwrap_or(serde_json::Value::Null);
    Ok(match value {
        serde_json::Value::String(text) if text == "white" => RuleColor::White,
        serde_json::Value::String(text) if text == "own" => RuleColor::Own,
        serde_json::Value::String(text) if text == "note_light" => RuleColor::NoteLight,
        serde_json::Value::Object(fields) => fields.get("set_color")
            .and_then(|index| index.as_f64())
            .filter(|index| index.is_finite())
            .map(|index| RuleColor::SetColor(index.max(0.0) as usize))
            .unwrap_or(RuleColor::Own),
        _ => RuleColor::Own,
    })
}

fn deserialize_rule_area<'de, D>(deserializer: D) -> Result<RuleArea, D::Error>
where
    D: Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer).unwrap_or(serde_json::Value::Null);
    let Some(fields) = value.as_object() else { return Ok(RuleArea::default()) };
    let number = |key: &str, fallback: f32| fields.get(key)
        .and_then(|value| value.as_f64())
        .map(|value| value as f32)
        .unwrap_or(fallback);
    Ok(RuleArea {
        from_percent: number("from_percent", 0.0),
        to_percent: number("to_percent", 100.0),
        mirrored: fields.get("mirrored").and_then(|value| value.as_bool()).unwrap_or(false),
    })
}

impl Default for LightRule {
    fn default() -> Self {
        Self {
            enabled: true,
            sound: RuleSound::Beat,
            effect: RuleEffect::Flash,
            area: RuleArea::default(),
            color: RuleColor::Own,
            brightness: default_brightness(),
            every_beats: default_every_beats(),
            start: WaveStart::Center,
            speed: default_speed(),
            tail: default_tail(),
            count: default_count(),
            fade_milliseconds: default_fade_milliseconds(),
            bands: default_bands(),
            amount: default_amount(),
            smoothness: None,
            flash_shape: None,
            automatic_fade: false,
            louder_is_brighter: false,
            darkest: default_darkest(),
            range: None,
            grow_seconds: default_grow_seconds(),
            size: default_size(),
        }
    }
}

impl LightRule {
    /// The part of the sound that this rule follows, or `None` for all other sounds.
    pub fn heard_range(&self) -> Option<SoundRange> {
        match self.sound {
            RuleSound::OwnRange | RuleSound::OwnHit => self.range,
            RuleSound::HeldNote => Some(self.range.unwrap_or(VOICE_RANGE)),
            _ => None,
        }
    }

    /// How much of its brightness a hit of this strength gets.
    pub fn hit_light(&self, strength: f32) -> f32 {
        if !self.louder_is_brighter || self.brightness <= 0.0 {
            return 1.0;
        }
        let darkest = (self.darkest / self.brightness).clamp(0.0, 1.0);
        darkest + (1.0 - darkest) * strength.clamp(0.0, 1.0)
    }

    /// Flashes the way Pulse does, so that switching to My rules looks the same. Older rules don't.
    pub fn flashes_like_pulse(&self) -> bool {
        self.smoothness.is_some() || self.flash_shape.is_some() || self.automatic_fade
    }

    /// Limits what a file changed by hand or an older interface could have, and never fails.
    pub fn corrected(self) -> Self {
        let finite = |value: f32, fallback: f32| if value.is_finite() { value.clamp(0.0, 1.0) } else { fallback };
        let sound = self.sound;
        let effect = if effect_fits(sound, self.effect) { self.effect } else { first_effect_for(sound) };
        let color = match self.color {
            RuleColor::SetColor(index) => RuleColor::SetColor(index.min(MAXIMUM_RULE_COLORS - 1)),
            other => other,
        };
        Self {
            enabled: self.enabled,
            sound,
            effect,
            area: self.area.corrected(),
            color,
            brightness: finite(self.brightness, default_brightness()),
            every_beats: match self.every_beats {
                1 | 2 | 4 => self.every_beats,
                _ => default_every_beats(),
            },
            start: self.start,
            speed: self.speed.clamp(LOWEST_SPEED, HIGHEST_SPEED),
            tail: self.tail.clamp(LOWEST_TAIL, HIGHEST_TAIL),
            count: self.count.clamp(LOWEST_COUNT, HIGHEST_COUNT),
            fade_milliseconds: self.fade_milliseconds.clamp(LOWEST_FADE_MILLISECONDS, HIGHEST_FADE_MILLISECONDS),
            bands: match self.bands {
                3 | 8 | 16 => self.bands,
                _ => default_bands(),
            },
            amount: finite(self.amount, default_amount()),
            smoothness: self.smoothness.map(|smoothness| smoothness.min(100)),
            flash_shape: self.flash_shape.map(FlashShape::corrected),
            automatic_fade: self.automatic_fade,
            louder_is_brighter: self.louder_is_brighter,
            darkest: finite(self.darkest, default_darkest()),
            range: self.range.map(SoundRange::corrected),
            grow_seconds: if self.grow_seconds.is_finite() {
                self.grow_seconds.clamp(LOWEST_GROW_SECONDS, HIGHEST_GROW_SECONDS)
            } else {
                default_grow_seconds()
            },
            size: self.size.clamp(1, HIGHEST_SIZE),
        }
    }
}

/// The effects that fit each sound, in the order the interface offers them.
pub fn effects_for_sound(sound: RuleSound) -> &'static [RuleEffect] {
    match sound {
        RuleSound::Beat | RuleSound::BassHit | RuleSound::MiddleHit | RuleSound::HighHit
        | RuleSound::Kick | RuleSound::Snare | RuleSound::HiHat | RuleSound::BarStart | RuleSound::Drop
        | RuleSound::OwnHit | RuleSound::LoudJump => {
            &[RuleEffect::Flash, RuleEffect::Ripple, RuleEffect::ColorWave, RuleEffect::Sparkle, RuleEffect::NextColor]
        }
        RuleSound::Volume | RuleSound::Bass | RuleSound::Middle | RuleSound::High | RuleSound::Tone
        | RuleSound::Note | RuleSound::Drums | RuleSound::Melody | RuleSound::BuildUp | RuleSound::QuietBreak
        | RuleSound::OwnRange | RuleSound::Left | RuleSound::Right => {
            &[RuleEffect::Fill, RuleEffect::Glow, RuleEffect::Trail, RuleEffect::Drift, RuleEffect::FollowColor, RuleEffect::Patches]
        }
        RuleSound::BassNote | RuleSound::Chord => {
            &[RuleEffect::FollowColor, RuleEffect::Glow, RuleEffect::Fill, RuleEffect::Trail, RuleEffect::Drift, RuleEffect::Patches]
        }
        RuleSound::Energy => {
            &[RuleEffect::Glow, RuleEffect::FollowColor, RuleEffect::Fill, RuleEffect::Trail, RuleEffect::Drift, RuleEffect::Patches]
        }
        RuleSound::Bands => &[RuleEffect::Spectrum],
        RuleSound::HeldNote => &[RuleEffect::Patches, RuleEffect::Glow, RuleEffect::Fill, RuleEffect::Drift],
    }
}

pub fn effect_fits(sound: RuleSound, effect: RuleEffect) -> bool {
    effects_for_sound(sound).contains(&effect)
}

fn first_effect_for(sound: RuleSound) -> RuleEffect {
    effects_for_sound(sound)[0]
}

/// The rules that play like the chosen style, and why something could not be carried over.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RulesFromStyle {
    pub rules: Vec<LightRule>,
    pub message: Option<String>,
}

/// The rules that play like the chosen style with its color change.
pub fn rules_from_style(settings: &MusicSettings) -> RulesFromStyle {
    let settings = settings.clone().corrected();
    let whole = RuleArea::default();
    let mut rules = Vec::new();
    let mut message = None;
    match settings.style {
        MusicStyle::Pulse => {
            rules.push(LightRule {
                sound: RuleSound::Beat,
                effect: RuleEffect::Flash,
                area: whole,
                every_beats: settings.beats_per_flash,
                smoothness: settings.smoothness,
                flash_shape: settings.flash_shape.filter(|_| settings.smoothness.is_none()),
                automatic_fade: settings.smoothness.is_none() && settings.flash_shape.is_none(),
                ..LightRule::default()
            });
        }
        MusicStyle::Level => {
            rules.push(LightRule {
                sound: RuleSound::Volume,
                effect: RuleEffect::Fill,
                area: whole,
                start: WaveStart::Center,
                ..LightRule::default()
            });
        }
        MusicStyle::Flow => {
            rules.push(LightRule {
                sound: RuleSound::Volume,
                effect: RuleEffect::Drift,
                area: whole,
                ..LightRule::default()
            });
        }
        MusicStyle::Spectrum => {
            rules.push(LightRule {
                sound: RuleSound::Bands,
                effect: RuleEffect::Spectrum,
                area: whole,
                bands: settings.spectrum_bands,
                ..LightRule::default()
            });
        }
        MusicStyle::Wave => {
            let speed = settings.wave_speed.clamp(LOWEST_SPEED, HIGHEST_SPEED);
            let front_milliseconds = ((WAVE_FRONT_WIDTH_SEGMENTS / f32::from(speed)) * 1000.0)
                .round().clamp(f32::from(LOWEST_FADE_MILLISECONDS), f32::from(HIGHEST_FADE_MILLISECONDS)) as u16;
            rules.push(LightRule {
                sound: RuleSound::Beat,
                effect: RuleEffect::ColorWave,
                area: whole,
                every_beats: settings.beats_per_color,
                start: settings.wave_start,
                speed,
                fade_milliseconds: front_milliseconds,
                ..LightRule::default()
            });
        }
        MusicStyle::Ripple => {
            rules.push(LightRule {
                sound: RuleSound::Beat,
                effect: RuleEffect::Ripple,
                area: whole,
                start: settings.wave_start,
                speed: settings.wave_speed,
                tail: settings.ripple_tail,
                ..LightRule::default()
            });
        }
        MusicStyle::Trail => {
            let sound = match settings.trail_sounds {
                TrailSounds::Volume => RuleSound::Volume,
                TrailSounds::Bass => RuleSound::Bass,
                TrailSounds::Middle => RuleSound::Middle,
                TrailSounds::High => RuleSound::High,
            };
            rules.push(LightRule {
                sound,
                effect: RuleEffect::Trail,
                area: whole,
                start: settings.wave_start,
                speed: settings.wave_speed,
                ..LightRule::default()
            });
        }
        MusicStyle::Sparkle => {
            rules.push(LightRule {
                sound: RuleSound::HighHit,
                effect: RuleEffect::Sparkle,
                area: whole,
                count: settings.sparkle_count,
                fade_milliseconds: 400,
                smoothness: settings.smoothness,
                ..LightRule::default()
            });
        }
        MusicStyle::Drums => {
            rules.push(LightRule {
                sound: RuleSound::BassHit,
                effect: RuleEffect::Flash,
                area: RuleArea { from_percent: 33.0, to_percent: 67.0, mirrored: false },
                fade_milliseconds: 200,
                smoothness: settings.smoothness,
                ..LightRule::default()
            });
            rules.push(LightRule {
                sound: RuleSound::MiddleHit,
                effect: RuleEffect::Flash,
                area: RuleArea { from_percent: 16.0, to_percent: 32.0, mirrored: true },
                fade_milliseconds: 200,
                smoothness: settings.smoothness,
                ..LightRule::default()
            });
            rules.push(LightRule {
                sound: RuleSound::HighHit,
                effect: RuleEffect::Flash,
                area: RuleArea { from_percent: 0.0, to_percent: 16.0, mirrored: true },
                fade_milliseconds: 200,
                smoothness: settings.smoothness,
                ..LightRule::default()
            });
        }
    }
    if settings.style != MusicStyle::Wave {
        match settings.color_reaction {
            ColorReaction::NextColorOnBeat => {
                let every_beats = if settings.style == MusicStyle::Pulse {
                    settings.beats_per_color.max(settings.beats_per_flash)
                } else {
                    settings.beats_per_color
                };
                rules.push(LightRule {
                    sound: RuleSound::Beat,
                    effect: RuleEffect::NextColor,
                    area: whole,
                    every_beats,
                    smoothness: settings.smoothness,
                    ..LightRule::default()
                });
            }
            ColorReaction::FollowTone => {
                rules.push(LightRule {
                    sound: RuleSound::Tone,
                    effect: RuleEffect::FollowColor,
                    area: whole,
                    amount: settings.color_amount,
                    ..LightRule::default()
                });
            }
            ColorReaction::FollowLoudness => {
                rules.push(LightRule {
                    sound: RuleSound::Volume,
                    effect: RuleEffect::FollowColor,
                    area: whole,
                    amount: settings.color_amount,
                    ..LightRule::default()
                });
            }
            ColorReaction::NotesFromColors => {
                rules.push(LightRule {
                    sound: RuleSound::Note,
                    effect: RuleEffect::FollowColor,
                    area: whole,
                    amount: settings.color_amount,
                    ..LightRule::default()
                });
            }
            ColorReaction::NotesAsLight => {
                rules.push(LightRule {
                    sound: RuleSound::Note,
                    effect: RuleEffect::Fill,
                    area: whole,
                    color: RuleColor::NoteLight,
                    ..LightRule::default()
                });
            }
            ColorReaction::FollowMood => {
                message = Some("Colors that move with the mood are not carried over to rules".to_string());
            }
            ColorReaction::Off => {}
        }
    }
    RulesFromStyle {
        rules: rules.into_iter().map(LightRule::corrected).collect(),
        message,
    }
}
