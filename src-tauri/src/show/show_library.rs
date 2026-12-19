use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use chrono::Local;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::light_show::Show;

const FILE_VERSION: u32 = 1;
const LONGEST_NAME: usize = 100;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedShow {
    pub id: String,
    pub name: String,
    pub saved_at: String,
    pub show: Show,
}

#[derive(Serialize, Deserialize)]
struct ShowFile {
    version: u32,
    shows: Vec<SavedShow>,
}

/// What the list of saved shows tells about each one.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SavedShowSummary {
    pub id: String,
    pub name: String,
    pub saved_at: String,
    pub song_name: String,
    pub length_seconds: f64,
    pub moment_count: usize,
    /// Whether the song is still where it was saved.
    pub song_found: bool,
}

/// The shows that the user saved, in one file of the app's own.
pub struct ShowLibrary {
    path: PathBuf,
}

fn valid_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the show a name".to_string());
    }
    Ok(name.chars().take(LONGEST_NAME).collect())
}

/// Writes next to the file first and then replaces it, so that a crash leaves the old or the new
/// file, but never a damaged one.
fn write_safely(path: &Path, content: &[u8]) -> Result<(), String> {
    let folder = path.parent().ok_or("The shows have no folder")?;
    fs::create_dir_all(folder).map_err(|error| format!("The folder for the shows could not be made: {error}"))?;
    let unfinished = path.with_extension("json.unfinished");
    let write = || -> std::io::Result<()> {
        let mut file = File::create(&unfinished)?;
        file.write_all(content)?;
        file.sync_all()?;
        fs::rename(&unfinished, path)?;
        // So that the new name also survives a crash
        if let Ok(folder) = File::open(folder) {
            folder.sync_all().ok();
        }
        Ok(())
    };
    write().map_err(|error| {
        fs::remove_file(&unfinished).ok();
        format!("The shows could not be saved: {error}")
    })
}

impl ShowLibrary {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// Fails rather than returning nothing for a file that exists but cannot be read, so that it
    /// is never overwritten.
    fn read(&self) -> Result<Vec<SavedShow>, String> {
        let content = match fs::read(&self.path) {
            Ok(content) => content,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(format!("The saved shows cannot be read: {error}")),
        };
        let file: ShowFile = serde_json::from_slice(&content)
            .map_err(|error| format!("The saved shows cannot be read, so the file is left as it is: {error}"))?;
        if file.version > FILE_VERSION {
            return Err("The saved shows come from a newer version of the app, so the file is left as it is".to_string());
        }
        Ok(file.shows)
    }

    fn write(&self, shows: Vec<SavedShow>) -> Result<(), String> {
        let content = serde_json::to_vec(&ShowFile { version: FILE_VERSION, shows })
            .map_err(|error| format!("The shows could not be saved: {error}"))?;
        write_safely(&self.path, &content)
    }

    /// Reads, changes and writes the shows, but only if they could be read.
    fn change<Reply>(&self, change: impl FnOnce(&mut Vec<SavedShow>) -> Result<Reply, String>) -> Result<Reply, String> {
        let mut shows = self.read()?;
        let reply = change(&mut shows)?;
        self.write(shows)?;
        Ok(reply)
    }

    pub fn list(&self) -> Result<Vec<SavedShowSummary>, String> {
        Ok(self.read()?.into_iter()
            .map(|saved| SavedShowSummary {
                song_name: saved.show.song_file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
                song_found: saved.show.song_file.is_file(),
                id: saved.id,
                name: saved.name,
                saved_at: saved.saved_at,
                length_seconds: saved.show.length_seconds,
                moment_count: saved.show.moments.len(),
            })
            .collect())
    }

    /// Saves a new show and returns its id.
    pub fn save(&self, name: &str, show: Show) -> Result<String, String> {
        let name = valid_name(name)?;
        let show = show.validated()?;
        self.change(|shows| {
            let id = Uuid::new_v4().to_string();
            shows.push(SavedShow { id: id.clone(), name, saved_at: Local::now().to_rfc3339(), show });
            Ok(id)
        })
    }

    pub fn load(&self, id: &str) -> Result<SavedShow, String> {
        let saved = self.read()?.into_iter().find(|saved| saved.id == id).ok_or("The show was not found")?;
        Ok(SavedShow { show: saved.show.validated()?, ..saved })
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<(), String> {
        let name = valid_name(name)?;
        self.change(|shows| {
            shows.iter_mut().find(|saved| saved.id == id).ok_or("The show was not found")?.name = name;
            Ok(())
        })
    }

    pub fn delete(&self, id: &str) -> Result<(), String> {
        self.change(|shows| {
            let count = shows.len();
            shows.retain(|saved| saved.id != id);
            if shows.len() == count { Err("The show was not found".to_string()) } else { Ok(()) }
        })
    }

    /// Remembers where a moved song is now.
    pub fn move_song(&self, id: &str, song_file: PathBuf) -> Result<(), String> {
        self.change(|shows| {
            shows.iter_mut().find(|saved| saved.id == id).ok_or("The show was not found")?.show.song_file = song_file;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::show::light_show::{Action, Moment, StripPart};

    /// A folder of its own for each test, inside the build folder, so that no real shows are touched.
    struct TestFolder(PathBuf);

    impl TestFolder {
        fn new() -> Self {
            let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/show-library-tests").join(Uuid::new_v4().to_string());
            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        fn library(&self) -> ShowLibrary {
            ShowLibrary::new(self.0.join("shows.json"))
        }
    }

    impl Drop for TestFolder {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    fn show(song_file: PathBuf) -> Show {
        Show {
            title: "Test".to_string(),
            song_file,
            song_in_archive: None,
            length_seconds: 60.0,
            colors: vec![[0, 100, 100, 0]],
            beats: vec![0.5, 1.0],
            moments: vec![Moment {
                seconds: 1.0, part: StripPart { start: 0.0, end: 0.2 }, action: Action::Flash,
                color: [240, 100, 100, 0], strength: 1.0, priority: 3,
            }],
        }
    }

    #[test]
    fn shows_are_saved_listed_renamed_and_deleted() {
        let folder = TestFolder::new();
        let library = folder.library();
        assert_eq!(library.list().unwrap(), Vec::new());

        let song = folder.0.join("song.ogg");
        fs::write(&song, b"music").unwrap();
        let first = library.save("  First  ", show(song.clone())).unwrap();
        let second = library.save("Second", show(folder.0.join("gone.ogg"))).unwrap();
        let listed = library.list().unwrap();
        assert_eq!(listed.iter().map(|saved| (saved.name.as_str(), saved.song_found)).collect::<Vec<_>>(), [("First", true), ("Second", false)]);
        assert_eq!((listed[0].song_name.as_str(), listed[0].moment_count), ("song.ogg", 1));
        assert_eq!(library.load(&first).unwrap().show, show(song));

        library.rename(&second, "Renamed").unwrap();
        library.delete(&first).unwrap();
        assert_eq!(library.list().unwrap().iter().map(|saved| saved.name.clone()).collect::<Vec<_>>(), ["Renamed"]);
        assert!(library.save("   ", show(folder.0.join("song.ogg"))).is_err());
        assert!(library.delete(&first).is_err());
        assert!(library.load("unknown").is_err());
    }

    #[test]
    fn a_moved_song_can_be_found_again() {
        let folder = TestFolder::new();
        let library = folder.library();
        let id = library.save("Show", show(folder.0.join("old.ogg"))).unwrap();
        let new_place = folder.0.join("new.ogg");
        fs::write(&new_place, b"music").unwrap();
        library.move_song(&id, new_place.clone()).unwrap();
        assert_eq!(library.load(&id).unwrap().show.song_file, new_place);
        assert!(library.list().unwrap()[0].song_found);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_never_overwritten() {
        let folder = TestFolder::new();
        let library = folder.library();
        for damaged in [&b"{ not json"[..], br#"{ "version": 99, "shows": [] }"#] {
            fs::write(&library.path, damaged).unwrap();
            assert!(library.list().is_err());
            assert!(library.save("Show", show(folder.0.join("song.ogg"))).is_err());
            assert!(library.rename("any", "Name").is_err());
            assert_eq!(fs::read(&library.path).unwrap(), damaged);
        }
    }

    #[test]
    fn saving_replaces_the_file_in_one_step() {
        let folder = TestFolder::new();
        let library = folder.library();
        library.save("First", show(folder.0.join("song.ogg"))).unwrap();
        // A crash while writing leaves only the unfinished file behind
        fs::write(library.path.with_extension("json.unfinished"), b"half").unwrap();
        assert_eq!(library.list().unwrap().len(), 1);
        library.save("Second", show(folder.0.join("song.ogg"))).unwrap();
        assert_eq!(library.list().unwrap().len(), 2);
        assert!(!library.path.with_extension("json.unfinished").exists());
    }

    #[test]
    fn a_show_edited_by_hand_is_checked_when_loaded() {
        let folder = TestFolder::new();
        let library = folder.library();
        let id = library.save("Show", show(folder.0.join("song.ogg"))).unwrap();
        let content = fs::read_to_string(&library.path).unwrap().replace(r#""strength":1.0"#, r#""strength":1e30"#);
        fs::write(&library.path, content).unwrap();
        assert_eq!(library.load(&id).unwrap().show.moments[0].strength, 2.0);
    }
}
