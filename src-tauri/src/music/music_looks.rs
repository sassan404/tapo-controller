//! Music looks: a style with its colors and sliders under a name. A look never says what to listen
//! to, so that starting one cannot turn on the microphone by itself.
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;

use super::color_sets::{color_sets, scene_colors, STRIP_COLORS};
use super::live_music::MusicSettings;
use super::music_styles::MusicStyle;
use crate::commands::SceneLibraryState;
use crate::saved_files::{valid_name, write_safely};
use crate::saved_scenes::{SavedScene, SAVED_SCENE_KEY_PREFIX};
use crate::scene_descriptions::{color_names, colors_of};
use crate::segments::SegmentColor;

const FILE_VERSION: u32 = 1;
const LONGEST_NAME: usize = 40;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct SavedMusicLook {
    id: String,
    name: String,
    settings: MusicSettings,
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

/// Names, styles, color sets, sensitivities and strengths.
const BUILT_IN_LOOKS: [(&str, MusicStyle, &str, f32, f32); 6] = [
    ("Disco Beat", MusicStyle::Pulse, "disco", 0.5, 0.7),
    ("Dance Floor", MusicStyle::Pulse, "dancing", 0.6, 1.0),
    ("Rock Concert", MusicStyle::Level, "rock", 0.5, 0.9),
    ("Equalizer", MusicStyle::Spectrum, "electro_dance", 0.6, 0.8),
    ("Smooth Jazz", MusicStyle::Flow, "jazz", 0.6, 0.4),
    ("Slow Song", MusicStyle::Flow, "lyric", 0.6, 0.3),
];

fn built_in_looks() -> Vec<SavedMusicLook> {
    BUILT_IN_LOOKS.iter()
        .map(|&(name, style, colors, sensitivity, strength)| SavedMusicLook {
            id: format!("built_in:{}", name.to_lowercase().replace(' ', "_")),
            name: name.to_string(),
            settings: MusicSettings { style, colors: colors.to_string(), sensitivity, strength },
        })
        .collect()
}

/// The colors that the music would use, which are those of the first set when a scene is gone.
fn shown_colors(key: &str, saved_scenes: &[SavedScene]) -> Vec<SegmentColor> {
    if key == STRIP_COLORS {
        return Vec::new();
    }
    let saved_scene = key.strip_prefix(SAVED_SCENE_KEY_PREFIX)
        .and_then(|id| saved_scenes.iter().find(|scene| scene.id == id));
    if let Some(scene) = saved_scene {
        return colors_of(&scene.settings.main_colors());
    }
    if let Some(colors) = scene_colors(key) {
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
        Ok(file.looks)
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
            let colors = shown_colors(&look.settings.colors, saved_scenes);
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
        let settings = MusicSettings {
            sensitivity: settings.sensitivity.clamp(0.0, 1.0), strength: settings.strength.clamp(0.0, 1.0), ..settings
        };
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
    use crate::saved_scenes::tests::TestFolder;
    use crate::scene_settings::SceneSettings;

    fn settings(colors: &str) -> MusicSettings {
        MusicSettings { style: MusicStyle::Flow, colors: colors.to_string(), sensitivity: 0.35, strength: 2.0 }
    }

    fn library(folder: &TestFolder) -> MusicLookLibrary {
        MusicLookLibrary::new(folder.0.join("music_looks.json"))
    }

    fn names(library: &MusicLookLibrary) -> Vec<String> {
        library.list(&[]).looks.into_iter().filter(|look| !look.is_built_in).map(|look| look.name).collect()
    }

    #[test]
    fn the_built_in_looks_use_color_sets_that_exist_and_every_style() {
        let keys: Vec<String> = color_sets().into_iter().map(|set| set.key).collect();
        let looks = built_in_looks();
        assert!(looks.iter().all(|look| keys.contains(&look.settings.colors)));
        for style in [MusicStyle::Pulse, MusicStyle::Level, MusicStyle::Flow, MusicStyle::Spectrum] {
            assert!(looks.iter().any(|look| look.settings.style == style), "{style:?}");
        }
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
        assert_eq!(shown_colors(&scene.key(), &scenes.list().unwrap()), [SegmentColor::Color { hue: 18, saturation: 100, brightness: 100 }]);
        assert_eq!(shown_colors(&scene.key(), &[]), color_sets().remove(0).colors, "as the music falls back to it");
        assert_eq!(shown_colors("jazz", &[]), color_sets().into_iter().find(|set| set.key == "jazz").unwrap().colors);
        assert_eq!(shown_colors("new_year", &[]), scene_colors("new_year").unwrap());
        assert!(shown_colors(STRIP_COLORS, &[]).is_empty());
        let red = SegmentColor::Color { hue: 0, saturation: 100, brightness: 100 };
        let blue = SegmentColor::Color { hue: 240, saturation: 100, brightness: 100 };
        assert_eq!(color_names(&[red.clone(), red, blue]), ["red", "blue"]);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_kept_and_the_built_in_looks_stay() {
        let folder = TestFolder::new();
        let path = folder.0.join("music_looks.json");
        for content in ["damaged", r#"{"version":99,"looks":[]}"#] {
            fs::write(&path, content).unwrap();
            let looks = library(&folder);
            let list = looks.list(&[]);
            assert!(list.problem.is_some() && list.looks.len() == BUILT_IN_LOOKS.len());
            assert!(looks.save("Evening", settings("jazz")).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), content);
        }
    }
}
