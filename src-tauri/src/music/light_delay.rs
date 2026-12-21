use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::Instant;

use super::click_player::{ClickPlayer, CLICK_INTERVAL};
use super::frame::{keep_short_flashes, Frame};
use super::frame_writer::FrameSource;
use super::live_activity::{ActivityReader, LiveActivity, LiveSource};
use crate::segments::SegmentState;

/// Until the delay of a strip has been set.
pub const DEFAULT_LIGHT_DELAY_MILLISECONDS: u16 = 100;
pub const MAXIMUM_LIGHT_DELAY_MILLISECONDS: u16 = 500;

const CALM_BRIGHTNESS: f32 = 25.0;
const FLASH_BRIGHTNESS: f32 = 75.0;
const FADE_SECONDS: f32 = 0.5;

/// How long each strip takes to show a change, by IP address.
pub struct LightDelays(Mutex<HashMap<String, u16>>);

impl LightDelays {
    pub fn new(milliseconds_by_ip: HashMap<String, u16>) -> Self {
        Self(Mutex::new(milliseconds_by_ip))
    }

    pub fn get(&self, ip: &str) -> Duration {
        let milliseconds = self.0.lock().unwrap().get(ip).copied().unwrap_or(DEFAULT_LIGHT_DELAY_MILLISECONDS);
        Duration::from_millis(milliseconds.min(MAXIMUM_LIGHT_DELAY_MILLISECONDS).into())
    }

    pub fn set(&self, ip: &str, milliseconds: u16) {
        self.0.lock().unwrap().insert(ip.to_string(), milliseconds);
    }
}

/// When the last click was heard, once there was one.
type LastClick = Arc<Mutex<Option<Instant>>>;

/// Flashes gently when a click can be heard, and plays the clicks while it exists.
pub struct ClickFlashes {
    last_click: LastClick,
    segment_count: usize,
    _click_player: Option<ClickPlayer>,
}

impl ClickFlashes {
    pub fn new(last_click: LastClick, click_player: Option<ClickPlayer>, segment_count: usize) -> Self {
        Self { last_click, segment_count, _click_player: click_player }
    }
}

/// Counts on in equal steps, as a flash has to be sent before its click is heard.
fn flash_color(last_click: Option<Instant>, moment: Instant) -> SegmentState {
    let seconds_since_click = last_click
        .and_then(|last_click| moment.checked_duration_since(last_click))
        .map_or(f32::MAX, |elapsed| elapsed.as_secs_f32() % CLICK_INTERVAL.as_secs_f32());
    let flash = (1.0 - seconds_since_click / FADE_SECONDS).max(0.0);
    [35, 40, (CALM_BRIGHTNESS + (FLASH_BRIGHTNESS - CALM_BRIGHTNESS) * flash) as u16, 0]
}

impl FrameSource for ClickFlashes {
    fn next_frame(&mut self, from: Instant, until: Instant) -> Option<Frame> {
        let last_click = *self.last_click.lock().unwrap();
        Some(Frame::still(keep_short_flashes(from, until, |moment| {
            vec![flash_color(last_click, moment); self.segment_count]
        })))
    }
}

impl LiveSource for ClickFlashes {
    fn activity_reader(&self) -> ActivityReader {
        Arc::new(|| Some(LiveActivity::LightDelayTest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flashes_follow_the_clicks_also_before_the_next_one_is_heard() {
        let click = Instant::now();
        let mut flashes = ClickFlashes::new(Arc::new(Mutex::new(None)), None, 2);
        let mut brightness_at = |milliseconds: u64| {
            let moment = click + Duration::from_millis(milliseconds);
            flashes.next_frame(moment, moment).unwrap().segments[0][2]
        };
        assert_eq!(brightness_at(0), 25);

        let mut flashes = ClickFlashes::new(Arc::new(Mutex::new(Some(click))), None, 2);
        let mut brightness_at = |milliseconds: u64| {
            let moment = click + Duration::from_millis(milliseconds);
            flashes.next_frame(moment, moment).unwrap().segments[0][2]
        };
        assert_eq!([0, 250, 1000, 1999, 2000, 4000].map(&mut brightness_at), [75, 50, 25, 25, 75, 75]);
    }

    #[test]
    fn every_strip_has_its_own_delay() {
        let delays = LightDelays::new(HashMap::from([("first".to_string(), 180)]));
        delays.set("second", 9000);
        assert_eq!(["first", "second", "third"].map(|ip| delays.get(ip).as_millis()), [180, 500, 100]);
    }
}
