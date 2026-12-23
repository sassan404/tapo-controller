//! A strip for tests, which shows what it is sent like the L930 does.
use std::sync::Mutex;
use std::time::Duration;
use serde_json::{json, Value};

use super::earlier_lights::{StripAccess, StripWrite};
use crate::device::RawSegmentData;
use crate::virtual_strip::apply_write;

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
}

impl StripAccess for FakeStrip {
    async fn read(&self) -> Result<RawSegmentData, String> {
        tokio::time::sleep(self.reply_time).await;
        Ok(self.raw())
    }

    async fn write(&self, write: StripWrite) -> Result<(), String> {
        tokio::time::sleep(self.reply_time).await;
        apply_write(&mut self.raw.lock().unwrap(), &write);
        self.writes.lock().unwrap().push(write);
        Ok(())
    }
}
