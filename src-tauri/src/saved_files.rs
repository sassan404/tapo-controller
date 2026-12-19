//! What the show library and the saved scenes share for their files.
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

/// Trims the name and keeps at most `longest` characters. `missing_name` is the error for an empty one.
pub fn valid_name(name: &str, longest: usize, missing_name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(missing_name.to_string());
    }
    Ok(name.chars().take(longest).collect())
}

/// Writes next to the file first and then replaces it, so that a crash leaves the old or the new
/// file, but never a damaged one. `contents` names what the file holds, such as "shows".
pub fn write_safely(path: &Path, content: &[u8], contents: &str) -> Result<(), String> {
    let folder = path.parent().ok_or_else(|| format!("The {contents} have no folder"))?;
    fs::create_dir_all(folder).map_err(|error| format!("The folder for the {contents} could not be made: {error}"))?;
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
        format!("The {contents} could not be saved: {error}")
    })
}
