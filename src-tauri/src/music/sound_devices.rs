use cpal::traits::{DeviceTrait, HostTrait};
use cpal::{Device, Host};
use serde::Serialize;

/// PulseAudio and PipeWire list what an output plays as an input with this ending.
#[cfg(target_os = "linux")]
const MONITOR_ENDING: &str = ".monitor";

#[derive(Debug, Serialize)]
pub struct Microphone {
    pub id: String,
    pub name: String,
}

#[cfg(target_os = "linux")]
pub fn sound_host() -> Result<Host, String> {
    cpal::host_from_id(cpal::HostId::PulseAudio)
        .map_err(|error| format!("PipeWire or PulseAudio could not be reached: {error}"))
}

#[cfg(not(target_os = "linux"))]
pub fn sound_host() -> Result<Host, String> {
    Ok(cpal::default_host())
}

pub fn device_id(device: &Device) -> Option<String> {
    Some(device.id().ok()?.id().to_string())
}

pub fn list_microphones() -> Result<Vec<Microphone>, String> {
    let devices = sound_host()?.input_devices()
        .map_err(|error| format!("The microphones could not be listed: {error}"))?;
    let microphones = devices.filter_map(|device| Some(Microphone { id: device_id(&device)?, name: device.to_string() }));
    #[cfg(target_os = "linux")]
    let microphones = microphones.filter(|microphone| !microphone.id.ends_with(MONITOR_ENDING));
    Ok(microphones.collect())
}

/// Returns the input that hears what this output plays.
#[cfg(target_os = "linux")]
pub fn output_listener(host: &Host, output: &Device) -> Option<Device> {
    let monitor_id = device_id(output)? + MONITOR_ENDING;
    host.input_devices().ok()?.find(|device| device_id(device).as_ref() == Some(&monitor_id))
}

/// Windows and macOS let an output be opened like a microphone.
#[cfg(not(target_os = "linux"))]
pub fn output_listener(_host: &Host, output: &Device) -> Option<Device> {
    Some(output.clone())
}
