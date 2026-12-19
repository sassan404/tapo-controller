use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use chrono::Local;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::saved_files::{valid_name, write_safely};
use crate::scene_designs::{Layout, SceneDesign};
use crate::segments::Look;

/// Starts the key of a saved scene, which the interface uses like the key of any other scene.
pub const SAVED_SCENE_KEY_PREFIX: &str = "saved:";
const FILE_VERSION: u32 = 1;
const LONGEST_NAME: usize = 40;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedScene {
    /// Never changes, also not when the scene is renamed.
    pub id: String,
    pub name: String,
    pub saved_at: String,
    #[serde(flatten)]
    pub look: Look,
}

impl SavedScene {
    pub fn key(&self) -> String {
        format!("{SAVED_SCENE_KEY_PREFIX}{}", self.id)
    }

    /// The strip reports this id while the scene runs.
    pub fn strip_id(&self) -> String {
        format!("TapoController_{}", self.id)
    }

    /// Spreads the saved colors over a strip with any number of segments.
    pub fn design(&self) -> SceneDesign {
        SceneDesign {
            // Checked here, as the file could have been changed by hand
            colors: self.look.colors.iter()
                .map(|&[hue, saturation, brightness, _]| [hue.min(360), saturation.min(100), brightness.min(100), 0])
                .collect(),
            layout: Layout::Blocks,
            motion: self.look.motion.clone(),
            speed: self.look.speed,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct SceneFile {
    version: u32,
    scenes: Vec<SavedScene>,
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
        let file: SceneFile = serde_json::from_slice(&content)
            .map_err(|error| format!("The saved scenes cannot be read, so the file is left as it is: {error}"))?;
        if file.version > FILE_VERSION {
            return Err("The saved scenes come from a newer version of the app, so the file is left as it is".to_string());
        }
        Ok(file.scenes)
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

    pub fn save(&self, name: &str, look: Look) -> Result<SavedScene, String> {
        if look.colors.is_empty() {
            return Err("The scene has no colors".to_string());
        }
        self.change(|scenes| {
            let name = unique_name(scenes, name, None)?;
            let id = loop {
                // Short, as the strip keeps it as the id of the running effect
                let id = Uuid::new_v4().simple().to_string()[..16].to_string();
                if scenes.iter().all(|scene| scene.id != id) {
                    break id;
                }
            };
            let saved = SavedScene { id, name, saved_at: Local::now().to_rfc3339(), look };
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

    fn names(library: &SceneLibrary) -> Vec<String> {
        library.list().unwrap().into_iter().map(|scene| scene.name).collect()
    }

    #[test]
    fn scenes_are_saved_loaded_renamed_and_deleted() {
        let folder = TestFolder::new();
        let library = folder.library();
        assert_eq!(library.list().unwrap(), Vec::new());

        let first = library.save("  Evening  ", look(0)).unwrap();
        let second = library.save("Morning", look(120)).unwrap();
        assert_eq!(names(&library), ["Evening", "Morning"]);
        assert_ne!(first.id, second.id);
        assert_eq!(library.load(&first.id).unwrap(), first);
        assert_eq!(first.look, look(0));
        assert_eq!(first.key(), format!("saved:{}", first.id));
        assert!(first.strip_id().starts_with("TapoController_"));

        library.rename(&second.id, "Dawn").unwrap();
        assert_eq!(library.load(&second.id).unwrap().look, look(120));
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
        let evening = library.save("Evening", look(0)).unwrap();
        for invalid in ["", "   ", "Evening", " evening "] {
            assert!(library.save(invalid, look(0)).is_err(), "{invalid:?}");
        }
        // Cut to 40 characters, which would end in a space here
        let long = library.save(&format!("{} end", "a".repeat(39)), look(0)).unwrap();
        assert_eq!(long.name, "a".repeat(39));
        assert!(library.rename(&long.id, "EVENING").is_err());
        assert!(library.rename(&long.id, "  ").is_err());
        // Its own name, in other letters, is fine
        library.rename(&evening.id, "EVENING").unwrap();
        assert_eq!(names(&library), ["EVENING".to_string(), "a".repeat(39)]);
        assert!(library.save("Empty", Look { colors: Vec::new(), ..look(0) }).is_err());
    }

    #[test]
    fn a_file_that_cannot_be_read_is_never_overwritten() {
        let folder = TestFolder::new();
        let library = folder.library();
        for damaged in [&b"{ not json"[..], br#"{ "version": 99, "scenes": [] }"#] {
            fs::write(&library.path, damaged).unwrap();
            assert!(library.list().is_err());
            assert!(library.save("Scene", look(0)).is_err());
            assert!(library.rename("any", "Name").is_err());
            assert!(library.delete("any").is_err());
            assert_eq!(fs::read(&library.path).unwrap(), damaged);
        }
    }

    #[test]
    fn colors_changed_by_hand_are_limited() {
        let scene = SavedScene {
            id: "id".to_string(), name: "Name".to_string(), saved_at: String::new(),
            look: Look { colors: vec![[400, 200, 300, 9]], motion: SegmentEffectType::None, speed: 0 },
        };
        assert_eq!(scene.design().colors, [[360, 100, 100, 0]]);
    }
}
