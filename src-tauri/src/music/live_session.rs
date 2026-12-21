use std::time::Duration;
use serde::Serialize;
use log::{info, warn};
use tauri::{AppHandle, Emitter, Manager};

use super::frame::Frame;
use super::frame_writer::{write_frames, FrameTarget, WriteReport, WriterEnd};
use super::light_delay::LightDelays;
use super::live_activity::LiveSource;
use super::live_output::{LiveOutputReport, OutputKind, OutputLabel, StartedOutput};
use crate::device::DeviceManager;
use crate::segments::SegmentView;

/// How often the interface is told about changes of what runs, such as another style or a pause.
const REPORT_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Clone, Serialize)]
struct LiveFrameEvent<'event> {
    ip: &'event str,
    view: SegmentView,
}

#[derive(Clone, Serialize)]
struct LiveOutputEvent<'event> {
    ip: &'event str,
    status: LiveOutputReport,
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

pub async fn live_output_status(app: &AppHandle, ip: &str) -> LiveOutputReport {
    let devices = app.state::<DeviceManager>().inner().clone();
    let connected_devices = devices.read().await;
    connected_devices.get(ip).map(|device| device.live_output.report()).unwrap_or_default()
}

async fn emit_status(app: &AppHandle, ip: &str) {
    let status = live_output_status(app, ip).await;
    app.emit("live-output-changed", LiveOutputEvent { ip, status }).ok();
}

/// Tells the interface whenever what runs changes, until the output ends or is replaced.
fn report_changes(app: AppHandle, ip: String, output_id: u64) {
    tauri::async_runtime::spawn(async move {
        let devices = app.state::<DeviceManager>().inner().clone();
        let mut last_report = None;
        loop {
            let report = match devices.read().await.get(&ip) {
                Some(device) if device.live_output.overall_brightness(output_id).is_some() => device.live_output.report(),
                _ => return,
            };
            if last_report.as_ref() != Some(&report) {
                app.emit("live-output-changed", LiveOutputEvent { ip: &ip, status: report.clone() }).ok();
                last_report = Some(report);
            }
            tokio::time::sleep(REPORT_INTERVAL).await;
        }
    });
}

/// Shows the frames of a source on the strip until the source ends or something stops it. Then
/// music gives the lights back, and a live scene keeps its last frame.
pub async fn start_live_session<Source: LiveSource + 'static>(
    app: &AppHandle,
    ip: &str,
    label: OutputLabel,
    create_source: impl FnOnce(&StartedOutput) -> Result<Source, String>,
    mut report: impl FnMut(&WriteReport) + Send + 'static,
) -> Result<(), String> {
    let devices = app.state::<DeviceManager>().inner().clone();
    let kind = label.kind;
    let started = {
        let connected_devices = devices.read().await;
        let device = connected_devices.get(ip).ok_or("Not connected to device")?;
        device.live_output.start(device, label.clone()).await?
    };
    let mut source = match create_source(&started) {
        Ok(source) => source,
        Err(error) => {
            stop_live_session(app, ip, "starting failed").await;
            return Err(error);
        }
    };
    if let Some(device) = devices.read().await.get(ip) {
        device.live_output.set_activity(started.id, source.activity_reader());
    }
    let flash_limit_share = devices.read().await.get(ip)
        .and_then(|device| device.live_output.flash_limit_share(started.id));
    emit_status(app, ip).await;
    report_changes(app.clone(), ip.to_string(), started.id);
    info!("Started {}", label.name);

    let strip = ConnectedStrip { app: app.clone(), ip: ip.to_string(), output_id: started.id };
    let label_name = label.name.clone();
    tauri::async_runtime::spawn(async move {
        let (app, ip) = (&strip.app, strip.ip.as_str());
        // A scene of the app is not in step with anything that is heard
        let light_delay = || match kind {
            OutputKind::Music => app.state::<LightDelays>().get(ip),
            OutputKind::Scene => Duration::ZERO,
        };
        let end = write_frames(&strip, &mut source, light_delay, move |share| {
            if let Some(shared) = &flash_limit_share {
                *shared.lock().unwrap() = share;
            }
        }, |write| {
            report(&write);
            if let WriteReport::Sent { frame, overall_brightness, .. } = write {
                app.emit("live-frame", LiveFrameEvent { ip, view: label.label_view(frame.view(overall_brightness)) }).ok();
            }
        }).await;

        if let Some(device) = devices.read().await.get(ip) {
            match end {
                WriterEnd::Finished => {
                    info!("{} finished", label_name);
                    device.live_output.finish_source(device, strip.output_id).await
                }
                WriterEnd::Stopped => {
                    match device.live_output.stop_reason(strip.output_id) {
                        Some(reason) => info!("{} stopped: {}", label_name, reason),
                        None => {
                            let message = device.live_output.status().message;
                            if message.is_empty() {
                                info!("{} stopped", label_name);
                            } else {
                                info!("{}: {}", label_name, message);
                            }
                        }
                    }
                }
                WriterEnd::Lost(error) => {
                    warn!("{} stopped, the strip is unreachable: {}", label_name, error);
                    let message = match kind {
                        OutputKind::Music => format!(
                            "Stopped, because the strip could not be reached, so your earlier lights are not back: {error}"
                        ),
                        OutputKind::Scene => format!("Stopped, because the strip could not be reached: {error}"),
                    };
                    device.live_output.give_up(strip.output_id, &message).await;
                }
            }
        }
        emit_status(app, ip).await;
    });
    Ok(())
}

/// Returns at once when nothing runs.
pub async fn stop_live_session(app: &AppHandle, ip: &str, reason: &str) {
    let devices = app.state::<DeviceManager>().inner().clone();
    if let Some(device) = devices.read().await.get(ip) {
        device.live_output.stop(device, reason).await;
    }
    emit_status(app, ip).await;
}

/// For signing out and quitting. Gives up after a while, as an unreachable strip must not block them.
pub async fn stop_all_live_sessions(app: &AppHandle, reason: &str) {
    let devices = app.state::<DeviceManager>().inner().clone();
    let stop_all = async {
        for device in devices.read().await.values() {
            device.live_output.stop(device, reason).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(5), stop_all).await.ok();
}

/// For closing the window: live and evolving scenes need it, while music goes on in the background.
/// Nothing is sent, as the strip keeps the last frame.
pub async fn stop_app_scenes(app: &AppHandle) {
    let devices = app.state::<DeviceManager>().inner().clone();
    let ips: Vec<String> = devices.read().await.keys().cloned().collect();
    for ip in ips {
        let was_scene = match devices.read().await.get(&ip) {
            Some(device) if device.live_output.status().scene.is_some() => {
                device.live_output.stop_scene("the window was closing").await;
                true
            }
            _ => false,
        };
        if was_scene {
            emit_status(app, &ip).await;
        }
    }
}
