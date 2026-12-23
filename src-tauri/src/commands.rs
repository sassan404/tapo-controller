use std::sync::Arc;
use tauri::State;
use tauri::async_runtime::spawn_blocking;
use serde::{Deserialize, Serialize};
use tapo::requests::SegmentEffectType;
use log::{error, warn};

use crate::device::{connect_device, connect_saved_strips, ConnectReason, DeviceManager};
use crate::saved_scenes::SceneLibrary;
use crate::scenes::{saved_scene, scenes, Scene};
use crate::scene_commands::LastSurprises;
use crate::look_history::LookHistory;
use crate::segments::{build_segment_view, PaintedSegment};
use crate::session::{StripStates, StripStatus};
use crate::strip_looks::{KnownEffects, NowOnStrip};
use crate::storage::{Storage, SavedDevice};
use crate::virtual_strip::{self, is_virtual, VIRTUAL_STRIP};
use crate::discovery;
use crate::music::live_output::OutputKind;
use crate::music::live_session::{stop_all_live_sessions, stop_live_session};
use crate::credentials::{
    Login, LoginState, SavedCredentials, load_saved_credentials, store_saved_credentials, restore_login,
    save_password_to_keyring, get_password_from_keyring, clear_password_from_keyring,
};

// ============ State wrappers ============

pub struct StorageState(pub Arc<Storage>);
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
pub struct TemperatureRequest {
    kelvin: i32,
    ip: Option<String>,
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
    is_virtual: bool,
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
    storage: State<'_, StorageState>,
) -> Result<KeychainResponse, String> {
    stop_all_live_sessions(&app, "signing out").await;
    let mut current_login = login_state.write().await;
    *current_login = None;
    {
        let mut connected_devices = devices.write().await;
        connected_devices.clear();
        // Otherwise the next start would skip the sign-in screen
        storage.0.remove_saved_device(VIRTUAL_STRIP);
    }
    virtual_strip::close_window(&app);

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
    storage: State<'_, StorageState>,
) -> Result<serde_json::Value, String> {
    if login_state.read().await.is_none() {
        // The virtual strip can be used without an account
        let has_virtual_strip = storage.0.get_saved_devices().iter().any(|device| is_virtual(&device.ip));
        return Ok(serde_json::json!({ "authenticated": has_virtual_strip, "connected": false }));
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

// ============ Device Management Commands ============

#[tauri::command]
pub async fn list_devices(
    app: tauri::AppHandle,
    devices: State<'_, DeviceManager>,
    storage: State<'_, StorageState>,
    strip_states: State<'_, StripStates>,
) -> Result<DevicesListResponse, String> {
    let saved = storage.0.get_saved_devices();
    // It is always ready, also while the start still waits for a real strip that does not answer
    if saved.iter().any(|device| is_virtual(&device.ip)) && !devices.read().await.contains_key(VIRTUAL_STRIP) {
        connect_device(&app, VIRTUAL_STRIP, ConnectReason::Automatic).await.ok();
    }
    let connected = devices.read().await;

    let mut result = Vec::new();
    for s in saved {
        let mut item = DeviceListItem {
            ip: s.ip.clone(),
            nickname: s.nickname.clone(),
            model: s.model.clone(),
            connected: connected.contains_key(&s.ip),
            login_refused: false,
            is_virtual: is_virtual(&s.ip),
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
    stop_live_session(&app, &ip, "the strip was removed").await;
    // Held for both, so that a connection that is just being made is not kept
    let mut dm = devices.write().await;
    dm.remove(&ip);
    storage.0.remove_saved_device(&ip);
    if is_virtual(&ip) {
        virtual_strip::close_window(&app);
    }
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

// ============ Device Discovery ============

#[tauri::command]
pub async fn discover_devices_cmd() -> Result<serde_json::Value, String> {
    let result = discovery::discover_devices().await?;
    Ok(serde_json::to_value(result).map_err(|e| e.to_string())?)
}

// ============ Device Control Commands ============

/// Reads and describes what the strip shows. While the app draws on the strip, it is not asked, as
/// that would delay the frames.
#[tauri::command]
pub async fn now_on_strip(
    ip: String,
    devices: State<'_, DeviceManager>,
    strip_states: State<'_, StripStates>,
    library: State<'_, SceneLibraryState>,
    last_surprises: State<'_, LastSurprises>,
) -> Result<NowOnStrip, String> {
    let connected_devices = devices.read().await;
    let Some(device) = connected_devices.get(&ip) else {
        return Ok(NowOnStrip::without_answer(strip_states.get(&ip).login_refused()));
    };
    if let Some(view) = device.live_output.shown_view() {
        return Ok(NowOnStrip::from_output(view));
    }
    let raw = match device.get_raw_segment_data().await {
        Ok(raw) => raw,
        Err(error) => {
            warn!("Reading {ip} failed: {error}");
            return Ok(NowOnStrip::without_answer(strip_states.get(&ip).login_refused()));
        }
    };
    let status = device.live_output.status();
    let known = KnownEffects {
        last_surprise: last_surprises.get(&ip),
        // The Gallery says when they cannot be read
        saved_scenes: library.0.list().unwrap_or_default(),
        stop_message: if status.kind == Some(OutputKind::Scene) { &status.message } else { "" },
    };
    Ok(NowOnStrip::from_strip(&raw, &known))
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
pub fn list_saved_scenes(library: State<'_, SceneLibraryState>) -> Result<Vec<Scene>, String> {
    Ok(library.0.list()?.iter().map(saved_scene).collect())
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
    history: State<'_, LookHistory>,
) -> Result<SuccessResponse, String> {
    let dm = devices.read().await;
    let ip = req.ip.clone().or_else(|| dm.keys().next().cloned()).ok_or("Not connected to device")?;
    let device = dm.get(&ip).ok_or("Not connected to device")?;
    let before = crate::look_history::read_look(device).await;
    device.set_color(req.hue as u16, req.saturation as u8).await?;
    if let Some(look) = before {
        history.remember(&ip, look);
    }
    Ok(SuccessResponse { success: true })
}

#[tauri::command]
pub async fn device_temperature(
    req: TemperatureRequest,
    devices: State<'_, DeviceManager>,
    history: State<'_, LookHistory>,
) -> Result<SuccessResponse, String> {
    let dm = devices.read().await;
    let ip = req.ip.clone().or_else(|| dm.keys().next().cloned()).ok_or("Not connected to device")?;
    let device = dm.get(&ip).ok_or("Not connected to device")?;
    let before = crate::look_history::read_look(device).await;
    device.set_color_temperature(req.kelvin as u16).await?;
    if let Some(look) = before {
        history.remember(&ip, look);
    }
    Ok(SuccessResponse { success: true })
}

// ============ Credential Storage Commands ============

#[tauri::command]
pub async fn get_saved_credentials(
    app: tauri::AppHandle,
) -> Result<SavedCredentials, String> {
    load_saved_credentials(&app)
}
