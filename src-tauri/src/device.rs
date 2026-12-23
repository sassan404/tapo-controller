use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager};
use tokio::sync::RwLock;
use serde::{Deserialize, Serialize};
use log::{info, trace, warn};
use tapo::{
    ApiClient, TapoResponseError,
    requests::{SegmentEffect, SegmentEffectType},
    responses::{LightingEffectResult, SegmentEffectRuleResult},
};
use crate::commands::StorageState;
use crate::credentials::{Login, LoginState};
use crate::music::earlier_lights::{StripAccess, StripWrite};
use crate::music::live_output::LiveOutput;
use crate::scenes::{start_chosen_scene, SceneChoice, SceneEffect};
use crate::segments::{build_segment_view, change_motion, paint_segments, start_painting, PaintedSegment, SegmentSource, SegmentView};
use crate::virtual_strip::{self, is_virtual, VirtualStrip};
use crate::session::{sort_error, ErrorKind, RenewalReason, Session, StripError, StripState, StripStates, StripStatus};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

// ============ Device Handle ============

/// Wrapper enum for different Tapo LED strip device types.
/// L930/L920 = RgbicLightStripHandler (supports lighting effects)
/// L900 = RgbLightStripHandler
pub enum DeviceHandle {
    Rgbic(tapo::RgbicLightStripHandler),
    Rgb(tapo::RgbLightStripHandler),
    /// For trying the app without a strip.
    Virtual(VirtualStrip),
}

// ============ TapoDevice ============

pub struct TapoDevice {
    /// `None` for the virtual strip, which needs none.
    login: Option<Login>,
    session: Session<DeviceHandle>,
    /// Every method that changes the strip asks it first and holds the guard that it returns.
    /// Asking twice in one task never returns, so such a method must not call another one.
    pub live_output: LiveOutput,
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
) -> Result<Option<Reply>, StripError> {
    match reply {
        Ok(reply) => {
            trace!("{}: {}", call, serde_json::to_string(&reply).unwrap_or_default());
            Ok(Some(reply))
        }
        Err(error) => {
            trace!("{} failed: {}", call, error);
            match error {
                tapo::Error::Tapo(TapoResponseError::DeviceError { kind: "UNKNOWN_METHOD", .. }) => Ok(None),
                _ => Err(StripError::with_context(&format!("{} failed", call), error)),
            }
        }
    }
}

/// Logs in to the strip, whichever protocol it uses now.
async fn log_in(login: Option<&Login>, ip: &str) -> Result<DeviceHandle, StripError> {
    let login = login.ok_or_else(|| StripError::from(NOT_SIGNED_IN.to_string()))?;
    let client = ApiClient::new(login.email.clone(), login.password.clone()).with_timeout(REQUEST_TIMEOUT);

    // Try L930 first (most features), fallback to L920, then L900. All three send the same login,
    // so the next one is pointless when the strip refused it or cannot be reached.
    // ApiClient::l9xx() consumes self, so we clone between attempts
    let stops_attempt = |error: &tapo::Error| {
        sort_error(error) != ErrorKind::Other || matches!(error, tapo::Error::Http(_))
    };
    let result = match client.clone().l930(ip).await {
        Err(error) if !stops_attempt(&error) => match client.clone().l920(ip).await {
            Err(error) if !stops_attempt(&error) => client.l900(ip).await.map(DeviceHandle::Rgb),
            result => result.map(DeviceHandle::Rgbic),
        },
        result => result.map(DeviceHandle::Rgbic),
    };
    result.map_err(|error| StripError::with_context(&format!("Failed to connect to {}", ip), error))
}

/// One try each, without renewing the session. `TapoDevice` does that for whole operations.
impl DeviceHandle {
    async fn get_info(&self, ip: &str) -> Result<DeviceInfo, StripError> {
        let ip = ip.to_string();
        match self {
            DeviceHandle::Virtual(strip) => Ok(strip.info().await),
            DeviceHandle::Rgbic(device) => {
                let info = device.get_device_info().await
                    .map_err(|error| StripError::with_context("Failed to get device info", error))?;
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
            DeviceHandle::Rgb(device) => {
                let info = device.get_device_info().await
                    .map_err(|error| StripError::with_context("Failed to get device info", error))?;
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
        }
    }

    /// Reads the segment data without changing the strip.
    async fn get_raw_segment_data(&self) -> Result<RawSegmentData, StripError> {
        let device = match self {
            DeviceHandle::Virtual(strip) => return Ok(strip.read().await),
            DeviceHandle::Rgbic(device) => {
                let info = device.get_device_info().await
                    .map_err(|error| StripError::with_context("Failed to get device info", error))?;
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
            DeviceHandle::Rgb(device) => {
                let info = device.get_device_info().await
                    .map_err(|error| StripError::with_context("Failed to get device info", error))?;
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
        };
        trace!("device info: {}", serde_json::to_string(&device).unwrap_or_default());

        match self {
            DeviceHandle::Rgbic(strip) if model_has_segments(&device.model) => {
                // Make all three calls before failing, so the log shows every reply
                let segment_count = log_segment_reply("get_device_segment", strip.get_device_segment().await);
                let segment_effect_rule = log_segment_reply("get_segment_effect_rule", strip.get_segment_effect_rule().await);
                let lighting_effect = log_segment_reply("get_lighting_effect", strip.get_lighting_effect().await);
                Ok(RawSegmentData {
                    device,
                    segment_count: segment_count?.map(|reply| reply.segment),
                    segment_effect_rule: segment_effect_rule?,
                    // A placeholder is `None` as well, like an unsupported call
                    lighting_effect: lighting_effect?.flatten(),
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

    async fn write_brightness(&self, brightness: u8) -> Result<(), StripError> {
        let brightness = brightness.clamp(1, 100);
        match self {
            DeviceHandle::Rgbic(d) => d.set_brightness(brightness).await.map_err(StripError::from),
            DeviceHandle::Rgb(d) => d.set_brightness(brightness).await.map_err(StripError::from),
            DeviceHandle::Virtual(strip) => { strip.set_brightness(brightness).await; Ok(()) }
        }
    }

    async fn write_design(&self, design: SegmentEffect) -> Result<(), StripError> {
        match self {
            DeviceHandle::Rgbic(strip) => strip.set_segment_effect(design).await.map_err(StripError::from),
            DeviceHandle::Rgb(_) => Err("This strip has no segment support".to_string().into()),
            DeviceHandle::Virtual(strip) => { strip.write_design(design).await; Ok(()) }
        }
    }

    async fn write_scene(&self, scene: SceneEffect, was_off: bool) -> Result<(), StripError> {
        if let DeviceHandle::Virtual(strip) = self {
            strip.write(&StripWrite::Effect(scene)).await;
            return Ok(());
        }
        let DeviceHandle::Rgbic(strip) = self else {
            return Err("This strip has no segment support".to_string().into());
        };
        match scene {
            SceneEffect::Segment(effect) => strip.set_segment_effect(effect).await?,
            SceneEffect::Lighting(effect) => strip.set_lighting_effect(effect).await?,
        }
        // Only afterwards, so that the strip does not light up in its old colors first
        if was_off {
            strip.on().await?;
        }
        Ok(())
    }
}

impl TapoDevice {
    async fn connect(login: &Login, strip_state: Arc<StripState>) -> Result<(Self, DeviceInfo), StripError> {
        let handle = log_in(Some(login), &strip_state.ip).await?;
        Self::with_handle(handle, Some(login.clone()), strip_state).await
    }

    async fn with_handle(handle: DeviceHandle, login: Option<Login>, strip_state: Arc<StripState>) -> Result<(Self, DeviceInfo), StripError> {
        let info = handle.get_info(&strip_state.ip).await?;
        let device = Self {
            login,
            session: Session::new(handle, strip_state),
            live_output: LiveOutput::default(),
        };
        Ok((device, info))
    }

    /// What the virtual strip shows, or `None` for a real one.
    pub async fn virtual_view(&self) -> Option<SegmentView> {
        match &*self.session.current_handle().await {
            DeviceHandle::Virtual(strip) => Some(strip.view()),
            _ => None,
        }
    }

    /// Runs the operation, and repeats all of it once if the session had to be renewed.
    async fn run<Reply, OperationFuture>(
        &self,
        operation: impl Fn(Arc<DeviceHandle>) -> OperationFuture,
    ) -> Result<Reply, String>
    where
        OperationFuture: Future<Output = Result<Reply, StripError>>,
    {
        self.session.run(|| log_in(self.login.as_ref(), &self.session.strip_state.ip), operation).await
            .map_err(|error| error.message)
    }

    /// Logs in again because the user asked for it.
    async fn reconnect(&self) -> Result<DeviceInfo, String> {
        let ip = &self.session.strip_state.ip;
        let used_handle = self.session.current_handle().await;
        self.session.renew(&used_handle, RenewalReason::RequestedByUser, || log_in(self.login.as_ref(), ip)).await
            .map_err(|error| error.message)?
            .ok_or(LOGIN_REFUSED)?;
        self.get_info().await
    }

    pub async fn get_info(&self) -> Result<DeviceInfo, String> {
        let ip = &self.session.strip_state.ip;
        self.run(move |handle| async move { handle.get_info(ip).await }).await
    }

    /// Reads the segment data without changing the strip.
    pub async fn get_raw_segment_data(&self) -> Result<RawSegmentData, String> {
        self.run(|handle| async move { handle.get_raw_segment_data().await }).await
    }

    pub async fn turn_on(&self) -> Result<(), String> {
        let _change_guard = self.live_output.begin_power_change(self).await;
        self.run(|handle| async move {
            match &*handle {
                DeviceHandle::Rgbic(d) => d.on().await.map_err(StripError::from),
                DeviceHandle::Rgb(d) => d.on().await.map_err(StripError::from),
                DeviceHandle::Virtual(strip) => { strip.write(&StripWrite::On).await; Ok(()) }
            }
        }).await
    }

    pub async fn turn_off(&self) -> Result<(), String> {
        let _change_guard = self.live_output.begin_power_change(self).await;
        self.run(|handle| async move {
            match &*handle {
                DeviceHandle::Rgbic(d) => d.off().await.map_err(StripError::from),
                DeviceHandle::Rgb(d) => d.off().await.map_err(StripError::from),
                DeviceHandle::Virtual(strip) => { strip.write(&StripWrite::Off).await; Ok(()) }
            }
        }).await
    }

    /// Changes only the brightness: a running effect is dimmed and keeps running.
    pub async fn dim(&self, brightness: u8) -> Result<(), String> {
        let brightness = brightness.clamp(1, 100);
        let Some(_change_guard) = self.live_output.begin_dimming(brightness).await else {
            return Ok(());
        };
        self.run(move |handle| async move {
            let source = build_segment_view(&handle.get_raw_segment_data().await?).source;
            match (&*handle, source) {
                (DeviceHandle::Rgbic(strip), SegmentSource::SegmentEffectRule) =>
                    strip.set_segment_effect_rule_brightness(brightness).await.map_err(StripError::from),
                (DeviceHandle::Rgbic(strip), SegmentSource::LightingEffect) =>
                    strip.set_lighting_effect_brightness(brightness).await.map_err(StripError::from),
                (DeviceHandle::Virtual(strip), SegmentSource::SegmentEffectRule) => { strip.dim_segment_effect(brightness).await; Ok(()) }
                (DeviceHandle::Virtual(strip), SegmentSource::LightingEffect) => { strip.dim_lighting_effect(brightness).await; Ok(()) }
                _ => handle.write_brightness(brightness).await,
            }
        }).await
    }

    /// Colors the painted segments and keeps the others.
    pub async fn paint_segments(&self, painted_segments: &[PaintedSegment]) -> Result<(), String> {
        let requested_at = Instant::now();
        let _change_guard = self.live_output.begin_change().await;
        let locked_at = Instant::now();
        self.run(move |handle| async move {
            let started_at = Instant::now();
            let raw = handle.get_raw_segment_data().await?;
            let read_at = Instant::now();
            let design = paint_segments(&raw, painted_segments)?;
            let result = handle.write_design(design).await;
            trace!(
                "paint timing: {} ms waiting for the lock, {} ms reading, {} ms writing",
                (locked_at - requested_at).as_millis(), (read_at - started_at).as_millis(), read_at.elapsed().as_millis(),
            );
            result
        }).await
    }

    /// Moves the current design, or stills it for the type `None`.
    pub async fn set_motion(&self, motion: SegmentEffectType, speed: u8) -> Result<(), String> {
        let _change_guard = self.live_output.begin_change().await;
        let motion = &motion;
        self.run(move |handle| async move {
            let raw = handle.get_raw_segment_data().await?;
            handle.write_design(change_motion(&raw, motion.clone(), speed)?).await
        }).await
    }

    /// Replaces a running scene or color cycle with a design in its colors that can be painted.
    pub async fn start_painting(&self) -> Result<(), String> {
        let _change_guard = self.live_output.begin_change().await;
        self.run(|handle| async move {
            let raw = handle.get_raw_segment_data().await?;
            handle.write_design(start_painting(&raw)?).await
        }).await
    }

    /// Starts a scene at the current brightness, also when the strip is off.
    pub async fn start_scene(&self, choice: &SceneChoice) -> Result<(), String> {
        let _change_guard = self.live_output.begin_change().await;
        self.run(move |handle| async move {
            let raw = handle.get_raw_segment_data().await?;
            handle.write_scene(start_chosen_scene(&raw, choice)?, !raw.device.device_on).await
        }).await
    }

    /// Brings back an earlier look, stopping whatever the app runs meanwhile.
    pub async fn go_back(&self, history: &crate::look_history::LookHistory, ip: &str) -> Result<Option<String>, String> {
        // Before anything that runs is stopped
        if history.is_empty(ip) {
            return Err(crate::look_history::NO_EARLIER_LOOK.to_string());
        }
        let _change_guard = self.live_output.begin_change().await;
        crate::look_history::restore_previous_look(self, history, ip).await
    }

    pub async fn set_color(&self, hue: u16, saturation: u8) -> Result<(), String> {
        let _change_guard = self.live_output.begin_change().await;
        let hue = hue.min(360);
        let saturation = saturation.min(100);
        self.run(move |handle| async move {
            match &*handle {
                DeviceHandle::Rgbic(d) => d.set_hue_saturation(hue, saturation).await.map_err(StripError::from),
                DeviceHandle::Rgb(d) => d.set_hue_saturation(hue, saturation).await.map_err(StripError::from),
                DeviceHandle::Virtual(strip) => { strip.set_color(hue, saturation).await; Ok(()) }
            }
        }).await
    }

    pub async fn set_color_temperature(&self, kelvin: u16) -> Result<(), String> {
        let _change_guard = self.live_output.begin_change().await;
        let kelvin = kelvin.clamp(2500, 6500);
        self.run(move |handle| async move {
            match &*handle {
                DeviceHandle::Rgbic(d) => d.set_color_temperature(kelvin).await.map_err(StripError::from),
                DeviceHandle::Rgb(d) => d.set_color_temperature(kelvin).await.map_err(StripError::from),
                DeviceHandle::Virtual(strip) => { strip.set_white(kelvin).await; Ok(()) }
            }
        }).await
    }

}

impl StripAccess for TapoDevice {
    async fn read(&self) -> Result<RawSegmentData, String> {
        self.get_raw_segment_data().await
    }

    async fn write(&self, write: StripWrite) -> Result<(), String> {
        let write = &write;
        self.run(move |handle| async move {
            if let DeviceHandle::Virtual(strip) = &*handle {
                strip.write(write).await;
                return Ok(());
            }
            let DeviceHandle::Rgbic(strip) = &*handle else {
                return Err("This strip has no segment support".to_string().into());
            };
            let with_power = |device_on| if device_on { strip.set().on() } else { strip.set().off() };
            match write.clone() {
                StripWrite::Effect(effect) => return handle.write_scene(effect, false).await,
                StripWrite::Color { hue, saturation, brightness, device_on } =>
                    with_power(device_on).brightness(brightness).hue_saturation(hue, saturation).send(strip).await,
                StripWrite::White { color_temp, brightness, device_on } =>
                    with_power(device_on).brightness(brightness).color_temperature(color_temp).send(strip).await,
                StripWrite::On => strip.on().await,
                StripWrite::Off => strip.off().await,
            }.map_err(StripError::from)
        }).await
    }
}

// ============ Device Manager ============

pub type DeviceManager = Arc<RwLock<HashMap<String, TapoDevice>>>;

pub fn new_device_manager() -> DeviceManager {
    Arc::new(RwLock::new(HashMap::new()))
}

/// The strip that the tray controls: a real one before the virtual one.
pub fn tray_device(devices: &HashMap<String, TapoDevice>) -> Option<&TapoDevice> {
    devices.iter().min_by_key(|(ip, _)| is_virtual(ip)).map(|(_, device)| device)
}

const LOGIN_REFUSED: &str = "The strip refused the login";
const NOT_SIGNED_IN: &str = "To use a real strip, log out and sign in with your Tapo account";

#[derive(Clone, Copy, PartialEq)]
pub enum ConnectReason {
    /// Never logs in to a strip that refused the login.
    Automatic,
    /// The user pressed Reconnect.
    Reconnect,
    /// The user adds the device, so it may not be saved yet.
    Add,
}

/// Connects with the login in memory and keeps the device.
pub async fn connect_device(app: &tauri::AppHandle, ip: &str, reason: ConnectReason) -> Result<DeviceInfo, String> {
    let device_manager = app.state::<DeviceManager>();
    let login_state = app.state::<LoginState>();
    let strip_state = app.state::<StripStates>().get(ip);

    // Before waiting, so that a login which is refused meanwhile also stops this attempt
    if reason != ConnectReason::Automatic {
        strip_state.allow_login();
    }
    let _connecting_guard = strip_state.connecting.lock().await;

    {
        let connected_devices = device_manager.read().await;
        if let Some(device) = connected_devices.get(ip) {
            return match reason {
                // Connecting the virtual strip again would only forget its lights
                _ if is_virtual(ip) => device.get_info().await,
                ConnectReason::Automatic => device.get_info().await,
                ConnectReason::Reconnect | ConnectReason::Add => device.reconnect().await,
            };
        }
    }
    if strip_state.login_refused() {
        return Err(LOGIN_REFUSED.to_string());
    }

    let login = login_state.read().await.clone();
    let connection = if is_virtual(ip) {
        TapoDevice::with_handle(DeviceHandle::Virtual(virtual_strip::new_for_app(app)), None, strip_state.clone()).await
    } else {
        TapoDevice::connect(login.as_ref().ok_or(NOT_SIGNED_IN)?, strip_state.clone()).await
    };

    // Connecting can take a while, and logging out meanwhile must not leave a device connected
    let current_login = login_state.read().await;
    if !is_virtual(ip) && *current_login != login {
        return Err("Signed out while connecting".to_string());
    }
    let (device, info) = connection.map_err(|error| {
        strip_state.note_failed_login(&error);
        error.message
    })?;

    let mut connected_devices = device_manager.write().await;
    let is_saved = || app.state::<StorageState>().0.get_saved_devices().iter().any(|saved_device| saved_device.ip == ip);
    if reason != ConnectReason::Add && !is_saved() {
        return Err("The device was removed while connecting".to_string());
    }
    connected_devices.insert(ip.to_string(), device);
    info!("Connected to {}", ip);
    Ok(info)
}

/// Connects the saved strips that are not connected, checks the others, and tells the interface
/// about each one that it shows differently.
pub async fn connect_saved_strips(app: &tauri::AppHandle) {
    for saved_device in app.state::<StorageState>().0.get_saved_devices() {
        // The virtual strip works without an account
        if !is_virtual(&saved_device.ip) && app.state::<LoginState>().read().await.is_none() {
            continue;
        }
        // The music notices a lost strip by itself, and a read would only delay its frames
        let plays_music = app.state::<DeviceManager>().read().await.get(&saved_device.ip)
            .is_some_and(|device| device.live_output.status().running);
        if plays_music {
            continue;
        }
        let result = connect_device(app, &saved_device.ip, ConnectReason::Automatic).await;
        if !is_virtual(&saved_device.ip) && app.state::<LoginState>().read().await.is_none() {
            continue;
        }

        let strip_state = app.state::<StripStates>().get(&saved_device.ip);
        let status = StripStatus { connected: result.is_ok(), login_refused: strip_state.login_refused() };

        // Connection changes are logged independently of what the interface was shown, so that a
        // strip that never connects is logged too. A refused login is logged by note_failed_login.
        match &result {
            Ok(_) => {
                if strip_state.note_connected() {
                    info!("{} is back", saved_device.ip);
                }
            }
            Err(error) if !strip_state.login_refused() => {
                if strip_state.note_connection_failure(error) {
                    warn!("{} can't connect: {}", saved_device.ip, error);
                }
            }
            Err(_) => {}
        }

        if strip_state.update_shown_status(status) {
            app.emit("devices-reconnected", ()).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use tapo::responses::DeviceInfoRgbicLightStripResult;

    /// Recorded from an L930 on firmware 1.4.3 after it changed from a painted design to a color,
    /// with the identifying values replaced.
    const DEVICE_INFO: &str = r#"{"device_id":"0000000000000000000000000000000000000000","fw_ver":"1.4.3 Build 260430 Rel.163123","hw_ver":"1.0","type":"SMART.TAPOBULB","model":"L930","mac":"00-00-00-00-00-00","hw_id":"00000000000000000000000000000000","fw_id":"00000000000000000000000000000000","oem_id":"00000000000000000000000000000000","color_temp_range":[2500,6500],"overheated":false,"ip":"192.168.0.2","time_diff":0,"ssid":"VGVzdA==","rssi":-58,"signal_level":2,"longitude":-1879048193,"latitude":-1879048193,"lang":"en_US","avatar":"light_strip","region":"Europe/London","specs":"","nickname":"VGVzdA==","has_set_location_info":false,"lighting_effect":{"enable":0,"id":"","name":"Painted segments","custom":0,"display_colors":[]},"music_rhythm_enable":false,"music_rhythm_mode":"single_lamp","segment_effect":{"id":"TapoController_PaintedSegments","name":"Painted segments","custom":1,"enable":0,"brightness":16,"display_colors":[[0,87,100,0],[298,58,100,0],[182,94,100,0],[135,80,100,0]]},"device_on":true,"brightness":1,"hue":240,"saturation":100,"color_temp":0,"default_states":{"type":"last_states","state":{"brightness":1,"hue":240,"saturation":100,"color_temp":0}}}"#;

    #[test]
    fn device_info_with_a_placeholder_without_brightness_can_be_read() {
        let info: DeviceInfoRgbicLightStripResult = serde_json::from_str(DEVICE_INFO).unwrap();
        assert!(info.lighting_effect.is_none());
        assert_eq!((info.brightness, info.hue, info.device_on), (1, Some(240), true));
    }

    #[test]
    fn device_info_with_leftover_bytes_in_the_unused_lighting_effect_can_be_read() {
        // Recorded while a surprise ran, after a design with many bands, shortened
        let leftover = r#""lighting_effect":{"enable":0,"id":"\u0004\b2","name":"Surprise","custom":31,"brightness":1431273696,"display_colors":[[42405,165,165],[42405,165,165]]}"#;
        let device_info = DEVICE_INFO.replace(
            r#""lighting_effect":{"enable":0,"id":"","name":"Painted segments","custom":0,"display_colors":[]}"#,
            leftover,
        );
        assert!(device_info.contains("1431273696"));
        let info: DeviceInfoRgbicLightStripResult = serde_json::from_str(&device_info).unwrap();
        assert!(info.lighting_effect.is_none());
        assert_eq!((info.brightness, info.device_on), (1, true));
    }
}
