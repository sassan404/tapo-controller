//! A strip for tests, which shows what it is sent like the L930 does.
use std::sync::Mutex;
use std::time::Duration;
use serde_json::{json, Value};

use super::earlier_lights::{StripAccess, StripWrite};
use crate::device::RawSegmentData;
use crate::scenes::SceneEffect;

pub struct FakeStrip {
    pub raw: Mutex<RawSegmentData>,
    pub writes: Mutex<Vec<StripWrite>>,
    pub reply_time: Duration,
}

pub fn strip_data(device_on: bool, color_temp: u16, rule: Value, effect: Value) -> RawSegmentData {
    serde_json::from_value(json!({
        "device": {
            "model": "L930", "firmware": "1.4.3 Build 260430 Rel.163123", "device_on": device_on,
            "brightness": 60, "hue": 31, "saturation": 61, "color_temp": color_temp
        },
        "segment_count": 50, "segment_effect_rule": rule, "lighting_effect": effect
    })).unwrap()
}

impl FakeStrip {
    pub fn new(raw: RawSegmentData) -> Self {
        Self { raw: Mutex::new(raw), writes: Mutex::new(Vec::new()), reply_time: Duration::ZERO }
    }

    pub fn raw(&self) -> RawSegmentData {
        self.raw.lock().unwrap().clone()
    }

    fn show(&self, write: &StripWrite) {
        let mut raw = self.raw.lock().unwrap();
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
}

impl StripAccess for FakeStrip {
    async fn read(&self) -> Result<RawSegmentData, String> {
        tokio::time::sleep(self.reply_time).await;
        Ok(self.raw())
    }

    async fn write(&self, write: StripWrite) -> Result<(), String> {
        tokio::time::sleep(self.reply_time).await;
        self.show(&write);
        self.writes.lock().unwrap().push(write);
        Ok(())
    }
}
