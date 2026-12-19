use std::sync::Arc;
use tauri::State;
use tauri::async_runtime::spawn_blocking;
use serde::{Deserialize, Serialize};
use tapo::requests::SegmentEffectType;
use log::error;
use uuid::Uuid;

use crate::device::{connect_device, connect_saved_strips, ConnectReason, DeviceManager, TapoDevice, DeviceInfo};
use crate::saved_scenes::{SceneLibrary, SAVED_SCENE_KEY_PREFIX};
use crate::scenes::{saved_scene, scenes, Scene, SceneChoice, SURPRISE_KEY};
use crate::segments::read_look;
use crate::segments::{build_segment_view, PaintedSegment, SegmentView};
use crate::session::{StripStates, StripStatus};
use crate::storage::{Storage, Preset, Schedule, SavedDevice};
use crate::scheduler::SchedulerManager;
use crate::discovery;
use crate::music::live_session::{stop_all_live_sessions, stop_live_session};
use crate::credentials::{
    Login, LoginState, SavedCredentials, load_saved_credentials, store_saved_credentials, restore_login,
    save_password_to_keyring, get_password_from_keyring, clear_password_from_keyring,
};

// ============ State wrappers ============

pub struct StorageState(pub Arc<Storage>);
pub struct SchedulerState(pub SchedulerManager);
pub struct SceneLibraryState(pub SceneLibrary);

// ============ Request/Response types ============

#[derive(Deserialize)]
pub struct LoginRequest {
    email: String,
    password: String,
    #[serde(rename = "rememberMe")]
    remember_me: bool,
}

#[derive(Deserialize)]
pub struct PowerRequest {
    on: bool,
    ip: Option<String>,
}

#[derive(Deserialize)]
pub struct BrightnessRequest {
    value: i32,
    ip: Option<String>,
}

#[derive(Deserialize)]
pub struct ColorRequest {
    hue: i32,
    saturation: i32,
    ip: Option<String>,
}

#[derive(Deserialize)]
pub struct PaintSegmentsRequest {
    segments: Vec<PaintedSegment>,
    ip: Option<String>,
}

#[derive(Deserialize)]
pub struct MotionRequest {
    /// `none` stills the design.
    motion: SegmentEffectType,
    speed: u8,
    ip: Option<String>,
}

#[derive(Deserialize)]
pub struct StartPaintingRequest {
    ip: Option<String>,
}

#[derive(Deserialize)]
pub struct StartSceneRequest {
    /// The key of a listed or saved scene, or `surprise`.
    key: String,
    ip: Option<String>,
}

#[derive(Deserialize)]
pub struct SaveSceneRequest {
    name: String,
    ip: Option<String>,
}

#[derive(Deserialize)]
pub struct TemperatureRequest {
    kelvin: i32,
    ip: Option<String>,
}

#[derive(Deserialize)]
pub struct EffectRequest {
    name: String,
    ip: Option<String>,
}

#[derive(Deserialize)]
pub struct CreatePresetRequest {
    name: String,
    hue: Option<i32>,
    saturation: Option<i32>,
    brightness: i32,
    color_temperature: Option<i32>,
    effect: Option<String>,
}

#[derive(Deserialize)]
pub struct CreateScheduleRequest {
    name: String,
    time: String,
    days: Vec<i32>,
    action: String,
    preset_id: Option<String>,
    brightness: Option<i32>,
    enabled: Option<bool>,
}

#[derive(Serialize)]
pub struct SuccessResponse {
    success: bool,
}

/// `warning` tells the user what the keychain refused.
#[derive(Serialize)]
pub struct KeychainResponse {
    warning: Option<&'static str>,
}

#[derive(Serialize)]
pub struct DevicesListResponse {
    devices: Vec<DeviceListItem>,
}

#[derive(Serialize)]
pub struct DeviceListItem {
    ip: String,
    nickname: Option<String>,
    model: Option<String>,
    connected: bool,
    login_refused: bool,
    device_on: Option<bool>,
    brightness: Option<u8>,
}

// ============ Auth Commands ============

/// Finds the login to start with: from the keychain, or once from the old plain text file.
pub async fn restore_saved_login(app: &tauri::AppHandle, storage: Arc<Storage>) -> Option<Login> {
    let saved_credentials = load_saved_credentials(app).unwrap_or_else(|e| {
        error!("{}", e);
        SavedCredentials::default()
    });
    let saved_email = saved_credentials.email.clone();

    let login = spawn_blocking(move || {
        restore_login(&storage, saved_credentials, save_password_to_keyring, get_password_from_keyring)
    }).await.ok().flatten()?;

    // The keychain holds only the password, so the next start needs the email that belongs to it
    if login.email != saved_email {
        if let Err(e) = store_saved_credentials(app, &login.email, true) {
            error!("{}", e);
        }
    }
    Some(login)
}

/// Only keeps the login. The password is checked when a device connects.
#[tauri::command]
pub async fn login(
    req: LoginRequest,
    app: tauri::AppHandle,
    login_state: State<'_, LoginState>,
    strip_states: State<'_, StripStates>,
) -> Result<KeychainResponse, String> {
    let mut current_login = login_state.write().await;
    store_saved_credentials(&app, &req.email, req.remember_me)?;
    *current_login = Some(Login { email: req.email, password: req.password.clone() });
    strip_states.allow_all_logins();

    let keychain_result = spawn_blocking(move || {
        if req.remember_me {
            save_password_to_keyring(&req.password)
        } else {
            clear_password_from_keyring()
        }
    }).await.unwrap_or_else(|_| Err("The keychain call stopped unexpectedly".to_string()));

    tauri::async_runtime::spawn(async move { connect_saved_strips(&app).await });

    Ok(KeychainResponse {
        warning: keychain_result.err().map(|e| {
            error!("{}", e);
            if req.remember_me {
                "Your password could not be saved in the system keychain. You are signed in until you close the app."
            } else {
                "A password saved earlier could not be removed from the system keychain."
            }
        }),
    })
}

#[tauri::command]
pub async fn logout(
    app: tauri::AppHandle,
    devices: State<'_, DeviceManager>,
    login_state: State<'_, LoginState>,
) -> Result<KeychainResponse, String> {
    stop_all_live_sessions(&app).await;
    let mut current_login = login_state.write().await;
    *current_login = None;
    devices.write().await.clear();

    let keychain_result = spawn_blocking(clear_password_from_keyring).await
        .unwrap_or_else(|_| Err("The keychain call stopped unexpectedly".to_string()));

    Ok(KeychainResponse {
        warning: keychain_result.err().map(|e| {
            error!("{}", e);
            // Otherwise the next start would sign in with the password that is still there
            let forgotten = load_saved_credentials(&app)
                .and_then(|saved| store_saved_credentials(&app, &saved.email, false));
            if let Err(e) = forgotten {
                error!("{}", e);
            }
            "Your password could not be removed from the system keychain."
        }),
    })
}

#[tauri::command]
pub async fn auth_status(
    devices: State<'_, DeviceManager>,
    login_state: State<'_, LoginState>,
) -> Result<serde_json::Value, String> {
    if login_state.read().await.is_none() {
        return Ok(serde_json::json!({ "authenticated": false, "connected": false }));
    }

    let dm = devices.read().await;
    if let Some(device) = dm.values().next() {
        match device.get_info().await {
            Ok(info) => Ok(serde_json::json!({
                "authenticated": true,
                "connected": true,
                "device": info
            })),
            Err(_) => Ok(serde_json::json!({ "authenticated": true, "connected": false })),
        }
    } else {
        Ok(serde_json::json!({ "authenticated": true, "connected": false }))
    }
}

#[tauri::command]
pub async fn last_ip(
    storage: State<'_, StorageState>,
) -> Result<serde_json::Value, String> {
    let ip = storage.0.get_last_ip();
    Ok(serde_json::json!({ "ip": ip }))
}

// ============ Device Management Commands ============

#[tauri::command]
pub async fn list_devices(
    devices: State<'_, DeviceManager>,
    storage: State<'_, StorageState>,
    strip_states: State<'_, StripStates>,
) -> Result<DevicesListResponse, String> {
    let connected = devices.read().await;
    let saved = storage.0.get_saved_devices();

    let mut result = Vec::new();
    for s in saved {
        let mut item = DeviceListItem {
            ip: s.ip.clone(),
            nickname: s.nickname.clone(),
            model: s.model.clone(),
            connected: connected.contains_key(&s.ip),
            login_refused: false,
            device_on: None,
            brightness: None,
        };

        let music_brightness = connected.get(&s.ip).and_then(|device| device.live_output.running_brightness());
        if let Some(brightness) = music_brightness {
            // Reading would only delay the music's frames
            item.device_on = Some(true);
            item.brightness = Some(brightness);
        } else if let Some(device) = connected.get(&s.ip) {
            match device.get_info().await {
                Ok(info) => {
                    item.nickname = Some(info.nickname);
                    item.device_on = Some(info.device_on);
                    // While an effect runs, its brightness counts instead of the strip's own
                    item.brightness = Some(match device.get_raw_segment_data().await {
                        Ok(raw) => build_segment_view(&raw).brightness,
                        Err(_) => info.brightness,
                    });
                }
                Err(_) => {
                    item.connected = false;
                }
            }
        }

        // After reading the strip, which can renew its session
        let strip_state = strip_states.get(&s.ip);
        item.login_refused = strip_state.login_refused();
        strip_state.update_shown_status(StripStatus { connected: item.connected, login_refused: item.login_refused });

        result.push(item);
    }

    Ok(DevicesListResponse { devices: result })
}

#[tauri::command]
pub async fn delete_device(
    ip: String,
    app: tauri::AppHandle,
    devices: State<'_, DeviceManager>,
    storage: State<'_, StorageState>,
) -> Result<SuccessResponse, String> {
    stop_live_session(&app, &ip).await;
    // Held for both, so that a connection that is just being made is not kept
    let mut dm = devices.write().await;
    dm.remove(&ip);
    storage.0.remove_saved_device(&ip);
    Ok(SuccessResponse { success: true })
}

#[tauri::command]
pub async fn add_device(
    ip: String,
    app: tauri::AppHandle,
    storage: State<'_, StorageState>,
) -> Result<serde_json::Value, String> {
    let info = connect_device(&app, &ip, ConnectReason::Add).await?;

    // Save device info for persistence
    storage.0.save_device_info(SavedDevice {
        ip: ip.clone(),
        nickname: Some(info.nickname.clone()),
        model: Some(info.model.clone()),
        added_at: None,
    })?;

    // Save last IP
    storage.0.save_last_ip(&ip)?;

    Ok(serde_json::json!({ "success": true, "device": info }))
}

#[tauri::command]
pub async fn reconnect_device(
    ip: String,
    app: tauri::AppHandle,
) -> Result<serde_json::Value, String> {
    let info = connect_device(&app, &ip, ConnectReason::Reconnect).await?;
    Ok(serde_json::json!({ "success": true, "device": info }))
}

/// Does not contact the strip.
#[tauri::command]
pub async fn login_refused(ip: String, strip_states: State<'_, StripStates>) -> Result<bool, String> {
    Ok(strip_states.get(&ip).login_refused())
}

// ============ Device Discovery ============

#[tauri::command]
pub async fn discover_devices_cmd() -> Result<serde_json::Value, String> {
    let result = discovery::discover_devices().await?;
    Ok(serde_json::to_value(result).map_err(|e| e.to_string())?)
}

// ============ Device Control Commands ============

#[tauri::command]
pub async fn device_info(
    ip: Option<String>,
    devices: State<'_, DeviceManager>,
) -> Result<DeviceInfo, String> {
    let dm = devices.read().await;
    let device = if let Some(ref ip) = ip {
        dm.get(ip)
    } else {
        dm.values().next()
    };

    match device {
        Some(d) => d.get_info().await,
        None => Err("Not connected to device".to_string()),
    }
}

#[tauri::command]
pub async fn device_segments(
    ip: Option<String>,
    devices: State<'_, DeviceManager>,
) -> Result<SegmentView, String> {
    let connected_devices = devices.read().await;
    let device = if let Some(ref ip) = ip {
        connected_devices.get(ip)
    } else {
        connected_devices.values().next()
    };

    match device {
        Some(device) => Ok(build_segment_view(&device.get_raw_segment_data().await?)),
        None => Err("Not connected to device".to_string()),
    }
}

#[tauri::command]
pub async fn paint_segments(
    req: PaintSegmentsRequest,
    devices: State<'_, DeviceManager>,
) -> Result<SuccessResponse, String> {
    let connected_devices = devices.read().await;
    let device = if let Some(ref ip) = req.ip {
        connected_devices.get(ip)
    } else {
        connected_devices.values().next()
    };

    match device {
        Some(device) => {
            device.paint_segments(&req.segments).await?;
            Ok(SuccessResponse { success: true })
        }
        None => Err("Not connected to device".to_string()),
    }
}

#[tauri::command]
pub async fn set_motion(
    req: MotionRequest,
    devices: State<'_, DeviceManager>,
) -> Result<SuccessResponse, String> {
    let connected_devices = devices.read().await;
    let device = if let Some(ref ip) = req.ip {
        connected_devices.get(ip)
    } else {
        connected_devices.values().next()
    };

    match device {
        Some(device) => {
            device.set_motion(req.motion, req.speed).await?;
            Ok(SuccessResponse { success: true })
        }
        None => Err("Not connected to device".to_string()),
    }
}

#[tauri::command]
pub async fn start_painting(
    req: StartPaintingRequest,
    devices: State<'_, DeviceManager>,
) -> Result<SuccessResponse, String> {
    let connected_devices = devices.read().await;
    let device = if let Some(ref ip) = req.ip {
        connected_devices.get(ip)
    } else {
        connected_devices.values().next()
    };

    match device {
        Some(device) => {
            device.start_painting().await?;
            Ok(SuccessResponse { success: true })
        }
        None => Err("Not connected to device".to_string()),
    }
}

#[tauri::command]
pub fn list_scenes() -> Vec<Scene> {
    scenes()
}

#[tauri::command]
pub async fn start_scene(
    req: StartSceneRequest,
    devices: State<'_, DeviceManager>,
    library: State<'_, SceneLibraryState>,
) -> Result<SuccessResponse, String> {
    let choice = if req.key == SURPRISE_KEY {
        SceneChoice::Surprise(*Uuid::new_v4().as_bytes())
    } else if let Some(id) = req.key.strip_prefix(SAVED_SCENE_KEY_PREFIX) {
        SceneChoice::Saved(library.0.load(id)?)
    } else {
        SceneChoice::Listed(req.key)
    };
    let connected_devices = devices.read().await;
    let device = if let Some(ref ip) = req.ip {
        connected_devices.get(ip)
    } else {
        connected_devices.values().next()
    };

    match device {
        Some(device) => {
            device.start_scene(&choice).await?;
            Ok(SuccessResponse { success: true })
        }
        None => Err("Not connected to device".to_string()),
    }
}

#[tauri::command]
pub fn list_saved_scenes(library: State<'_, SceneLibraryState>) -> Result<Vec<Scene>, String> {
    Ok(library.0.list()?.iter().map(saved_scene).collect())
}

/// Reads the strip and saves what it shows under this name.
#[tauri::command]
pub async fn save_scene(
    req: SaveSceneRequest,
    devices: State<'_, DeviceManager>,
    library: State<'_, SceneLibraryState>,
) -> Result<Scene, String> {
    let connected_devices = devices.read().await;
    let device = match req.ip {
        Some(ref ip) => connected_devices.get(ip),
        None => connected_devices.values().next(),
    }.ok_or("Not connected to device")?;
    if device.live_output.status().running {
        return Err("Stop the music to save this look".to_string());
    }
    let look = read_look(&device.get_raw_segment_data().await?)?;
    Ok(saved_scene(&library.0.save(&req.name, look)?))
}

#[tauri::command]
pub fn rename_saved_scene(id: String, name: String, library: State<'_, SceneLibraryState>) -> Result<(), String> {
    library.0.rename(&id, &name)
}

/// Leaves the lights as they are.
#[tauri::command]
pub fn delete_saved_scene(id: String, library: State<'_, SceneLibraryState>) -> Result<(), String> {
    library.0.delete(&id)
}

#[tauri::command]
pub async fn device_power(
    req: PowerRequest,
    devices: State<'_, DeviceManager>,
) -> Result<SuccessResponse, String> {
    let dm = devices.read().await;
    let device = if let Some(ref ip) = req.ip {
        dm.get(ip)
    } else {
        dm.values().next()
    };

    match device {
        Some(d) => {
            if req.on {
                d.turn_on().await?;
            } else {
                d.turn_off().await?;
            }
            Ok(SuccessResponse { success: true })
        }
        None => Err("Not connected to device".to_string()),
    }
}

#[tauri::command]
pub async fn device_brightness(
    req: BrightnessRequest,
    devices: State<'_, DeviceManager>,
) -> Result<SuccessResponse, String> {
    let dm = devices.read().await;
    let device = if let Some(ref ip) = req.ip {
        dm.get(ip)
    } else {
        dm.values().next()
    };

    match device {
        Some(d) => {
            d.dim(req.value as u8).await?;
            Ok(SuccessResponse { success: true })
        }
        None => Err("Not connected to device".to_string()),
    }
}

#[tauri::command]
pub async fn device_color(
    req: ColorRequest,
    devices: State<'_, DeviceManager>,
) -> Result<SuccessResponse, String> {
    let dm = devices.read().await;
    let device = if let Some(ref ip) = req.ip {
        dm.get(ip)
    } else {
        dm.values().next()
    };

    match device {
        Some(d) => {
            d.set_color(req.hue as u16, req.saturation as u8).await?;
            Ok(SuccessResponse { success: true })
        }
        None => Err("Not connected to device".to_string()),
    }
}

#[tauri::command]
pub async fn device_temperature(
    req: TemperatureRequest,
    devices: State<'_, DeviceManager>,
) -> Result<SuccessResponse, String> {
    let dm = devices.read().await;
    let device = if let Some(ref ip) = req.ip {
        dm.get(ip)
    } else {
        dm.values().next()
    };

    match device {
        Some(d) => {
            d.set_color_temperature(req.kelvin as u16).await?;
            Ok(SuccessResponse { success: true })
        }
        None => Err("Not connected to device".to_string()),
    }
}

#[tauri::command]
pub async fn device_effect(
    req: EffectRequest,
    devices: State<'_, DeviceManager>,
) -> Result<SuccessResponse, String> {
    let dm = devices.read().await;
    let device = if let Some(ref ip) = req.ip {
        dm.get(ip)
    } else {
        dm.values().next()
    };

    match device {
        Some(d) => {
            d.set_effect(&req.name).await?;
            Ok(SuccessResponse { success: true })
        }
        None => Err("Not connected to device".to_string()),
    }
}

#[tauri::command]
pub async fn available_effects() -> Result<serde_json::Value, String> {
    Ok(serde_json::json!({ "effects": TapoDevice::get_available_effects() }))
}

// ============ Preset Commands ============

#[tauri::command]
pub async fn list_presets(
    storage: State<'_, StorageState>,
) -> Result<serde_json::Value, String> {
    let presets = storage.0.get_presets();
    Ok(serde_json::json!({ "presets": presets }))
}

#[tauri::command]
pub async fn create_preset(
    req: CreatePresetRequest,
    storage: State<'_, StorageState>,
) -> Result<serde_json::Value, String> {
    let preset = Preset {
        id: String::new(),
        name: req.name,
        hue: req.hue,
        saturation: req.saturation,
        brightness: req.brightness,
        color_temperature: req.color_temperature,
        effect: req.effect,
        created_at: String::new(),
    };
    let saved = storage.0.save_preset(preset)?;
    Ok(serde_json::json!({ "preset": saved }))
}

#[tauri::command]
pub async fn delete_preset_cmd(
    preset_id: String,
    storage: State<'_, StorageState>,
) -> Result<SuccessResponse, String> {
    if storage.0.delete_preset(&preset_id) {
        Ok(SuccessResponse { success: true })
    } else {
        Err("Preset not found".to_string())
    }
}

#[tauri::command]
pub async fn apply_preset(
    preset_id: String,
    devices: State<'_, DeviceManager>,
    storage: State<'_, StorageState>,
) -> Result<SuccessResponse, String> {
    let preset = storage.0.get_preset(&preset_id)
        .ok_or("Preset not found")?;

    let dm = devices.read().await;
    let device = dm.values().next()
        .ok_or("Not connected to device")?;

    device.turn_on().await?;
    device.set_brightness(preset.brightness as u8).await?;

    if let (Some(hue), Some(sat)) = (preset.hue, preset.saturation) {
        device.set_color(hue as u16, sat as u8).await?;
    } else if let Some(temp) = preset.color_temperature {
        device.set_color_temperature(temp as u16).await?;
    }

    if let Some(ref effect) = preset.effect {
        device.set_effect(effect).await?;
    }

    Ok(SuccessResponse { success: true })
}

// ============ Schedule Commands ============

#[tauri::command]
pub async fn list_schedules(
    storage: State<'_, StorageState>,
) -> Result<serde_json::Value, String> {
    let schedules = storage.0.get_schedules();
    Ok(serde_json::json!({ "schedules": schedules }))
}

#[tauri::command]
pub async fn create_schedule(
    req: CreateScheduleRequest,
    storage: State<'_, StorageState>,
    scheduler: State<'_, SchedulerState>,
) -> Result<serde_json::Value, String> {
    let schedule = Schedule {
        id: String::new(),
        name: req.name,
        time: req.time,
        days: req.days,
        action: req.action,
        preset_id: req.preset_id,
        brightness: req.brightness,
        enabled: req.enabled.unwrap_or(true),
        created_at: String::new(),
    };
    let saved = storage.0.save_schedule(schedule)?;

    // Add to scheduler
    {
        let mut sched = scheduler.0.write().await;
        sched.add_schedule_job(&saved).await?;
    }

    Ok(serde_json::json!({ "schedule": saved }))
}

#[tauri::command]
pub async fn update_schedule(
    schedule_id: String,
    req: CreateScheduleRequest,
    storage: State<'_, StorageState>,
    scheduler: State<'_, SchedulerState>,
) -> Result<serde_json::Value, String> {
    let schedule = Schedule {
        id: schedule_id.clone(),
        name: req.name,
        time: req.time,
        days: req.days,
        action: req.action,
        preset_id: req.preset_id,
        brightness: req.brightness,
        enabled: req.enabled.unwrap_or(true),
        created_at: String::new(),
    };

    let updated = storage.0.update_schedule(&schedule_id, schedule)
        .ok_or("Schedule not found")?;

    // Update scheduler
    {
        let mut sched = scheduler.0.write().await;
        sched.remove_schedule_job(&schedule_id).await.ok();
        if updated.enabled {
            sched.add_schedule_job(&updated).await?;
        }
    }

    Ok(serde_json::json!({ "schedule": updated }))
}

#[tauri::command]
pub async fn delete_schedule_cmd(
    schedule_id: String,
    storage: State<'_, StorageState>,
    scheduler: State<'_, SchedulerState>,
) -> Result<SuccessResponse, String> {
    {
        let mut sched = scheduler.0.write().await;
        sched.remove_schedule_job(&schedule_id).await.ok();
    }

    if storage.0.delete_schedule(&schedule_id) {
        Ok(SuccessResponse { success: true })
    } else {
        Err("Schedule not found".to_string())
    }
}

#[tauri::command]
pub async fn toggle_schedule(
    schedule_id: String,
    storage: State<'_, StorageState>,
    scheduler: State<'_, SchedulerState>,
) -> Result<serde_json::Value, String> {
    let schedules = storage.0.get_schedules();
    let schedule = schedules.iter().find(|s| s.id == schedule_id)
        .ok_or("Schedule not found")?;

    let mut updated = schedule.clone();
    updated.enabled = !updated.enabled;
    storage.0.update_schedule(&schedule_id, updated.clone())
        .ok_or("Failed to update schedule")?;

    {
        let mut sched = scheduler.0.write().await;
        if updated.enabled {
            sched.add_schedule_job(&updated).await?;
        } else {
            sched.remove_schedule_job(&schedule_id).await.ok();
        }
    }

    Ok(serde_json::json!({ "enabled": updated.enabled }))
}

// ============ Credential Storage Commands ============

#[tauri::command]
pub async fn get_saved_credentials(
    app: tauri::AppHandle,
) -> Result<SavedCredentials, String> {
    load_saved_credentials(&app)
}
