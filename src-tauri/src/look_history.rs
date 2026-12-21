//! Looks to go back to, kept in memory for each strip until the app closes.
use std::collections::HashMap;
use std::sync::Mutex;

use crate::device::{DeviceManager, RawSegmentData, TapoDevice};
use crate::music::earlier_lights::{lit_view, restore_lights, StripAccess};

pub const MAXIMUM_BACK_STEPS: usize = 10;

/// What a strip showed before a change.
#[derive(Debug, Clone)]
pub struct EarlierLook {
    pub lights: RawSegmentData,
    /// The name of what the app was drawing, of which only the last frame can come back.
    pub drawn_by_app: Option<String>,
}

#[derive(Default)]
pub struct LookHistory(Mutex<HashMap<String, Vec<EarlierLook>>>);

impl LookHistory {
    /// Remembers the look before a change, keeping only the newest steps.
    pub fn remember(&self, ip: &str, look: EarlierLook) {
        let mut histories = self.0.lock().unwrap();
        let steps = histories.entry(ip.to_string()).or_default();
        steps.push(look);
        let excess = steps.len().saturating_sub(MAXIMUM_BACK_STEPS);
        steps.drain(..excess);
    }

    fn take_previous(&self, ip: &str) -> Option<EarlierLook> {
        self.0.lock().unwrap().get_mut(ip)?.pop()
    }

    pub fn is_empty(&self, ip: &str) -> bool {
        self.0.lock().unwrap().get(ip).is_none_or(|steps| steps.is_empty())
    }
}

/// Reads what the strip shows now, if it answers.
pub async fn read_look(device: &TapoDevice) -> Option<EarlierLook> {
    let report = device.live_output.report();
    let drawn_by_app = report.status.running.then(|| report.look.map_or_else(|| "The last look".to_string(), |look| look.name));
    Some(EarlierLook { lights: device.get_raw_segment_data().await.ok()?, drawn_by_app })
}

pub async fn read_look_of(devices: &DeviceManager, ip: &str) -> Option<EarlierLook> {
    read_look(devices.read().await.get(ip)?).await
}

/// Restores the previous look of this strip. Returns what the user should know about it, if
/// anything. The step stays when the strip does not answer, so that it can be tried again.
pub async fn restore_previous_look(strip: &impl StripAccess, history: &LookHistory, ip: &str) -> Result<Option<String>, String> {
    let earlier = history.take_previous(ip).ok_or(NO_EARLIER_LOOK)?;
    let brightness = lit_view(&earlier.lights).brightness.clamp(1, 100);
    if let Err(reason) = restore_lights(strip, earlier.lights.clone(), brightness).await {
        if strip.read().await.is_err() {
            history.remember(ip, earlier);
        }
        return Err(reason);
    }
    Ok(earlier.drawn_by_app.map(|name| format!("{name} is not running again. The strip shows its last colors.")))
}

pub const NO_EARLIER_LOOK: &str = "there is no earlier look";

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use tapo::requests::SegmentEffectType;

    use crate::music::earlier_lights::StripWrite;
    use crate::music::fake_strip::{strip_data, FakeStrip};
    use crate::music::frame::Frame;
    use crate::scenes::SceneEffect;
    use crate::segments::build_design;

    fn design(states: Vec<[u16; 4]>, brightness: u8, motion: SegmentEffectType) -> SceneEffect {
        let speed = if motion == SegmentEffectType::None { 0 } else { 5 };
        SceneEffect::Segment(build_design(states, brightness, motion).unwrap().with_speed(speed))
    }

    fn stored(lights: RawSegmentData) -> EarlierLook {
        EarlierLook { lights, drawn_by_app: None }
    }

    /// A strip that does not answer.
    struct LostStrip;

    impl StripAccess for LostStrip {
        async fn read(&self) -> Result<RawSegmentData, String> {
            Err("no answer".to_string())
        }

        async fn write(&self, _: StripWrite) -> Result<(), String> {
            Err("no answer".to_string())
        }
    }

    #[tokio::test]
    async fn a_step_is_kept_when_the_strip_does_not_answer() {
        let lights = strip_data(true, 2700, Value::Null, Value::Null);
        let history = LookHistory::default();
        assert!(history.is_empty("strip"));
        history.remember("strip", stored(lights.clone()));
        assert!(restore_previous_look(&LostStrip, &history, "strip").await.is_err());
        assert!(!history.is_empty("strip"));
        assert_eq!(restore_previous_look(&FakeStrip::new(lights), &history, "strip").await, Ok(None));
        assert!(history.is_empty("strip"));
    }

    #[tokio::test]
    async fn going_back_to_what_the_app_drew_says_that_it_does_not_run() {
        let lights = strip_data(true, 2700, Value::Null, Value::Null);
        let history = LookHistory::default();
        history.remember("strip", EarlierLook { lights: lights.clone(), drawn_by_app: Some("Waves".to_string()) });
        let note = restore_previous_look(&FakeStrip::new(lights), &history, "strip").await.unwrap().unwrap();
        assert!(note.starts_with("Waves is not running again"), "{note}");
    }

    #[tokio::test]
    async fn going_back_restores_colors_scenes_music_and_show_frames() {
        let strip = FakeStrip::new(strip_data(true, 2700, Value::Null, Value::Null));
        let history = LookHistory::default();
        let mut expected = vec![strip.raw()];
        let save_before_change = |history: &LookHistory, look: RawSegmentData| {
            history.remember("strip", stored(look));
        };

        // A color
        save_before_change(&history, strip.raw());
        strip.write(StripWrite::Color { hue: 240, saturation: 100, brightness: 70, device_on: true }).await.unwrap();
        expected.push(strip.raw());

        // A still scene design
        save_before_change(&history, strip.raw());
        let still_colors = [vec![[120, 100, 90, 0]; 25], vec![[300, 80, 70, 0]; 25]].concat();
        strip.write(StripWrite::Effect(design(still_colors, 70, SegmentEffectType::None))).await.unwrap();
        expected.push(strip.raw());

        // A moving scene design
        save_before_change(&history, strip.raw());
        let moving_colors = [vec![[20, 100, 100, 0]; 10], vec![[200, 100, 80, 0]; 40]].concat();
        strip.write(StripWrite::Effect(design(moving_colors, 70, SegmentEffectType::Chasing))).await.unwrap();
        expected.push(strip.raw());

        // A music frame
        save_before_change(&history, strip.raw());
        let music = Frame::still(vec![[280, 100, 75, 0]; 50]);
        strip.write(StripWrite::Effect(SceneEffect::Segment(music.design(65).unwrap()))).await.unwrap();
        expected.push(strip.raw());

        // A show frame
        save_before_change(&history, strip.raw());
        let show = Frame::still(vec![[0, 100, 100, 0]; 50]);
        strip.write(StripWrite::Effect(SceneEffect::Segment(show.design(55).unwrap()))).await.unwrap();

        // Going back walks through each look in reverse order
        for look in expected.iter().skip(1).rev() {
            restore_previous_look(&strip, &history, "strip").await.unwrap();
            assert_eq!(lit_view(&strip.raw()), lit_view(look));
        }
        restore_previous_look(&strip, &history, "strip").await.unwrap();
        assert_eq!(lit_view(&strip.raw()), lit_view(&expected[0]));
        assert!(restore_previous_look(&strip, &history, "strip").await.is_err());
    }

    #[test]
    fn only_the_newest_ten_looks_are_kept_and_each_strip_has_its_own() {
        let history = LookHistory::default();
        for brightness in 1..=12 {
            let mut raw = strip_data(true, 2700, Value::Null, Value::Null);
            raw.device.brightness = brightness;
            history.remember("first", stored(raw));
        }
        let mut other = strip_data(true, 2700, Value::Null, Value::Null);
        other.device.brightness = 99;
        history.remember("second", stored(other));

        let mut kept = Vec::new();
        while let Some(look) = history.take_previous("first") {
            kept.push(look.lights.device.brightness);
        }
        assert_eq!(kept, [12, 11, 10, 9, 8, 7, 6, 5, 4, 3]);
        let second = history.take_previous("second").unwrap();
        assert_eq!(second.lights.device.brightness, 99);
        assert!(history.take_previous("second").is_none());
    }
}
