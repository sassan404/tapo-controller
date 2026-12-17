use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use log::debug;
use tapo::{
    ApiClient, TapoResponseError,
    requests::{LightingEffectPreset, SegmentEffect, SegmentEffectType},
    responses::{LightingEffectResult, SegmentEffectRuleResult},
};
use crate::credentials::LoginState;
use crate::segments::{build_segment_view, change_motion, paint_segments, start_painting, PaintedSegment, SegmentSource};

// ============ Device Handle ============

/// Wrapper enum for different Tapo LED strip device types.
/// L930/L920 = RgbicLightStripHandler (supports lighting effects)
/// L900 = RgbLightStripHandler
pub enum DeviceHandle {
    Rgbic(tapo::RgbicLightStripHandler),
    Rgb(tapo::RgbLightStripHandler),
}

// ============ TapoDevice ============

pub struct TapoDevice {
    pub email: String,
    pub password: String,
    pub device_ip: Option<String>,
    pub handle: Option<DeviceHandle>,
    /// Held by every method that changes the strip, from its first read to its last write.
    /// Locking it twice in one task never returns, so such a method must not call another one.
    change_lock: Mutex<()>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub device_id: String,
    pub nickname: String,
    pub model: String,
    pub device_on: bool,
    pub brightness: u8,
    pub hue: Option<u16>,
    pub saturation: Option<u16>,
    pub color_temp: Option<u16>,
    pub ip: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegmentDeviceInfo {
    pub model: String,
    pub firmware: String,
    pub device_on: bool,
    pub brightness: u8,
    pub hue: Option<u16>,
    pub saturation: Option<u16>,
    pub color_temp: u16,
}

/// Segment data as the strip reports it. A call that the strip does not support is `None`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawSegmentData {
    pub device: SegmentDeviceInfo,
    pub segment_count: Option<u16>,
    pub segment_effect_rule: Option<SegmentEffectRuleResult>,
    pub lighting_effect: Option<LightingEffectResult>,
}

/// `ApiClient::l930()` accepts any model, so the handle type does not prove segment support.
fn model_has_segments(model: &str) -> bool {
    model.starts_with("L920") || model.starts_with("L930")
}

fn log_segment_reply<Reply: Serialize>(
    call: &str,
    reply: Result<Reply, tapo::Error>,
) -> Result<Option<Reply>, String> {
    match reply {
        Ok(reply) => {
            debug!("{}: {}", call, serde_json::to_string(&reply).unwrap_or_default());
            Ok(Some(reply))
        }
        Err(error) => {
            debug!("{} failed: {}", call, error);
            match error {
                tapo::Error::Tapo(TapoResponseError::DeviceError { kind: "UNKNOWN_METHOD", .. }) => Ok(None),
                _ => Err(format!("{} failed: {}", call, error)),
            }
        }
    }
}

impl TapoDevice {
    pub fn new(email: &str, password: &str) -> Self {
        Self {
            email: email.to_string(),
            password: password.to_string(),
            device_ip: None,
            handle: None,
            change_lock: Mutex::new(()),
        }
    }

    pub async fn connect(&mut self, ip: &str) -> Result<DeviceInfo, String> {
        let client = ApiClient::new(self.email.clone(), self.password.clone());

        // Try L930 first (most features), fallback to L920, then L900
        // ApiClient::l9xx() consumes self, so we clone between attempts
        let handle = match client.clone().l930(ip).await {
            Ok(device) => DeviceHandle::Rgbic(device),
            Err(_) => match client.clone().l920(ip).await {
                Ok(device) => DeviceHandle::Rgbic(device),
                Err(_) => match client.l900(ip).await {
                    Ok(device) => DeviceHandle::Rgb(device),
                    Err(e) => return Err(format!("Failed to connect to {}: {}", ip, e)),
                },
            },
        };

        self.device_ip = Some(ip.to_string());
        self.handle = Some(handle);
        self.get_info().await
    }

    pub async fn get_info(&self) -> Result<DeviceInfo, String> {
        let ip = self.device_ip.clone().unwrap_or_default();
        match &self.handle {
            Some(DeviceHandle::Rgbic(device)) => {
                let info = device.get_device_info().await
                    .map_err(|e| format!("Failed to get device info: {}", e))?;
                Ok(DeviceInfo {
                    device_id: info.device_id,
                    nickname: info.nickname,
                    model: info.model,
                    device_on: info.device_on,
                    brightness: info.brightness,
                    hue: info.hue,
                    saturation: info.saturation,
                    color_temp: Some(info.color_temp),
                    ip,
                })
            }
            Some(DeviceHandle::Rgb(device)) => {
                let info = device.get_device_info().await
                    .map_err(|e| format!("Failed to get device info: {}", e))?;
                Ok(DeviceInfo {
                    device_id: info.device_id,
                    nickname: info.nickname,
                    model: info.model,
                    device_on: info.device_on,
                    brightness: info.brightness,
                    hue: info.hue,
                    saturation: info.saturation,
                    color_temp: Some(info.color_temp),
                    ip,
                })
            }
            None => Err("Not connected to device".to_string()),
        }
    }

    /// Reads the segment data without changing the strip.
    pub async fn get_raw_segment_data(&self) -> Result<RawSegmentData, String> {
        let device = match &self.handle {
            Some(DeviceHandle::Rgbic(device)) => {
                let info = device.get_device_info().await
                    .map_err(|e| format!("Failed to get device info: {}", e))?;
                SegmentDeviceInfo {
                    model: info.model,
                    firmware: info.fw_ver,
                    device_on: info.device_on,
                    brightness: info.brightness,
                    hue: info.hue,
                    saturation: info.saturation,
                    color_temp: info.color_temp,
                }
            }
            Some(DeviceHandle::Rgb(device)) => {
                let info = device.get_device_info().await
                    .map_err(|e| format!("Failed to get device info: {}", e))?;
                SegmentDeviceInfo {
                    model: info.model,
                    firmware: info.fw_ver,
                    device_on: info.device_on,
                    brightness: info.brightness,
                    hue: info.hue,
                    saturation: info.saturation,
                    color_temp: info.color_temp,
                }
            }
            None => return Err("Not connected to device".to_string()),
        };
        debug!("device info: {}", serde_json::to_string(&device).unwrap_or_default());

        match &self.handle {
            Some(DeviceHandle::Rgbic(strip)) if model_has_segments(&device.model) => {
                // Make all three calls before failing, so the log shows every reply
                let segment_count = log_segment_reply("get_device_segment", strip.get_device_segment().await);
                let segment_effect_rule = log_segment_reply("get_segment_effect_rule", strip.get_segment_effect_rule().await);
                let lighting_effect = log_segment_reply("get_lighting_effect", strip.get_lighting_effect().await);
                Ok(RawSegmentData {
                    device,
                    segment_count: segment_count?.map(|reply| reply.segment),
                    segment_effect_rule: segment_effect_rule?,
                    lighting_effect: lighting_effect?,
                })
            }
            _ => Ok(RawSegmentData {
                device,
                segment_count: None,
                segment_effect_rule: None,
                lighting_effect: None,
            }),
        }
    }

    pub async fn turn_on(&self) -> Result<(), String> {
        let _change_guard = self.change_lock.lock().await;
        match &self.handle {
            Some(DeviceHandle::Rgbic(d)) => d.on().await.map_err(|e| format!("{}", e)),
            Some(DeviceHandle::Rgb(d)) => d.on().await.map_err(|e| format!("{}", e)),
            None => Err("Not connected to device".to_string()),
        }
    }

    pub async fn turn_off(&self) -> Result<(), String> {
        let _change_guard = self.change_lock.lock().await;
        match &self.handle {
            Some(DeviceHandle::Rgbic(d)) => d.off().await.map_err(|e| format!("{}", e)),
            Some(DeviceHandle::Rgb(d)) => d.off().await.map_err(|e| format!("{}", e)),
            None => Err("Not connected to device".to_string()),
        }
    }

    pub async fn set_brightness(&self, brightness: u8) -> Result<(), String> {
        let _change_guard = self.change_lock.lock().await;
        self.write_brightness(brightness).await
    }

    /// The caller holds `change_lock`.
    async fn write_brightness(&self, brightness: u8) -> Result<(), String> {
        let brightness = brightness.clamp(1, 100);
        match &self.handle {
            Some(DeviceHandle::Rgbic(d)) => d.set_brightness(brightness).await.map_err(|e| format!("{}", e)),
            Some(DeviceHandle::Rgb(d)) => d.set_brightness(brightness).await.map_err(|e| format!("{}", e)),
            None => Err("Not connected to device".to_string()),
        }
    }

    /// Changes only the brightness: a running effect is dimmed and keeps running.
    pub async fn dim(&self, brightness: u8) -> Result<(), String> {
        let _change_guard = self.change_lock.lock().await;
        let brightness = brightness.clamp(1, 100);
        let source = build_segment_view(&self.get_raw_segment_data().await?).source;
        match (&self.handle, source) {
            (Some(DeviceHandle::Rgbic(strip)), SegmentSource::SegmentEffectRule) =>
                strip.set_segment_effect_rule_brightness(brightness).await.map_err(|e| format!("{}", e)),
            (Some(DeviceHandle::Rgbic(strip)), SegmentSource::LightingEffect) =>
                strip.set_lighting_effect_brightness(brightness).await.map_err(|e| format!("{}", e)),
            _ => self.write_brightness(brightness).await,
        }
    }

    /// Colors the painted segments and keeps the others.
    pub async fn paint_segments(&self, painted_segments: &[PaintedSegment]) -> Result<(), String> {
        let requested_at = Instant::now();
        let _change_guard = self.change_lock.lock().await;
        let locked_at = Instant::now();
        let raw = self.get_raw_segment_data().await?;
        let read_at = Instant::now();
        let design = paint_segments(&raw, painted_segments)?;
        let result = self.write_design(design).await;
        debug!(
            "paint timing: {} ms waiting for the lock, {} ms reading, {} ms writing",
            (locked_at - requested_at).as_millis(), (read_at - locked_at).as_millis(), read_at.elapsed().as_millis(),
        );
        result
    }

    /// Moves the current design, or stills it for the type `None`.
    pub async fn set_motion(&self, motion: SegmentEffectType, speed: u8) -> Result<(), String> {
        let _change_guard = self.change_lock.lock().await;
        let raw = self.get_raw_segment_data().await?;
        self.write_design(change_motion(&raw, motion, speed)?).await
    }

    /// Replaces a running scene with a still design in its colors.
    pub async fn start_painting(&self) -> Result<(), String> {
        let _change_guard = self.change_lock.lock().await;
        let raw = self.get_raw_segment_data().await?;
        self.write_design(start_painting(&raw)?).await
    }

    /// The caller holds `change_lock`.
    async fn write_design(&self, design: SegmentEffect) -> Result<(), String> {
        match &self.handle {
            Some(DeviceHandle::Rgbic(strip)) => strip.set_segment_effect(design).await.map_err(|error| format!("{}", error)),
            Some(DeviceHandle::Rgb(_)) => Err("This strip has no segment support".to_string()),
            None => Err("Not connected to device".to_string()),
        }
    }

    pub async fn set_color(&self, hue: u16, saturation: u8) -> Result<(), String> {
        let _change_guard = self.change_lock.lock().await;
        let hue = hue.min(360);
        let saturation = saturation.min(100);
        match &self.handle {
            Some(DeviceHandle::Rgbic(d)) => d.set_hue_saturation(hue, saturation).await.map_err(|e| format!("{}", e)),
            Some(DeviceHandle::Rgb(d)) => d.set_hue_saturation(hue, saturation).await.map_err(|e| format!("{}", e)),
            None => Err("Not connected to device".to_string()),
        }
    }

    pub async fn set_color_temperature(&self, kelvin: u16) -> Result<(), String> {
        let _change_guard = self.change_lock.lock().await;
        let kelvin = kelvin.clamp(2500, 6500);
        match &self.handle {
            Some(DeviceHandle::Rgbic(d)) => d.set_color_temperature(kelvin).await.map_err(|e| format!("{}", e)),
            Some(DeviceHandle::Rgb(d)) => d.set_color_temperature(kelvin).await.map_err(|e| format!("{}", e)),
            None => Err("Not connected to device".to_string()),
        }
    }

    pub async fn set_effect(&self, effect_name: &str) -> Result<(), String> {
        let _change_guard = self.change_lock.lock().await;
        let effect = match effect_name.to_lowercase().as_str() {
            "aurora" => LightingEffectPreset::Aurora,
            "bubbling_cauldron" => LightingEffectPreset::BubblingCauldron,
            "candycane" => LightingEffectPreset::CandyCane,
            "christmas" => LightingEffectPreset::Christmas,
            "flicker" => LightingEffectPreset::Flicker,
            "grandmas_christmas_lights" => LightingEffectPreset::GrandmasChristmasLights,
            "hanukkah" => LightingEffectPreset::Hanukkah,
            "haunted_mansion" => LightingEffectPreset::HauntedMansion,
            "icicle" => LightingEffectPreset::Icicle,
            "lightning" => LightingEffectPreset::Lightning,
            "ocean" => LightingEffectPreset::Ocean,
            "rainbow" => LightingEffectPreset::Rainbow,
            "raindrop" => LightingEffectPreset::Raindrop,
            "spring" => LightingEffectPreset::Spring,
            "sunrise" => LightingEffectPreset::Sunrise,
            "sunset" => LightingEffectPreset::Sunset,
            "valentines" => LightingEffectPreset::Valentines,
            _ => return Err(format!("Unknown effect: {}", effect_name)),
        };

        match &self.handle {
            Some(DeviceHandle::Rgbic(d)) => d.set_lighting_effect(effect).await.map_err(|e| format!("{}", e)),
            _ => Err("Effects only supported on L920/L930 devices".to_string()),
        }
    }

    pub fn get_available_effects() -> Vec<String> {
        vec![
            "aurora".to_string(),
            "bubbling_cauldron".to_string(),
            "candycane".to_string(),
            "christmas".to_string(),
            "flicker".to_string(),
            "grandmas_christmas_lights".to_string(),
            "hanukkah".to_string(),
            "haunted_mansion".to_string(),
            "icicle".to_string(),
            "lightning".to_string(),
            "ocean".to_string(),
            "rainbow".to_string(),
            "raindrop".to_string(),
            "spring".to_string(),
            "sunrise".to_string(),
            "sunset".to_string(),
            "valentines".to_string(),
        ]
    }
}

// ============ Device Manager ============

pub type DeviceManager = Arc<RwLock<HashMap<String, TapoDevice>>>;

pub fn new_device_manager() -> DeviceManager {
    Arc::new(RwLock::new(HashMap::new()))
}

/// Connects with the login in memory and keeps the device.
pub async fn connect_device(
    ip: &str,
    device_manager: &DeviceManager,
    login_state: &LoginState,
) -> Result<DeviceInfo, String> {
    let login = login_state.read().await.clone().ok_or("Not signed in")?;
    let mut device = TapoDevice::new(&login.email, &login.password);
    let info = device.connect(ip).await?;

    // Connecting can take a while, and logging out meanwhile must not leave a device connected
    let current_login = login_state.read().await;
    if current_login.as_ref() != Some(&login) {
        return Err("Signed out while connecting".to_string());
    }
    device_manager.write().await.insert(ip.to_string(), device);
    Ok(info)
}
