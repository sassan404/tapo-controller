use std::io::{Read, Seek};
use serde_json::Value;
use zip::ZipArchive;

/// How much of an untrusted map is read.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub archive_bytes: u64,
    pub entries: usize,
    /// For each text file, after unpacking.
    pub text_bytes: u64,
    pub song_bytes: u64,
    /// For all files together, after unpacking.
    pub total_bytes: u64,
    /// For each light show file.
    pub events: usize,
    pub difficulties: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            archive_bytes: 200 * 1024 * 1024,
            entries: 500,
            text_bytes: 50 * 1024 * 1024,
            song_bytes: 100 * 1024 * 1024,
            total_bytes: 400 * 1024 * 1024,
            events: 500_000,
            difficulties: 64,
        }
    }
}

const INFO_FILE: &str = "info.dat";

/// Reads files from a map archive by name, into memory and within the limits. Nothing is unpacked
/// to the disk, so names in the archive never become paths.
pub struct MapArchive<Reader> {
    archive: ZipArchive<Reader>,
    /// The names of the files inside, which cannot be read are left out.
    names: Vec<String>,
    /// The folder of Info.dat inside the archive, ending in a slash, or empty.
    folder: String,
    info_name: String,
    read_bytes: u64,
    pub limits: Limits,
}

impl<Reader: Read + Seek> MapArchive<Reader> {
    pub fn open(reader: Reader, limits: Limits) -> Result<Self, String> {
        let archive = ZipArchive::new(reader).map_err(|error| format!("This is not a map that can be read: {error}"))?;
        if archive.len() > limits.entries {
            return Err(format!("The map has more than {} files", limits.entries));
        }
        let names: Vec<String> = archive.file_names().filter_map(Result::ok).map(|name| name.into_owned()).collect();
        let info_name = names.iter()
            .filter(|name| name.rsplit('/').next().is_some_and(|file_name| file_name.eq_ignore_ascii_case(INFO_FILE)))
            .min_by_key(|name| (name.len(), name.as_str()))
            .ok_or("The map has no Info.dat")?
            .clone();
        let folder = info_name[..info_name.len() - INFO_FILE.len()].to_string();
        Ok(Self { archive, names, folder, info_name, read_bytes: 0, limits })
    }

    fn entry_name(&self, file_name: &str) -> Option<String> {
        let wanted = format!("{}{}", self.folder, file_name);
        self.names.iter().find(|name| name.eq_ignore_ascii_case(&wanted)).cloned()
    }

    pub fn contains(&self, file_name: &str) -> bool {
        self.entry_name(file_name).is_some()
    }

    /// Reads a file next to Info.dat, with any case.
    pub fn read(&mut self, file_name: &str, limit: u64) -> Result<Vec<u8>, String> {
        let entry_name = self.entry_name(file_name).ok_or_else(|| format!("The map has no file {file_name}"))?;
        self.read_entry(&entry_name, file_name, limit)
    }

    fn read_entry(&mut self, entry_name: &str, shown_name: &str, limit: u64) -> Result<Vec<u8>, String> {
        let limit = limit.min(self.limits.total_bytes.saturating_sub(self.read_bytes));
        let file = self.archive.by_name(entry_name).map_err(|error| format!("{shown_name} cannot be read: {error}"))?;
        let mut bytes = Vec::new();
        file.take(limit + 1).read_to_end(&mut bytes).map_err(|error| format!("{shown_name} is damaged: {error}"))?;
        if bytes.len() as u64 > limit {
            return Err(format!("{shown_name} is too large"));
        }
        self.read_bytes += bytes.len() as u64;
        Ok(bytes)
    }

    pub fn read_json(&mut self, file_name: &str) -> Result<Value, String> {
        let bytes = self.read(file_name, self.limits.text_bytes)?;
        parse_json(&bytes, file_name)
    }

    pub fn read_info(&mut self) -> Result<Value, String> {
        let info_name = self.info_name.clone();
        let bytes = self.read_entry(&info_name, "Info.dat", self.limits.text_bytes)?;
        parse_json(&bytes, "Info.dat")
    }
}

fn parse_json(bytes: &[u8], file_name: &str) -> Result<Value, String> {
    // Some editors start the file with a byte order mark
    let bytes = bytes.strip_prefix("\u{feff}".as_bytes()).unwrap_or(bytes);
    serde_json::from_slice(bytes).map_err(|error| format!("{file_name} is damaged: {error}"))
}
