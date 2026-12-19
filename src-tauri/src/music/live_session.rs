use std::time::Duration;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::frame::Frame;
use super::frame_writer::{write_frames, FrameSource, FrameTarget, WriteReport, WriterEnd};
use super::light_delay::LightDelays;
use super::live_output::{LiveOutputStatus, StartedOutput};
use crate::device::DeviceManager;
use crate::segments::SegmentView;

#[derive(Clone, Serialize)]
struct LiveFrameEvent<'event> {
    ip: &'event str,
    view: SegmentView,
}

#[derive(Clone, Serialize)]
struct LiveOutputEvent<'event> {
    ip: &'event str,
    status: LiveOutputStatus,
}

/// Looks the strip up for every write, so that it can be removed or reconnected meanwhile.
struct ConnectedStrip {
    app: AppHandle,
    ip: String,
    output_id: u64,
}

impl FrameTarget for ConnectedStrip {
    async fn overall_brightness(&self) -> Option<u8> {
        let devices = self.app.state::<DeviceManager>().inner().clone();
        let connected_devices = devices.read().await;
        connected_devices.get(&self.ip)?.live_output.overall_brightness(self.output_id)
    }

    async fn write_frame(&self, frame: &Frame) -> Result<Option<u8>, String> {
        let devices = self.app.state::<DeviceManager>().inner().clone();
        let connected_devices = devices.read().await;
        match connected_devices.get(&self.ip) {
            Some(device) => device.live_output.write_frame(device, self.output_id, frame).await,
            None => Ok(None),
        }
    }
}

pub async fn live_output_status(app: &AppHandle, ip: &str) -> LiveOutputStatus {
    let devices = app.state::<DeviceManager>().inner().clone();
    let connected_devices = devices.read().await;
    connected_devices.get(ip).map(|device| device.live_output.status()).unwrap_or_default()
}

async fn emit_status(app: &AppHandle, ip: &str) {
    let status = live_output_status(app, ip).await;
    app.emit("live-output-changed", LiveOutputEvent { ip, status }).ok();
}

/// Shows the frames of a source on the strip until the source ends or something stops it, and then
/// gives the lights back.
pub async fn start_live_session<Source: FrameSource + 'static>(
    app: &AppHandle,
    ip: &str,
    create_source: impl FnOnce(&StartedOutput) -> Result<Source, String>,
    mut report: impl FnMut(&WriteReport) + Send + 'static,
) -> Result<(), String> {
    let devices = app.state::<DeviceManager>().inner().clone();
    let started = {
        let connected_devices = devices.read().await;
        let device = connected_devices.get(ip).ok_or("Not connected to device")?;
        device.live_output.start(device).await?
    };
    let mut source = match create_source(&started) {
        Ok(source) => source,
        Err(error) => {
            stop_live_session(app, ip).await;
            return Err(error);
        }
    };
    emit_status(app, ip).await;

    let strip = ConnectedStrip { app: app.clone(), ip: ip.to_string(), output_id: started.id };
    tauri::async_runtime::spawn(async move {
        let (app, ip) = (&strip.app, strip.ip.as_str());
        let light_delay = || app.state::<LightDelays>().get(ip);
        let end = write_frames(&strip, &mut source, light_delay, |write| {
            report(&write);
            if let WriteReport::Sent { frame, overall_brightness, .. } = write {
                app.emit("live-frame", LiveFrameEvent { ip, view: frame.view(overall_brightness) }).ok();
            }
        }).await;

        if let Some(device) = devices.read().await.get(ip) {
            match end {
                WriterEnd::Finished => device.live_output.stop(device).await,
                WriterEnd::Stopped => {}
                WriterEnd::Lost(error) => device.live_output.give_up(strip.output_id, &format!(
                    "Stopped, because the strip could not be reached, so your earlier lights are not back: {error}"
                )).await,
            }
        }
        emit_status(app, ip).await;
    });
    Ok(())
}

/// Returns at once when nothing runs.
pub async fn stop_live_session(app: &AppHandle, ip: &str) {
    let devices = app.state::<DeviceManager>().inner().clone();
    if let Some(device) = devices.read().await.get(ip) {
        device.live_output.stop(device).await;
    }
    emit_status(app, ip).await;
}

/// For signing out and quitting. Gives up after a while, as an unreachable strip must not block them.
pub async fn stop_all_live_sessions(app: &AppHandle) {
    let devices = app.state::<DeviceManager>().inner().clone();
    let stop_all = async {
        for device in devices.read().await.values() {
            device.live_output.stop(device).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(5), stop_all).await.ok();
}
