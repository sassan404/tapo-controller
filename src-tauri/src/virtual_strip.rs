//! A strip that only exists in the app, to try everything without a real one. It takes the same
//! requests as an L930, about as slowly, and shows what it was really sent in its own window.
use std::sync::Mutex;
use std::time::Duration;
use log::error;
use tapo::requests::SegmentEffect;
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::device::{DeviceInfo, DeviceManager, RawSegmentData, SegmentDeviceInfo};
use crate::music::earlier_lights::StripWrite;
use crate::scenes::SceneEffect;
use crate::segments::{build_segment_view, SegmentView};

/// Stands in for the IP address. It is also the label of the window.
pub const VIRTUAL_STRIP: &str = "virtual-strip";
const SEGMENT_COUNT: u16 = 50;
/// An L930 takes about 7 to 8 changes per second.
const WRITE_TIME: Duration = Duration::from_millis(130);
const READ_TIME: Duration = Duration::from_millis(60);

pub fn is_virtual(ip: &str) -> bool {
    ip == VIRTUAL_STRIP
}

/// Changes what a strip reports as the L930 does when it is sent this. The tests' strip shares it.
pub fn apply_write(raw: &mut RawSegmentData, write: &StripWrite) {
    match write {
        StripWrite::Effect(SceneEffect::Segment(effect)) => {
            raw.segment_effect_rule = Some(serde_json::from_value(serde_json::to_value(effect).unwrap()).unwrap());
            raw.lighting_effect.iter_mut().for_each(|effect| effect.enable = false);
            raw.device.device_on = true;
        }
        StripWrite::Effect(SceneEffect::Lighting(effect)) => {
            raw.lighting_effect = Some(serde_json::from_value(serde_json::to_value(effect).unwrap()).unwrap());
            raw.segment_effect_rule.iter_mut().for_each(|rule| rule.enable = false);
            raw.device.device_on = true;
        }
        &StripWrite::Color { hue, saturation, brightness, device_on } => {
            (raw.device.hue, raw.device.saturation, raw.device.color_temp) = (Some(hue), Some(saturation.into()), 0);
            (raw.device.brightness, raw.device.device_on) = (brightness, device_on);
            raw.segment_effect_rule.iter_mut().for_each(|rule| rule.enable = false);
            raw.lighting_effect.iter_mut().for_each(|effect| effect.enable = false);
        }
        &StripWrite::White { color_temp, brightness, device_on } => {
            (raw.device.color_temp, raw.device.brightness, raw.device.device_on) = (color_temp, brightness, device_on);
            raw.segment_effect_rule.iter_mut().for_each(|rule| rule.enable = false);
            raw.lighting_effect.iter_mut().for_each(|effect| effect.enable = false);
        }
        StripWrite::On => raw.device.device_on = true,
        StripWrite::Off => raw.device.device_on = false,
    }
}

type OnChange = Box<dyn Fn(SegmentView) + Send + Sync>;

pub struct VirtualStrip {
    raw: Mutex<RawSegmentData>,
    /// A strip answers one request at a time.
    answering: tokio::sync::Mutex<()>,
    on_change: OnChange,
}

impl VirtualStrip {
    /// Starts as a warm white, like a new strip.
    pub fn new(on_change: impl Fn(SegmentView) + Send + Sync + 'static) -> Self {
        let raw = RawSegmentData {
            device: SegmentDeviceInfo {
                model: "L930".to_string(),
                firmware: "virtual".to_string(),
                device_on: true,
                brightness: 80,
                hue: Some(0),
                saturation: Some(100),
                color_temp: 2700,
            },
            segment_count: Some(SEGMENT_COUNT),
            segment_effect_rule: None,
            lighting_effect: None,
        };
        Self { raw: Mutex::new(raw), answering: Default::default(), on_change: Box::new(on_change) }
    }

    /// What the strip shows now, without asking it as the app does.
    pub fn view(&self) -> SegmentView {
        build_segment_view(&self.raw.lock().unwrap())
    }

    pub async fn read(&self) -> RawSegmentData {
        let _answering = self.answering.lock().await;
        tokio::time::sleep(READ_TIME).await;
        self.raw.lock().unwrap().clone()
    }

    pub async fn info(&self) -> DeviceInfo {
        let device = self.read().await.device;
        DeviceInfo {
            device_id: VIRTUAL_STRIP.to_string(),
            nickname: "Virtual strip".to_string(),
            model: device.model,
            device_on: device.device_on,
            brightness: device.brightness,
            hue: device.hue,
            saturation: device.saturation,
            color_temp: Some(device.color_temp),
            ip: VIRTUAL_STRIP.to_string(),
        }
    }

    async fn change(&self, change: impl FnOnce(&mut RawSegmentData)) {
        let _answering = self.answering.lock().await;
        tokio::time::sleep(WRITE_TIME).await;
        change(&mut self.raw.lock().unwrap());
        (self.on_change)(self.view());
    }

    pub async fn write(&self, write: &StripWrite) {
        self.change(|raw| apply_write(raw, write)).await;
    }

    pub async fn write_design(&self, design: SegmentEffect) {
        self.write(&StripWrite::Effect(SceneEffect::Segment(design))).await;
    }

    pub async fn set_brightness(&self, brightness: u8) {
        self.change(|raw| raw.device.brightness = brightness).await;
    }

    pub async fn dim_segment_effect(&self, brightness: u8) {
        self.change(|raw| raw.segment_effect_rule.iter_mut().for_each(|rule| rule.brightness = Some(brightness))).await;
    }

    pub async fn dim_lighting_effect(&self, brightness: u8) {
        self.change(|raw| raw.lighting_effect.iter_mut().for_each(|effect| effect.brightness = Some(brightness))).await;
    }

    /// Like the L930, a color or white lights the strip and keeps its own brightness.
    pub async fn set_color(&self, hue: u16, saturation: u8) {
        self.change(|raw| {
            let brightness = raw.device.brightness;
            apply_write(raw, &StripWrite::Color { hue, saturation, brightness, device_on: true });
        }).await;
    }

    pub async fn set_white(&self, color_temp: u16) {
        self.change(|raw| {
            let brightness = raw.device.brightness;
            apply_write(raw, &StripWrite::White { color_temp, brightness, device_on: true });
        }).await;
    }
}

// ============ Window ============

/// Tells the window about every change.
pub fn new_for_app(app: &tauri::AppHandle) -> VirtualStrip {
    let app = app.clone();
    VirtualStrip::new(move |view| { app.emit_to(VIRTUAL_STRIP, "virtual-strip-changed", view).ok(); })
}

/// `None` while there is no virtual strip.
#[tauri::command]
pub async fn virtual_strip_view(devices: tauri::State<'_, DeviceManager>) -> Result<Option<SegmentView>, String> {
    let connected_devices = devices.read().await;
    let Some(device) = connected_devices.get(VIRTUAL_STRIP) else { return Ok(None) };
    Ok(device.virtual_view().await)
}

/// Opens the window with the large strip, or brings it to the front. The window's label tells the
/// interface which page to show. Async, as creating a window in another command can hang on Windows.
#[tauri::command]
pub async fn open_virtual_strip_window(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(VIRTUAL_STRIP) {
        window.unminimize().ok();
        window.show().ok();
        return window.set_focus().map_err(|error| error.to_string());
    }
    WebviewWindowBuilder::new(&app, VIRTUAL_STRIP, WebviewUrl::default())
        .title("Virtual strip")
        .inner_size(1000.0, 220.0)
        .min_inner_size(360.0, 140.0)
        // Otherwise the main window covers it with the first click
        .always_on_top(true)
        .build()
        .map(|_| ())
        .map_err(|error| format!("The window could not be opened: {error}"))
}

/// For when the virtual strip is removed.
pub fn close_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window(VIRTUAL_STRIP) {
        if let Err(close_error) = window.destroy() {
            error!("Closing the virtual strip's window failed: {close_error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use tapo::requests::SegmentEffectType;
    use tokio::time::Instant;
    use crate::segments::{change_motion, paint_segments, start_painting, SegmentSource};

    fn strip() -> (VirtualStrip, Arc<Mutex<Vec<SegmentView>>>) {
        let shown = Arc::new(Mutex::new(Vec::new()));
        let reported = shown.clone();
        (VirtualStrip::new(move |view| reported.lock().unwrap().push(view)), shown)
    }

    #[tokio::test(start_paused = true)]
    async fn a_new_virtual_strip_can_be_painted_moved_and_dimmed() {
        let (strip, shown) = strip();
        assert_eq!((strip.view().segment_count, strip.view().brightness), (50, 80));

        let painted = serde_json::from_value(serde_json::json!([{ "position": 3, "hue": 240, "saturation": 100, "brightness": 100 }])).unwrap();
        let painted: Vec<crate::segments::PaintedSegment> = painted;
        strip.write_design(paint_segments(&strip.read().await, &painted).unwrap()).await;
        let view = strip.view();
        assert_eq!(view.source, SegmentSource::SegmentEffectRule);
        assert_ne!(view.segments[3], view.segments[4]);

        strip.write_design(change_motion(&strip.read().await, SegmentEffectType::Breathe, 5).unwrap()).await;
        assert!(strip.view().animated);
        strip.dim_segment_effect(20).await;
        assert_eq!((strip.view().brightness, strip.view().animated), (20, true));
        assert_eq!(shown.lock().unwrap().len(), 3, "the window hears about every change");
    }

    #[tokio::test(start_paused = true)]
    async fn a_color_a_white_and_the_power_are_shown() {
        let (strip, _) = strip();
        strip.set_color(120, 90).await;
        assert_eq!((strip.view().source, strip.read().await.device.hue), (SegmentSource::Solid, Some(120)));
        strip.write(&StripWrite::Off).await;
        assert_eq!(strip.view().source, SegmentSource::Off);
        strip.set_white(4000).await;
        assert_eq!((strip.view().source, strip.info().await.color_temp), (SegmentSource::Solid, Some(4000)));
        strip.set_brightness(35).await;
        assert_eq!(strip.view().brightness, 35);
    }

    #[tokio::test(start_paused = true)]
    async fn every_built_in_scene_that_a_strip_runs_itself_is_shown() {
        let mut scene_count = 0;
        for scene in crate::scenes::scenes() {
            let Some(effect) = crate::scenes::scene_effect(&scene.id, 70) else { continue };
            scene_count += 1;
            let (strip, _) = strip();
            strip.write(&StripWrite::Effect(effect)).await;
            assert!(matches!(strip.view().source, SegmentSource::SegmentEffectRule | SegmentSource::LightingEffect), "{}", scene.key);
            start_painting(&strip.read().await).unwrap();
        }
        assert!(scene_count > 0);
    }

    #[tokio::test(start_paused = true)]
    async fn it_takes_as_many_changes_per_second_as_the_l930() {
        let (strip, shown) = strip();
        let started_at = Instant::now();
        tokio::join!(strip.set_brightness(10), strip.set_brightness(20), strip.set_brightness(30));
        assert_eq!(started_at.elapsed(), WRITE_TIME * 3, "requests wait for each other");
        assert_eq!(shown.lock().unwrap().iter().map(|view| view.brightness).collect::<Vec<_>>(), [10, 20, 30]);
    }
}
