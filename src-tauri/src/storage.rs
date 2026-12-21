use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use chrono::Local;

use crate::credentials::Login;

// ============ Models ============

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Settings {
    /// How long each strip takes to show a change, by IP address.
    #[serde(default)]
    pub light_delay_milliseconds: HashMap<String, u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedDevice {
    pub ip: String,
    pub nickname: Option<String>,
    pub model: Option<String>,
    pub added_at: Option<String>,
}

// ============ Storage Manager ============

pub struct Storage {
    data_dir: PathBuf,
}

impl Storage {
    pub fn new(app_data_dir: PathBuf) -> Self {
        let data_dir = app_data_dir.join("data");
        fs::create_dir_all(&data_dir).ok();
        Self { data_dir }
    }

    /// Earlier versions kept the email and password here in plain text.
    fn old_login_path(&self) -> PathBuf {
        self.data_dir.join("credentials.json")
    }

    fn settings_path(&self) -> PathBuf {
        self.data_dir.join("settings.json")
    }

    pub fn shows_path(&self) -> PathBuf {
        self.data_dir.join("shows.json")
    }

    pub fn music_looks_path(&self) -> PathBuf {
        self.data_dir.join("music_looks.json")
    }

    pub fn scenes_path(&self) -> PathBuf {
        self.data_dir.join("scenes.json")
    }

    fn devices_path(&self) -> PathBuf {
        self.data_dir.join("devices.json")
    }

    fn load_json<T: serde::de::DeserializeOwned>(&self, path: &PathBuf) -> Option<T> {
        let content = fs::read_to_string(path).ok()?;
        serde_json::from_str(&content).ok()
    }

    fn save_json<T: Serialize>(&self, path: &PathBuf, data: &T) -> Result<(), String> {
        let content = serde_json::to_string_pretty(data)
            .map_err(|e| format!("Serialize error: {}", e))?;
        fs::write(path, content)
            .map_err(|e| format!("Write error: {}", e))
    }

    // ============ Old Login File ============

    /// `None` also for an empty email or password, which adding a device could write.
    pub fn load_old_login(&self) -> Option<Login> {
        self.load_json(&self.old_login_path()).filter(Login::is_complete)
    }

    pub fn delete_old_login(&self) -> Result<(), String> {
        match fs::remove_file(self.old_login_path()) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(format!("Delete error: {}", e)),
            _ => Ok(()),
        }
    }

    // ============ Settings ============

    pub fn save_settings(&self, settings: &Settings) -> Result<(), String> {
        self.save_json(&self.settings_path(), settings)
    }

    pub fn load_settings(&self) -> Settings {
        self.load_json(&self.settings_path()).unwrap_or_default()
    }

    pub fn save_light_delay(&self, ip: &str, milliseconds: u16) -> Result<(), String> {
        let mut settings = self.load_settings();
        settings.light_delay_milliseconds.insert(ip.to_string(), milliseconds);
        self.save_settings(&settings)
    }

    // ============ Saved Devices ============

    pub fn get_saved_devices(&self) -> Vec<SavedDevice> {
        self.load_json::<Vec<SavedDevice>>(&self.devices_path())
            .unwrap_or_default()
    }

    pub fn save_device_info(&self, device: SavedDevice) -> Result<SavedDevice, String> {
        let mut devices = self.get_saved_devices();
        // Update if exists, otherwise add
        if let Some(idx) = devices.iter().position(|d| d.ip == device.ip) {
            devices[idx] = device.clone();
        } else {
            let mut device = device;
            device.added_at = Some(Local::now().to_rfc3339());
            let dev_clone = device.clone();
            devices.push(device);
            self.save_json(&self.devices_path(), &devices)?;
            return Ok(dev_clone);
        }
        self.save_json(&self.devices_path(), &devices)?;
        Ok(device)
    }

    pub fn remove_saved_device(&self, ip: &str) -> bool {
        let mut devices = self.get_saved_devices();
        let original_len = devices.len();
        devices.retain(|d| d.ip != ip);
        if devices.len() == original_len {
            return false;
        }
        self.save_json(&self.devices_path(), &devices).is_ok()
    }
}
