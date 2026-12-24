//! Music looks: a style with its colors and sliders under a name. A look never says what to listen
//! to, so that starting one cannot turn on the microphone by itself.
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;

use super::color_reaction::ColorReaction;
use super::color_sets::{color_set_colors, color_sets, CUSTOM_COLORS, RANDOM_COLORS, STRIP_COLORS};
use super::live_music::MusicSettings;
use super::loudness_range::LoudnessRange;
use super::music_rules::{LightRule, RuleArea, RuleColor, RuleEffect, RuleSound};
use super::music_styles::MusicStyle;
use crate::commands::SceneLibraryState;
use crate::saved_files::{valid_name, write_safely};
use crate::saved_scenes::{SavedScene, SAVED_SCENE_KEY_PREFIX};
use crate::scene_descriptions::{color_names, colors_of};
use crate::segments::SegmentColor;

const FILE_VERSION: u32 = 1;
const LONGEST_NAME: usize = 40;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct SavedMusicLook {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) settings: MusicSettings,
}

#[derive(Serialize, Deserialize)]
struct MusicLookFile {
    version: u32,
    looks: Vec<SavedMusicLook>,
}

/// A look as the interface shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MusicLook {
    id: String,
    name: String,
    settings: MusicSettings,
    /// Empty for the colors on the strip, which are known only when the music starts.
    colors: Vec<SegmentColor>,
    /// The names of the colors, for the search in the Gallery.
    color_names: Vec<String>,
    is_built_in: bool,
}

#[derive(Debug, Serialize)]
pub struct MusicLookList {
    looks: Vec<MusicLook>,
    /// Why the saved looks are missing, if so.
    problem: Option<String>,
}

/// Names, styles, color sets, sensitivities, strengths and how the colors react.
const BUILT_IN_LOOKS: [(&str, MusicStyle, &str, f32, f32, ColorReaction, u8, f32); 11] = [
    ("Disco Beat", MusicStyle::Pulse, "disco", 0.5, 0.7, ColorReaction::NextColorOnBeat, 1, 0.7),
    ("Dance Floor", MusicStyle::Pulse, "dancing", 0.6, 1.0, ColorReaction::NextColorOnBeat, 1, 0.7),
    ("Rock Concert", MusicStyle::Level, "rock", 0.5, 0.9, ColorReaction::NextColorOnBeat, 2, 0.7),
    ("Equalizer", MusicStyle::Spectrum, "electro_dance", 0.6, 0.8, ColorReaction::NextColorOnBeat, 4, 0.7),
    ("Smooth Jazz", MusicStyle::Flow, "jazz", 0.6, 0.4, ColorReaction::FollowTone, 1, 0.7),
    ("Slow Song", MusicStyle::Flow, "lyric", 0.6, 0.3, ColorReaction::FollowLoudness, 1, 0.7),
    ("Color Wave", MusicStyle::Wave, "vivid", 0.6, 0.6, ColorReaction::Off, 1, 0.7),
    ("Ripples", MusicStyle::Ripple, "neon", 0.6, 0.8, ColorReaction::NextColorOnBeat, 4, 0.7),
    ("Sound Trail", MusicStyle::Trail, "electro_dance", 0.6, 0.8, ColorReaction::Off, 1, 0.7),
    ("Sparkles", MusicStyle::Sparkle, "jazz", 0.6, 0.8, ColorReaction::Off, 1, 0.7),
    ("Drum Kit", MusicStyle::Drums, "vivid", 0.6, 0.9, ColorReaction::Off, 1, 0.7),
];

pub(super) fn built_in_looks() -> Vec<SavedMusicLook> {
    let mut looks: Vec<SavedMusicLook> = BUILT_IN_LOOKS.iter()
        .map(|&(name, style, colors, sensitivity, strength, color_reaction, beats_per_color, color_amount)| SavedMusicLook {
            id: format!("built_in:{}", name.to_lowercase().replace(' ', "_")),
            name: name.to_string(),
            settings: MusicSettings {
                style,
                colors: colors.to_string(),
                custom_colors: Vec::new(),
                sensitivity,
                strength,
                color_reaction,
                beats_per_color,
                color_amount,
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
                spectrum_bands: if style == MusicStyle::Spectrum { 16 } else { 3 },
                detect: Default::default(),
                drum_beats: false,
                white_flash: true,
                note_tint: true,
                strict_colors: false,
                touch: Default::default(),
                loudness: None,
                rules: None,
            },
        })
        .collect();
    looks.extend(built_in_rule_looks());
    looks
}

fn rule_look_settings(rules: Vec<LightRule>) -> MusicSettings {
    MusicSettings {
        style: MusicStyle::Pulse,
        colors: "vivid".to_string(),
        custom_colors: Vec::new(),
        sensitivity: 0.6,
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
        white_flash: true,
        note_tint: true,
        strict_colors: false,
        touch: Default::default(),
        loudness: None,
        rules: Some(rules),
    }
}

fn built_in_rule_looks() -> Vec<SavedMusicLook> {
    let club = vec![
        LightRule {
            sound: RuleSound::BassHit,
            effect: RuleEffect::Flash,
            area: RuleArea { from_percent: 33.0, to_percent: 67.0, mirrored: false },
            ..LightRule::default()
        },
        LightRule {
            sound: RuleSound::HighHit,
            effect: RuleEffect::Sparkle,
            color: RuleColor::White,
            count: 3,
            fade_milliseconds: 400,
            ..LightRule::default()
        },
        LightRule {
            sound: RuleSound::Beat,
            effect: RuleEffect::ColorWave,
            every_beats: 4,
            fade_milliseconds: 960,
            ..LightRule::default()
        },
    ];
    let concert = vec![
        LightRule {
            sound: RuleSound::Volume,
            effect: RuleEffect::Fill,
            ..LightRule::default()
        },
        LightRule {
            sound: RuleSound::Beat,
            effect: RuleEffect::Ripple,
            brightness: 0.8,
            ..LightRule::default()
        },
        LightRule {
            sound: RuleSound::Tone,
            effect: RuleEffect::FollowColor,
            amount: 0.5,
            ..LightRule::default()
        },
    ];
    // The same rules as SONG_RULES in ruleIdeas.ts
    let song = vec![
        LightRule { sound: RuleSound::Bass, effect: RuleEffect::Patches, color: RuleColor::SetColor(0), count: 3, size: 10, smoothness: Some(0), ..LightRule::default() },
        LightRule { sound: RuleSound::HeldNote, effect: RuleEffect::Patches, color: RuleColor::SetColor(1), count: 2, size: 12, smoothness: Some(0), ..LightRule::default() },
        LightRule {
            sound: RuleSound::Beat,
            effect: RuleEffect::Sparkle,
            color: RuleColor::SetColor(2),
            count: 4,
            size: 3,
            smoothness: Some(50),
            louder_is_brighter: true,
            ..LightRule::default()
        },
    ];
    let follow_the_song = MusicSettings {
        colors: CUSTOM_COLORS.to_string(),
        custom_colors: [30, 0, 120].map(|hue| SegmentColor::Color { hue, saturation: 100, brightness: 100 }).to_vec(),
        strength: 1.0,
        white_flash: false,
        note_tint: false,
        loudness: Some(LoudnessRange::default()),
        ..rule_look_settings(song)
    };
    vec![
        SavedMusicLook { id: "built_in:follow_the_song".to_string(), name: "Follow the Song".to_string(), settings: follow_the_song },
        SavedMusicLook { id: "built_in:club".to_string(), name: "Club".to_string(), settings: rule_look_settings(club) },
        SavedMusicLook { id: "built_in:concert".to_string(), name: "Concert".to_string(), settings: rule_look_settings(concert) },
    ]
}

/// The colors that the music would use, which are those of the first set when a scene is gone.
fn shown_colors(key: &str, custom_colors: &[SegmentColor], saved_scenes: &[SavedScene]) -> Vec<SegmentColor> {
    if key == STRIP_COLORS || key == RANDOM_COLORS {
        return Vec::new();
    }
    if key == CUSTOM_COLORS {
        return if custom_colors.is_empty() { color_sets().remove(0).colors } else { custom_colors.to_vec() };
    }
    let saved_scene = key.strip_prefix(SAVED_SCENE_KEY_PREFIX)
        .and_then(|id| saved_scenes.iter().find(|scene| scene.id == id));
    if let Some(scene) = saved_scene {
        return colors_of(&scene.settings.main_colors());
    }
    if let Some(colors) = color_set_colors(key) {
        return colors;
    }
    color_sets().remove(0).colors
}

/// The looks that the user saved, in one file of the app's own.
pub struct MusicLookLibrary {
    path: PathBuf,
}

/// Trims the name, and rejects an empty one or one that another look has.
fn unique_name(looks: &[SavedMusicLook], name: &str, renamed_id: Option<&str>) -> Result<String, String> {
    let name = valid_name(name, LONGEST_NAME, "Give the music look a name")?.trim_end().to_string();
    let is_taken = built_in_looks().iter().chain(looks)
        .any(|look| Some(look.id.as_str()) != renamed_id && look.name.to_lowercase() == name.to_lowercase());
    if is_taken { Err(format!("There is already a music look called \"{name}\"")) } else { Ok(name) }
}

impl MusicLookLibrary {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// Fails rather than returning nothing for a file that exists but cannot be read, so that it
    /// is never overwritten.
    fn read(&self) -> Result<Vec<SavedMusicLook>, String> {
        let content = match fs::read(&self.path) {
            Ok(content) => content,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(format!("The saved music looks cannot be read: {error}")),
        };
        let file: MusicLookFile = serde_json::from_slice(&content)
            .map_err(|error| format!("The saved music looks cannot be read, so the file is left as it is: {error}"))?;
        if file.version > FILE_VERSION {
            return Err("The saved music looks come from a newer version of the app, so the file is left as it is".to_string());
        }
        Ok(file.looks.into_iter()
            .map(|look| SavedMusicLook { settings: look.settings.corrected(), ..look })
            .collect())
    }

    /// Reads, changes and writes the looks, but only if they could be read.
    fn change(&self, change: impl FnOnce(&mut Vec<SavedMusicLook>) -> Result<(), String>) -> Result<(), String> {
        let mut looks = self.read()?;
        change(&mut looks)?;
        let content = serde_json::to_vec(&MusicLookFile { version: FILE_VERSION, looks })
            .map_err(|error| format!("The music looks could not be saved: {error}"))?;
        write_safely(&self.path, &content, "music looks")
    }

    /// The saved looks, then the built-in ones, which are there in any case.
    pub fn list(&self, saved_scenes: &[SavedScene]) -> MusicLookList {
        let (saved, problem) = match self.read() {
            Ok(saved) => (saved, None),
            Err(problem) => (Vec::new(), Some(problem)),
        };
        let shown = |look: SavedMusicLook, is_built_in| {
            let colors = shown_colors(&look.settings.colors, &look.settings.custom_colors, saved_scenes);
            MusicLook {
                color_names: color_names(&colors),
                colors, id: look.id, name: look.name, settings: look.settings, is_built_in,
            }
        };
        let looks = saved.into_iter().map(|look| shown(look, false))
            .chain(built_in_looks().into_iter().map(|look| shown(look, true)))
            .collect();
        MusicLookList { looks, problem }
    }

    pub fn save(&self, name: &str, settings: MusicSettings) -> Result<(), String> {
        let settings = settings.corrected();
        self.change(|looks| {
            let name = unique_name(looks, name, None)?;
            looks.push(SavedMusicLook { id: Uuid::new_v4().to_string(), name, settings });
            Ok(())
        })
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<(), String> {
        self.change(|looks| {
            let name = unique_name(looks, name, Some(id))?;
            looks.iter_mut().find(|look| look.id == id).ok_or("The music look was not found")?.name = name;
            Ok(())
        })
    }

    pub fn delete(&self, id: &str) -> Result<(), String> {
        self.change(|looks| {
            let count = looks.len();
            looks.retain(|look| look.id != id);
            if looks.len() == count { Err("The music look was not found".to_string()) } else { Ok(()) }
        })
    }
}

pub struct MusicLookLibraryState(pub MusicLookLibrary);

#[tauri::command]
pub fn list_music_looks(library: State<'_, MusicLookLibraryState>, scenes: State<'_, SceneLibraryState>) -> MusicLookList {
    let list = library.0.list(&scenes.0.list().unwrap_or_default());
    if let Some(problem) = &list.problem {
        log::warn!("{problem}");
    }
    list
}

#[tauri::command]
pub fn save_music_look(name: String, settings: MusicSettings, library: State<'_, MusicLookLibraryState>) -> Result<(), String> {
    library.0.save(&name, settings)
}

#[tauri::command]
pub fn rename_music_look(id: String, name: String, library: State<'_, MusicLookLibraryState>) -> Result<(), String> {
    library.0.rename(&id, &name)
}

/// Leaves the music playing.
#[tauri::command]
pub fn delete_music_look(id: String, library: State<'_, MusicLookLibraryState>) -> Result<(), String> {
    library.0.delete(&id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::beat_clock::FlashShape;
    use crate::music::beat_detection::{BeatLine, BeatSounds};
    use crate::saved_scenes::tests::TestFolder;
    use crate::scene_settings::SceneSettings;

    fn settings(colors: &str) -> MusicSettings {
        MusicSettings {
            style: MusicStyle::Flow,
            colors: colors.to_string(),
            custom_colors: Vec::new(),
            sensitivity: 0.35,
            strength: 2.0,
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
            loudness: None,
            rules: None,
        }
    }

    fn library(folder: &TestFolder) -> MusicLookLibrary {
        MusicLookLibrary::new(folder.0.join("music_looks.json"))
    }

    fn names(library: &MusicLookLibrary) -> Vec<String> {
        library.list(&[]).looks.into_iter().filter(|look| !look.is_built_in).map(|look| look.name).collect()
    }

    #[test]
    fn the_built_in_looks_use_color_sets_that_exist_and_every_style() {
        let keys: Vec<String> = color_sets().into_iter().map(|set| set.key)
            .chain(["vivid".to_string(), "neon".to_string()])
            .collect();
        let looks = built_in_looks();
        assert!(looks.iter().all(|look| keys.contains(&look.settings.colors) || !look.settings.custom_colors.is_empty()));
        for style in [
            MusicStyle::Pulse, MusicStyle::Level, MusicStyle::Flow, MusicStyle::Spectrum,
            MusicStyle::Wave, MusicStyle::Ripple, MusicStyle::Trail, MusicStyle::Sparkle, MusicStyle::Drums,
        ] {
            assert!(looks.iter().any(|look| look.settings.style == style), "{style:?}");
        }
        assert_eq!(looks.len(), 14);
        let song = &looks.iter().find(|look| look.name == "Follow the Song").unwrap().settings;
        assert_eq!(song.clone().corrected(), *song, "it plays as it is written");
        assert_eq!(song.custom_colors.len(), song.rules.as_ref().unwrap().len(), "one color for each rule");
        assert!(song.loudness.is_some());
        assert_eq!(looks.iter().find(|look| look.name == "Equalizer").unwrap().settings.spectrum_bands, 16);
        for name in ["Club", "Concert"] {
            let look = looks.iter().find(|look| look.name == name).unwrap();
            assert_eq!((look.settings.colors.as_str(), look.settings.sensitivity, look.settings.strength), ("vivid", 0.6, 0.8));
            assert!(look.settings.rules.is_some(), "{name}");
        }
        let club = looks.iter().find(|look| look.name == "Club").unwrap().settings.rules.as_ref().unwrap();
        assert_eq!(club.len(), 3);
        assert_eq!((club[0].sound, club[0].effect, club[0].area.from_percent, club[0].area.to_percent),
            (RuleSound::BassHit, RuleEffect::Flash, 33.0, 67.0));
        assert_eq!((club[1].sound, club[1].effect, club[1].color, club[1].count),
            (RuleSound::HighHit, RuleEffect::Sparkle, RuleColor::White, 3));
        assert_eq!((club[2].sound, club[2].effect, club[2].every_beats, club[2].start),
            (RuleSound::Beat, RuleEffect::ColorWave, 4, Default::default()));
        let concert = looks.iter().find(|look| look.name == "Concert").unwrap().settings.rules.as_ref().unwrap();
        assert_eq!(concert.len(), 3);
        assert_eq!((concert[0].sound, concert[0].effect, concert[0].start), (RuleSound::Volume, RuleEffect::Fill, Default::default()));
        assert_eq!((concert[1].sound, concert[1].effect, concert[1].brightness), (RuleSound::Beat, RuleEffect::Ripple, 0.8));
        assert_eq!((concert[2].sound, concert[2].effect, concert[2].amount), (RuleSound::Tone, RuleEffect::FollowColor, 0.5));
        let ids: std::collections::HashSet<_> = looks.iter().map(|look| &look.id).collect();
        assert_eq!(ids.len(), looks.len());
    }

    #[test]
    fn a_look_is_saved_renamed_and_deleted_without_a_sound_source() {
        let folder = TestFolder::new();
        let looks = library(&folder);
        looks.save("  Evening ", settings("jazz")).unwrap();
        let saved = library(&folder).list(&[]).looks.remove(0);
        assert_eq!((saved.name.as_str(), saved.is_built_in), ("Evening", false));
        assert_eq!(saved.settings, MusicSettings { strength: 1.0, ..settings("jazz") }, "the strength is limited");
        assert!(!fs::read_to_string(folder.0.join("music_looks.json")).unwrap().contains("source"));

        looks.rename(&saved.id, "Night").unwrap();
        looks.rename(&saved.id, "night").unwrap();
        assert_eq!(names(&looks), ["night"]);
        looks.delete(&saved.id).unwrap();
        assert!(names(&looks).is_empty());
        assert!(looks.delete(&saved.id).is_err());
        assert!(looks.delete("built_in:disco_beat").is_err());
    }

    #[test]
    fn a_name_is_used_once_also_next_to_the_built_in_looks() {
        let folder = TestFolder::new();
        let looks = library(&folder);
        looks.save("Evening", settings("jazz")).unwrap();
        for name in ["evening", "Disco beat", "  "] {
            assert!(looks.save(name, settings("jazz")).is_err(), "{name}");
        }
        assert_eq!(names(&looks), ["Evening"]);
    }

    #[test]
    fn colors_come_from_the_set_or_the_saved_scene_until_it_is_deleted() {
        let folder = TestFolder::new();
        let scenes = folder.library();
        let scene = scenes.save("Mine", SceneSettings::Live { scene: "live:candle".to_string(), colors: vec![[18, 100, 100, 0]] }).unwrap();
        assert_eq!(shown_colors(&scene.key(), &[], &scenes.list().unwrap()), [SegmentColor::Color { hue: 18, saturation: 100, brightness: 100 }]);
        assert_eq!(shown_colors(&scene.key(), &[], &[]), color_sets().remove(0).colors, "as the music falls back to it");
        assert_eq!(shown_colors("jazz", &[], &[]), color_sets().into_iter().find(|set| set.key == "jazz").unwrap().colors);
        assert_eq!(shown_colors("new_year", &[], &[]), color_set_colors("new_year").unwrap());
        assert_eq!(shown_colors("vivid", &[], &[]), color_set_colors("vivid").unwrap());
        assert_eq!(shown_colors("neon", &[], &[]), color_set_colors("neon").unwrap());
        assert!(shown_colors(STRIP_COLORS, &[], &[]).is_empty());
        assert!(shown_colors(RANDOM_COLORS, &[], &[]).is_empty());
        let custom = vec![SegmentColor::Color { hue: 12, saturation: 80, brightness: 90 }];
        assert_eq!(shown_colors(CUSTOM_COLORS, &custom, &[]), custom);
        assert_eq!(shown_colors(CUSTOM_COLORS, &[], &[]), color_sets().remove(0).colors, "an empty custom palette falls back");
        let red = SegmentColor::Color { hue: 0, saturation: 100, brightness: 100 };
        let blue = SegmentColor::Color { hue: 240, saturation: 100, brightness: 100 };
        assert_eq!(color_names(&[red.clone(), red, blue]), ["red", "blue"]);
    }

    #[test]
    fn built_in_looks_use_their_color_reactions() {
        let by_name = |name: &str| built_in_looks().into_iter().find(|look| look.name == name).unwrap().settings;
        let next = ColorReaction::NextColorOnBeat;
        assert_eq!((by_name("Disco Beat").color_reaction, by_name("Disco Beat").beats_per_color), (next, 1));
        assert_eq!((by_name("Dance Floor").color_reaction, by_name("Dance Floor").beats_per_color), (next, 1));
        assert_eq!((by_name("Rock Concert").color_reaction, by_name("Rock Concert").beats_per_color), (next, 2));
        assert_eq!((by_name("Equalizer").color_reaction, by_name("Equalizer").beats_per_color), (next, 4));
        let smooth_jazz = by_name("Smooth Jazz");
        assert_eq!((smooth_jazz.color_reaction, smooth_jazz.color_amount), (ColorReaction::FollowTone, 0.7));
        let slow_song = by_name("Slow Song");
        assert_eq!((slow_song.color_reaction, slow_song.color_amount), (ColorReaction::FollowLoudness, 0.7));
        let wave = by_name("Color Wave");
        assert_eq!((wave.style, wave.colors.as_str(), wave.sensitivity, wave.strength, wave.beats_per_color),
            (MusicStyle::Wave, "vivid", 0.6, 0.6, 1));
        let ripple = by_name("Ripples");
        assert_eq!((ripple.style, ripple.colors.as_str(), ripple.strength, ripple.color_reaction, ripple.beats_per_color),
            (MusicStyle::Ripple, "neon", 0.8, next, 4));
        for (name, style, colors, strength) in [
            ("Sound Trail", MusicStyle::Trail, "electro_dance", 0.8),
            ("Sparkles", MusicStyle::Sparkle, "jazz", 0.8),
            ("Drum Kit", MusicStyle::Drums, "vivid", 0.9),
        ] {
            let look = by_name(name);
            assert_eq!((look.style, look.colors.as_str(), look.sensitivity, look.strength, look.color_reaction),
                (style, colors, 0.6, strength, ColorReaction::Off));
        }
        for name in ["Disco Beat", "Dance Floor", "Rock Concert", "Equalizer", "Smooth Jazz", "Slow Song"] {
            let settings = by_name(name);
            assert_eq!((settings.beat_line, settings.flash_shape, settings.beats_per_flash), (None, None, 1), "{name}");
        }
    }

    #[test]
    fn old_looks_load_with_the_reaction_off_and_new_looks_keep_all_fields() {
        let folder = TestFolder::new();
        let path = folder.0.join("music_looks.json");
        let old_look = serde_json::json!({
            "version": 1,
            "looks": [{ "id": "old", "name": "Old", "settings": {
                "style": "pulse", "colors": "disco", "sensitivity": 0.5, "strength": 0.7
            } }]
        });
        fs::write(&path, serde_json::to_vec(&old_look).unwrap()).unwrap();
        let looks = library(&folder);
        let old = looks.list(&[]).looks.into_iter().find(|look| look.id == "old").unwrap();
        assert_eq!(old.settings.color_reaction, ColorReaction::Off);
        assert_eq!((old.settings.beats_per_color, old.settings.color_amount), (1, 0.7));
        assert_eq!((old.settings.beat_line, old.settings.flash_shape, old.settings.beats_per_flash), (None, None, 1));
        assert_eq!((old.settings.wave_start, old.settings.wave_speed, old.settings.ripple_tail,
            old.settings.trail_sounds, old.settings.sparkle_count, old.settings.hit_threshold, old.settings.spectrum_bands),
            (Default::default(), 25, 12, Default::default(), 4, 3.0, 3));
        assert!(!old.settings.drum_beats, "old looks listen for beats in everything");
        assert!(old.settings.white_flash && old.settings.note_tint, "old looks keep their white flashes and note colours");
        assert!(!old.settings.strict_colors, "old looks keep their extra colours");
        assert_eq!(old.settings.smoothness, None, "old looks keep their older flash timing");
        assert_eq!(old.settings.rules, None, "old looks have no rules");

        let beat_line = BeatLine { threshold: 3.2, shortest_gap_milliseconds: 700, sounds: BeatSounds::Middle };
        let flash_shape = FlashShape { rise_milliseconds: 120, hold_milliseconds: 250, fade_milliseconds: 650 };
        let rule = LightRule {
            enabled: false,
            sound: RuleSound::HighHit,
            effect: RuleEffect::Sparkle,
            area: RuleArea { from_percent: 12.5, to_percent: 87.5, mirrored: true },
            color: RuleColor::SetColor(3),
            brightness: 0.45,
            every_beats: 4,
            start: crate::music::music_styles::WaveStart::End,
            speed: 41,
            tail: 17,
            count: 5,
            fade_milliseconds: 750,
            bands: 16,
            amount: 0.35,
            smoothness: Some(35),
            flash_shape: Some(FlashShape { rise_milliseconds: 50, hold_milliseconds: 75, fade_milliseconds: 500 }),
            automatic_fade: true,
            ..LightRule::default()
        };
        let new_settings = MusicSettings {
            color_reaction: ColorReaction::FollowTone,
            beats_per_color: 4,
            color_amount: 0.25,
            beat_line: Some(beat_line),
            flash_shape: Some(flash_shape),
            smoothness: Some(65),
            beats_per_flash: 4,
            wave_start: super::super::music_styles::WaveStart::End,
            wave_speed: 42,
            ripple_tail: 18,
            trail_sounds: super::super::music_styles::TrailSounds::High,
            sparkle_count: 5,
            hit_threshold: 7.3,
            spectrum_bands: 8,
            rules: Some(vec![rule]),
            ..settings("vivid")
        };
        looks.save("New", new_settings.clone()).unwrap();
        let saved = library(&folder).list(&[]).looks.into_iter().find(|look| look.name == "New").unwrap();
        assert_eq!(saved.settings, MusicSettings { strength: 1.0, ..new_settings });
        let content: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let stored = content["looks"].as_array().unwrap().iter().find(|look| look["name"] == "New").unwrap();
        assert_eq!(stored["settings"]["color_reaction"], "follow_tone");
        assert_eq!(stored["settings"]["beats_per_color"], 4);
        assert_eq!(stored["settings"]["color_amount"], 0.25);
        assert_eq!(stored["settings"]["beat_line"]["threshold"], 3.2);
        assert_eq!(stored["settings"]["beat_line"]["shortest_gap_milliseconds"], 700);
        assert_eq!(stored["settings"]["beat_line"]["sounds"], "middle");
        assert_eq!(stored["settings"]["flash_shape"]["rise_milliseconds"], 120);
        assert_eq!(stored["settings"]["flash_shape"]["hold_milliseconds"], 250);
        assert_eq!(stored["settings"]["flash_shape"]["fade_milliseconds"], 650);
        assert_eq!(stored["settings"]["smoothness"], 65);
        assert_eq!(stored["settings"]["beats_per_flash"], 4);
        assert_eq!(stored["settings"]["wave_start"], "end");
        assert_eq!(stored["settings"]["wave_speed"], 42);
        assert_eq!(stored["settings"]["ripple_tail"], 18);
        assert_eq!(stored["settings"]["trail_sounds"], "high");
        assert_eq!(stored["settings"]["sparkle_count"], 5);
        assert_eq!(stored["settings"]["hit_threshold"], 7.3);
        assert_eq!(stored["settings"]["spectrum_bands"], 8);
        let stored_rule = &stored["settings"]["rules"][0];
        assert_eq!(stored_rule["enabled"], false);
        assert_eq!(stored_rule["sound"], "high_hit");
        assert_eq!(stored_rule["effect"], "sparkle");
        assert_eq!(stored_rule["area"]["from_percent"], 12.5);
        assert_eq!(stored_rule["area"]["to_percent"], 87.5);
        assert_eq!(stored_rule["area"]["mirrored"], true);
        assert_eq!(stored_rule["color"], serde_json::json!({ "set_color": 3 }));
        assert_eq!(stored_rule["brightness"], 0.45);
        assert_eq!(stored_rule["every_beats"], 4);
        assert_eq!(stored_rule["start"], "end");
        assert_eq!(stored_rule["speed"], 41);
        assert_eq!(stored_rule["tail"], 17);
        assert_eq!(stored_rule["count"], 5);
        assert_eq!(stored_rule["fade_milliseconds"], 750);
        assert_eq!(stored_rule["bands"], 16);
        assert_eq!(stored_rule["amount"], 0.35);
        assert_eq!(stored_rule["smoothness"], 35);
        assert_eq!(stored_rule["flash_shape"]["rise_milliseconds"], 50);
        assert_eq!(stored_rule["flash_shape"]["hold_milliseconds"], 75);
        assert_eq!(stored_rule["flash_shape"]["fade_milliseconds"], 500);
        assert_eq!(stored_rule["automatic_fade"], true);
        assert_eq!(content["version"], 1);
        assert_eq!((saved.settings.beat_line, saved.settings.flash_shape, saved.settings.beats_per_flash),
            (Some(beat_line), Some(flash_shape), 4));
        assert_eq!((saved.settings.smoothness, saved.settings.rules.as_ref().unwrap()[0].smoothness), (Some(65), Some(35)));
    }

    #[test]
    fn old_rules_without_smoothness_still_load_with_their_fade() {
        let folder = TestFolder::new();
        let path = folder.0.join("music_looks.json");
        let old_look = serde_json::json!({
            "version": 1,
            "looks": [{ "id": "old_rules", "name": "Old rules", "settings": {
                "style": "pulse", "colors": "disco", "sensitivity": 0.5, "strength": 0.7,
                "rules": [{ "sound": "bass_hit", "effect": "flash", "fade_milliseconds": 700 }]
            } }]
        });
        fs::write(&path, serde_json::to_vec(&old_look).unwrap()).unwrap();
        let look = library(&folder).list(&[]).looks.into_iter().find(|look| look.id == "old_rules").unwrap();
        let rules = look.settings.rules.unwrap();
        assert_eq!(rules.len(), 1);
        assert_eq!((rules[0].sound, rules[0].effect, rules[0].fade_milliseconds),
            (RuleSound::BassHit, RuleEffect::Flash, 700));
        assert_eq!((rules[0].smoothness, rules[0].flash_shape), (None, None));
        assert_eq!(look.settings.smoothness, None);
    }

    #[test]
    fn more_than_eight_invalid_rules_are_corrected() {
        let folder = TestFolder::new();
        let looks = library(&folder);
        let invalid = LightRule {
            enabled: true,
            sound: RuleSound::Beat,
            effect: RuleEffect::Fill,
            area: RuleArea { from_percent: 90.0, to_percent: 10.0, mirrored: true },
            color: RuleColor::SetColor(50),
            brightness: 4.0,
            every_beats: 3,
            start: crate::music::music_styles::WaveStart::Start,
            speed: 90,
            tail: 1,
            count: 9,
            fade_milliseconds: 5,
            bands: 12,
            amount: -1.0,
            smoothness: None,
            flash_shape: None,
            automatic_fade: false,
            ..LightRule::default()
        };
        let settings = MusicSettings { rules: Some(vec![invalid; 10]), ..settings("jazz") };
        looks.save("Many", settings).unwrap();
        let saved = library(&folder).list(&[]).looks.into_iter().find(|look| look.name == "Many").unwrap();
        let rules = saved.settings.rules.unwrap();
        assert_eq!(rules.len(), 8);
        assert_eq!(rules[0].effect, RuleEffect::Flash);
        assert_eq!((rules[0].area.from_percent, rules[0].area.to_percent), (10.0, 90.0));
        assert_eq!(rules[0].color, RuleColor::SetColor(7));
        assert_eq!((rules[0].brightness, rules[0].every_beats, rules[0].speed, rules[0].tail), (1.0, 1, 45, 6));
        assert_eq!((rules[0].count, rules[0].fade_milliseconds, rules[0].bands, rules[0].amount), (6, 100, 3, 0.0));
    }

    #[test]
    fn invalid_reaction_values_are_corrected_when_saving_and_reading() {
        let folder = TestFolder::new();
        let looks = library(&folder);
        let invalid = MusicSettings {
            color_reaction: ColorReaction::FollowLoudness,
            beats_per_color: 3,
            color_amount: 7.0,
            beat_line: Some(BeatLine { threshold: 99.0, shortest_gap_milliseconds: 10, sounds: BeatSounds::High }),
            flash_shape: Some(FlashShape { rise_milliseconds: 999, hold_milliseconds: 999, fade_milliseconds: 50 }),
            beats_per_flash: 3,
            wave_start: super::super::music_styles::WaveStart::Start,
            wave_speed: 90,
            ripple_tail: 1,
            trail_sounds: super::super::music_styles::TrailSounds::Bass,
            sparkle_count: 9,
            hit_threshold: 99.0,
            spectrum_bands: 12,
            ..settings("jazz")
        };
        looks.save("Odd", invalid).unwrap();
        let saved = library(&folder).list(&[]).looks.into_iter().find(|look| look.name == "Odd").unwrap();
        assert_eq!((saved.settings.beats_per_color, saved.settings.color_amount), (1, 1.0));
        assert_eq!(saved.settings.beat_line, Some(BeatLine { threshold: 12.0, shortest_gap_milliseconds: 400, sounds: BeatSounds::High }));
        assert_eq!(saved.settings.flash_shape, Some(FlashShape { rise_milliseconds: 500, hold_milliseconds: 500, fade_milliseconds: 100 }));
        assert_eq!(saved.settings.beats_per_flash, 1);
        assert_eq!((saved.settings.wave_start, saved.settings.wave_speed, saved.settings.ripple_tail,
            saved.settings.trail_sounds, saved.settings.sparkle_count, saved.settings.hit_threshold, saved.settings.spectrum_bands),
            (super::super::music_styles::WaveStart::Start, 45, 6, super::super::music_styles::TrailSounds::Bass, 6, 12.0, 3));

        let path = folder.0.join("music_looks.json");
        let mut content: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        content["looks"][0]["settings"]["beats_per_color"] = serde_json::json!(9);
        content["looks"][0]["settings"]["color_amount"] = serde_json::json!(-2.0);
        content["looks"][0]["settings"]["beats_per_flash"] = serde_json::json!(8);
        content["looks"][0]["settings"]["wave_start"] = serde_json::json!("random");
        content["looks"][0]["settings"]["trail_sounds"] = serde_json::json!("noise");
        content["looks"][0]["settings"]["wave_speed"] = serde_json::json!(2);
        content["looks"][0]["settings"]["ripple_tail"] = serde_json::json!(30);
        content["looks"][0]["settings"]["sparkle_count"] = serde_json::json!(0);
        content["looks"][0]["settings"]["hit_threshold"] = serde_json::json!(1.26);
        content["looks"][0]["settings"]["spectrum_bands"] = serde_json::json!(5);
        content["looks"][0]["settings"]["beat_line"]["threshold"] = serde_json::json!(-5.0);
        content["looks"][0]["settings"]["beat_line"]["shortest_gap_milliseconds"] = serde_json::json!(9999);
        content["looks"][0]["settings"]["beat_line"]["sounds"] = serde_json::json!("bass");
        content["looks"][0]["settings"]["flash_shape"]["rise_milliseconds"] = serde_json::json!(9999);
        content["looks"][0]["settings"]["flash_shape"]["hold_milliseconds"] = serde_json::json!(9999);
        content["looks"][0]["settings"]["flash_shape"]["fade_milliseconds"] = serde_json::json!(5);
        fs::write(&path, serde_json::to_vec(&content).unwrap()).unwrap();
        let read = library(&folder).list(&[]).looks.into_iter().find(|look| look.name == "Odd").unwrap();
        assert_eq!((read.settings.beats_per_color, read.settings.color_amount), (1, 0.0));
        assert_eq!(read.settings.beat_line, Some(BeatLine { threshold: 1.5, shortest_gap_milliseconds: 2000, sounds: BeatSounds::Bass }));
        assert_eq!(read.settings.flash_shape, Some(FlashShape { rise_milliseconds: 500, hold_milliseconds: 500, fade_milliseconds: 100 }));
        assert_eq!(read.settings.beats_per_flash, 1);
        assert_eq!((read.settings.wave_start, read.settings.wave_speed, read.settings.ripple_tail,
            read.settings.trail_sounds, read.settings.sparkle_count, read.settings.hit_threshold, read.settings.spectrum_bands),
            (Default::default(), 10, 20, Default::default(), 1, 1.5, 3));
        assert_eq!(BeatLine { threshold: 2.449, shortest_gap_milliseconds: 400, sounds: BeatSounds::All }.corrected().threshold, 2.4);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_kept_and_the_built_in_looks_stay() {
        let folder = TestFolder::new();
        let path = folder.0.join("music_looks.json");
        for content in ["damaged", r#"{"version":99,"looks":[]}"#] {
            fs::write(&path, content).unwrap();
            let looks = library(&folder);
            let list = looks.list(&[]);
            assert!(list.problem.is_some() && list.looks.len() == built_in_looks().len());
            assert!(looks.save("Evening", settings("jazz")).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), content);
        }
    }

    #[test]
    fn a_saved_custom_palette_round_trips_and_old_looks_stay_without_one() {
        let folder = TestFolder::new();
        let looks = library(&folder);
        let custom = vec![
            SegmentColor::Color { hue: 12, saturation: 80, brightness: 65 },
            SegmentColor::Color { hue: 250, saturation: 100, brightness: 100 },
        ];
        looks.save("Mine", MusicSettings {
            colors: CUSTOM_COLORS.to_string(),
            custom_colors: custom.clone(),
            ..settings("jazz")
        }).unwrap();
        let saved = library(&folder).list(&[]).looks.into_iter().find(|look| look.name == "Mine").unwrap();
        assert_eq!(saved.settings.custom_colors, custom);
        assert_eq!((saved.settings.colors.as_str(), saved.colors), (CUSTOM_COLORS, custom.clone()));
        assert_eq!(saved.color_names, ["red", "indigo"]);
        let stored: serde_json::Value = serde_json::from_slice(&fs::read(folder.0.join("music_looks.json")).unwrap()).unwrap();
        assert_eq!(stored["looks"][0]["settings"]["custom_colors"][0]["hue"], 12);
        assert_eq!(stored["looks"][0]["settings"]["custom_colors"][0]["brightness"], 65);

        let path = folder.0.join("music_looks.json");
        let mut content: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        content["looks"][0]["settings"]["colors"] = serde_json::json!("vivid");
        fs::write(&path, serde_json::to_vec(&content).unwrap()).unwrap();
        let old = library(&folder).list(&[]).looks.into_iter().find(|look| look.name == "Mine").unwrap();
        assert!(old.settings.custom_colors.len() == 2, "unused custom colors stay");
    }

    #[test]
    fn new_reactions_sounds_colour_and_drum_beats_round_trip() {
        let folder = TestFolder::new();
        let looks = library(&folder);
        let rules = vec![
            LightRule {
                sound: RuleSound::Note,
                effect: RuleEffect::Fill,
                color: RuleColor::NoteLight,
                ..LightRule::default()
            },
            LightRule { sound: RuleSound::Drums, effect: RuleEffect::Glow, ..LightRule::default() },
            LightRule { sound: RuleSound::Melody, effect: RuleEffect::Trail, ..LightRule::default() },
        ];
        for (name, reaction) in [
            ("Notes as light", ColorReaction::NotesAsLight),
            ("Notes from colours", ColorReaction::NotesFromColors),
            ("Follow mood", ColorReaction::FollowMood),
        ] {
            let settings = MusicSettings {
                color_reaction: reaction,
                drum_beats: true,
                rules: Some(rules.clone()),
                ..settings("vivid")
            }.corrected();
            looks.save(name, settings.clone()).unwrap();
            let saved = library(&folder).list(&[]).looks.into_iter().find(|look| look.name == name).unwrap();
            assert_eq!(saved.settings, settings, "{name}");
            assert_eq!(saved.settings.color_reaction, reaction);
            assert!(saved.settings.drum_beats);
            assert_eq!(saved.settings.rules.as_ref().unwrap(), &rules.clone().into_iter().map(LightRule::corrected).collect::<Vec<_>>());
        }
        let content: serde_json::Value = serde_json::from_slice(&fs::read(folder.0.join("music_looks.json")).unwrap()).unwrap();
        let stored = content["looks"].as_array().unwrap().iter().find(|look| look["name"] == "Notes from colours").unwrap();
        assert_eq!(stored["settings"]["color_reaction"], "notes_from_colors");
        assert_eq!(stored["settings"]["drum_beats"], true);
        assert_eq!(stored["settings"]["rules"][0]["sound"], "note");
        assert_eq!(stored["settings"]["rules"][0]["color"], "note_light");
        assert_eq!(stored["settings"]["rules"][1]["sound"], "drums");
        assert_eq!(stored["settings"]["rules"][2]["sound"], "melody");
        assert_eq!(stored["settings"]["rules"][0]["effect"], "fill");
    }
}
