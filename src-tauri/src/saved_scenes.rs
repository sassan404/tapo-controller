use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use chrono::Local;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::live_scenes::live_scene_list::LiveScene;
use crate::saved_files::{valid_name, write_safely};
use crate::scene_settings::SceneSettings;
use crate::segments::Look;

/// Starts the key of a saved scene, which the interface uses like the key of any other scene.
pub const SAVED_SCENE_KEY_PREFIX: &str = "saved:";
/// Version 1 kept only what the strip showed. Version 2 keeps scenes of every kind.
const FILE_VERSION: u32 = 2;
const LONGEST_NAME: usize = 40;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedScene {
    /// Never changes, also not when the scene is renamed.
    pub id: String,
    pub name: String,
    pub saved_at: String,
    pub settings: SceneSettings,
}

impl SavedScene {
    pub fn key(&self) -> String {
        format!("{SAVED_SCENE_KEY_PREFIX}{}", self.id)
    }

    /// The strip reports this id while the scene runs.
    pub fn strip_id(&self) -> String {
        format!("TapoController_{}", self.id)
    }
}

#[derive(Serialize, Deserialize)]
struct SceneFile {
    version: u32,
    scenes: Vec<SavedScene>,
}

/// How version 1 kept a scene: one color per segment, a motion and a speed.
#[derive(Deserialize)]
struct SavedSceneVersion1 {
    id: String,
    name: String,
    saved_at: String,
    #[serde(flatten)]
    look: Look,
}

#[derive(Deserialize)]
struct SceneFileVersion1 {
    scenes: Vec<SavedSceneVersion1>,
}

#[derive(Deserialize)]
struct FileVersion {
    version: u32,
}

/// Reads either version of the file.
fn read_scene_file(content: &[u8]) -> Result<Vec<SavedScene>, String> {
    let unreadable = |error: serde_json::Error| format!("The saved scenes cannot be read, so the file is left as it is: {error}");
    match serde_json::from_slice::<FileVersion>(content).map_err(unreadable)?.version {
        1 => Ok(serde_json::from_slice::<SceneFileVersion1>(content).map_err(unreadable)?.scenes.into_iter()
            .map(|scene| SavedScene { id: scene.id, name: scene.name, saved_at: scene.saved_at, settings: SceneSettings::Look(scene.look) })
            .collect()),
        FILE_VERSION => Ok(serde_json::from_slice::<SceneFile>(content).map_err(unreadable)?.scenes),
        _ => Err("The saved scenes come from a newer version of the app, so the file is left as it is".to_string()),
    }
}

/// Rejects settings that cannot start.
fn check_settings(settings: &SceneSettings) -> Result<(), String> {
    if let SceneSettings::Live { scene, .. } = settings {
        LiveScene::from_key(scene).ok_or_else(|| format!("Unknown ever-changing scene: {scene}"))?;
    }
    if settings.main_colors().is_empty() {
        return Err("The scene has no colors".to_string());
    }
    Ok(())
}

/// The scenes that the user saved, in one file of the app's own.
pub struct SceneLibrary {
    path: PathBuf,
}

/// Trims the name, and rejects an empty one or one that another saved scene has.
fn unique_name(scenes: &[SavedScene], name: &str, renamed_id: Option<&str>) -> Result<String, String> {
    let name = valid_name(name, LONGEST_NAME, "Give the scene a name")?.trim_end().to_string();
    let is_taken = scenes.iter()
        .any(|scene| Some(scene.id.as_str()) != renamed_id && scene.name.to_lowercase() == name.to_lowercase());
    if is_taken {
        return Err(format!("You already have a scene called \"{name}\""));
    }
    Ok(name)
}

impl SceneLibrary {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// Fails rather than returning nothing for a file that exists but cannot be read, so that it
    /// is never overwritten.
    pub fn list(&self) -> Result<Vec<SavedScene>, String> {
        let content = match fs::read(&self.path) {
            Ok(content) => content,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(format!("The saved scenes cannot be read: {error}")),
        };
        read_scene_file(&content)
    }

    /// Reads, changes and writes the scenes, but only if they could be read.
    fn change<Reply>(&self, change: impl FnOnce(&mut Vec<SavedScene>) -> Result<Reply, String>) -> Result<Reply, String> {
        let mut scenes = self.list()?;
        let reply = change(&mut scenes)?;
        let content = serde_json::to_vec(&SceneFile { version: FILE_VERSION, scenes })
            .map_err(|error| format!("The scenes could not be saved: {error}"))?;
        write_safely(&self.path, &content, "scenes")?;
        Ok(reply)
    }

    pub fn load(&self, id: &str) -> Result<SavedScene, String> {
        self.list()?.into_iter().find(|scene| scene.id == id).ok_or_else(|| "The scene was not found".to_string())
    }

    pub fn save(&self, name: &str, settings: SceneSettings) -> Result<SavedScene, String> {
        check_settings(&settings)?;
        self.change(|scenes| {
            let name = unique_name(scenes, name, None)?;
            let id = loop {
                // Short, as the strip keeps it as the id of the running effect
                let id = Uuid::new_v4().simple().to_string()[..16].to_string();
                if scenes.iter().all(|scene| scene.id != id) {
                    break id;
                }
            };
            let saved = SavedScene { id, name, saved_at: Local::now().to_rfc3339(), settings };
            scenes.push(saved.clone());
            Ok(saved)
        })
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<(), String> {
        self.change(|scenes| {
            let name = unique_name(scenes, name, Some(id))?;
            scenes.iter_mut().find(|scene| scene.id == id).ok_or("The scene was not found")?.name = name;
            Ok(())
        })
    }

    pub fn delete(&self, id: &str) -> Result<(), String> {
        self.change(|scenes| {
            let count = scenes.len();
            scenes.retain(|scene| scene.id != id);
            if scenes.len() == count { Err("The scene was not found".to_string()) } else { Ok(()) }
        })
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::path::Path;
    use tapo::requests::SegmentEffectType;

    /// A folder of its own for each test, inside the build folder, so that no real scenes are touched.
    pub struct TestFolder(pub PathBuf);

    impl TestFolder {
        pub fn new() -> Self {
            let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/scene-library-tests").join(Uuid::new_v4().to_string());
            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        pub fn library(&self) -> SceneLibrary {
            SceneLibrary::new(self.0.join("scenes.json"))
        }
    }

    impl Drop for TestFolder {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    pub fn look(hue: u16) -> Look {
        Look { colors: vec![[hue, 100, 100, 0]; 50], motion: SegmentEffectType::Breathe, speed: 4 }
    }

    pub fn saved_look(hue: u16) -> SceneSettings {
        SceneSettings::Look(look(hue))
    }

    fn names(library: &SceneLibrary) -> Vec<String> {
        library.list().unwrap().into_iter().map(|scene| scene.name).collect()
    }

    #[test]
    fn scenes_are_saved_loaded_renamed_and_deleted() {
        let folder = TestFolder::new();
        let library = folder.library();
        assert_eq!(library.list().unwrap(), Vec::new());

        let first = library.save("  Evening  ", saved_look(0)).unwrap();
        let second = library.save("Morning", saved_look(120)).unwrap();
        assert_eq!(names(&library), ["Evening", "Morning"]);
        assert_ne!(first.id, second.id);
        assert_eq!(library.load(&first.id).unwrap(), first);
        assert_eq!(first.settings, saved_look(0));
        assert_eq!(first.key(), format!("saved:{}", first.id));
        assert!(first.strip_id().starts_with("TapoController_"));

        library.rename(&second.id, "Dawn").unwrap();
        assert_eq!(library.load(&second.id).unwrap().settings, saved_look(120));
        library.delete(&first.id).unwrap();
        assert_eq!(names(&library), ["Dawn"]);
        assert!(library.delete(&first.id).is_err());
        assert!(library.load(&first.id).is_err());
        assert!(library.rename(&first.id, "Gone").is_err());
        // Read again from the file, as after restarting the app
        assert_eq!(names(&folder.library()), ["Dawn"]);
    }

    #[test]
    fn names_are_checked() {
        let folder = TestFolder::new();
        let library = folder.library();
        let evening = library.save("Evening", saved_look(0)).unwrap();
        for invalid in ["", "   ", "Evening", " evening "] {
            assert!(library.save(invalid, saved_look(0)).is_err(), "{invalid:?}");
        }
        // Cut to 40 characters, which would end in a space here
        let long = library.save(&format!("{} end", "a".repeat(39)), saved_look(0)).unwrap();
        assert_eq!(long.name, "a".repeat(39));
        assert!(library.rename(&long.id, "EVENING").is_err());
        assert!(library.rename(&long.id, "  ").is_err());
        // Its own name, in other letters, is fine
        library.rename(&evening.id, "EVENING").unwrap();
        assert_eq!(names(&library), ["EVENING".to_string(), "a".repeat(39)]);
        assert!(library.save("Empty", SceneSettings::Look(Look { colors: Vec::new(), ..look(0) })).is_err());
    }

    #[test]
    fn a_file_that_cannot_be_read_is_never_overwritten() {
        let folder = TestFolder::new();
        let library = folder.library();
        for damaged in [&b"{ not json"[..], br#"{ "version": 99, "scenes": [] }"#] {
            fs::write(&library.path, damaged).unwrap();
            assert!(library.list().is_err());
            assert!(library.save("Scene", saved_look(0)).is_err());
            assert!(library.rename("any", "Name").is_err());
            assert!(library.delete("any").is_err());
            assert_eq!(fs::read(&library.path).unwrap(), damaged);
        }
    }

    #[test]
    fn colors_changed_by_hand_are_limited() {
        let look = SceneSettings::Look(Look { colors: vec![[400, 200, 300, 9]], motion: SegmentEffectType::None, speed: 0 });
        assert_eq!(look.strip_design().unwrap().colors, [[360, 100, 100, 0]]);
    }

    #[test]
    fn scenes_saved_in_version_1_still_load_and_are_written_as_version_2() {
        let folder = TestFolder::new();
        let library = folder.library();
        let version_1 = br#"{"version":1,"scenes":[{"id":"0123456789abcdef","name":"Evening","saved_at":"2026-12-01T20:00:00+01:00","colors":[[0,100,100,0],[240,100,60,0]],"motion":"chasing","speed":7}]}"#;
        fs::write(&library.path, version_1).unwrap();
        let scenes = library.list().unwrap();
        assert_eq!(scenes, [SavedScene {
            id: "0123456789abcdef".to_string(), name: "Evening".to_string(), saved_at: "2026-12-01T20:00:00+01:00".to_string(),
            settings: SceneSettings::Look(Look { colors: vec![[0, 100, 100, 0], [240, 100, 60, 0]], motion: SegmentEffectType::Chasing, speed: 7 }),
        }]);
        // Renaming writes the file again, as version 2, and keeps the scene
        library.rename("0123456789abcdef", "Night").unwrap();
        let written: serde_json::Value = serde_json::from_slice(&fs::read(&library.path).unwrap()).unwrap();
        assert_eq!(written["version"], 2);
        assert_eq!(written["scenes"][0]["settings"]["kind"], "look");
        assert_eq!(library.load("0123456789abcdef").unwrap().settings, scenes[0].settings);
    }

    #[test]
    fn every_kind_of_scene_is_saved_and_loaded() {
        use crate::evolving_scenes::evolution::EvolvingSettings;
        use crate::scene_designs::{ColorChoice, Layout, SceneDesign};
        let folder = TestFolder::new();
        let library = folder.library();
        let kinds = [
            saved_look(0),
            SceneSettings::Design(SceneDesign {
                colors: vec![[10, 80, 90, 0], [35, 70, 100, 0], [60, 90, 70, 0]], layout: Layout::Gradient,
                motion: SegmentEffectType::Circulating, speed: 3, color_choice: Some(ColorChoice::NeighboringHues),
            }),
            SceneSettings::Live { scene: "live:candle".to_string(), colors: vec![[18, 100, 100, 0], [30, 100, 100, 0]] },
            SceneSettings::Evolving(EvolvingSettings::Sunset { minutes: 30, turn_off_at_end: true }),
            SceneSettings::Evolving(EvolvingSettings::Drift {
                palettes: vec![vec![[0, 100, 100, 0]], vec![[30, 100, 100, 0]]], layout: Layout::Gradient,
                motion: SegmentEffectType::Breathe, speed: 1, seconds_per_step: 120,
            }),
        ];
        let saved: Vec<SavedScene> = kinds.iter().enumerate()
            .map(|(number, settings)| library.save(&format!("Scene {number}"), settings.clone()).unwrap())
            .collect();
        // Read again from the file, as after restarting the app
        assert_eq!(folder.library().list().unwrap(), saved);
        for (scene, settings) in saved.iter().zip(&kinds) {
            assert_eq!(&scene.settings, settings);
        }
        assert!(library.save("Unknown", SceneSettings::Live { scene: "live:unknown".to_string(), colors: vec![[0, 100, 100, 0]] }).is_err());
        assert!(library.save("Colorless", SceneSettings::Live { scene: "live:rain".to_string(), colors: vec![] }).is_err());
    }
}
