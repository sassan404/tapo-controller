use std::time::Duration;
use tapo::requests::{SegmentEffect, SegmentEffectType};
use tokio::time::Instant;

use crate::segments::{
    build_design, scaled_color, SegmentAnimation, SegmentColor, SegmentSource, SegmentState, SegmentView, OFF,
};

// The same id every time, as a new one makes the strip blink
pub const LIVE_DESIGN_ID: &str = "TapoController_Music";
pub const LIVE_DESIGN_NAME: &str = "Music";

/// How closely `keep_short_flashes` looks between two frames.
const SAMPLE_INTERVAL: Duration = Duration::from_millis(20);
/// How much brighter than both of its neighbors a moment has to be to count as a short flash.
const SHORT_FLASH_BRIGHTNESS: u16 = 20;

/// What the strip shows until the next frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub segments: Vec<SegmentState>,
    /// A motion that the strip runs by itself, with its speed from 1 to 10.
    pub motion: Option<(SegmentEffectType, u8)>,
}

impl Frame {
    pub fn still(mut segments: Vec<SegmentState>) -> Self {
        // One state for off, so that equal frames are recognized
        segments.iter_mut().filter(|segment| segment[2] == 0).for_each(|segment| *segment = OFF);
        Self { segments, motion: None }
    }

    pub fn design(&self, overall_brightness: u8) -> Result<SegmentEffect, String> {
        let motion = self.motion.as_ref().map_or(SegmentEffectType::None, |(motion, _)| motion.clone());
        let design = build_design(self.segments.clone(), overall_brightness, motion)?
            .with_id(LIVE_DESIGN_ID)
            .with_name(LIVE_DESIGN_NAME);
        Ok(match self.motion {
            Some((_, speed)) => design.with_speed(speed).with_carousel(false),
            None => design,
        })
    }

    /// What reading the strip would return while it shows this frame.
    pub fn view(&self, overall_brightness: u8) -> SegmentView {
        SegmentView {
            segment_count: self.segments.len(),
            segments: self.segments.iter()
                .map(|&[hue, saturation, brightness, _]| scaled_color(hue, saturation, brightness, Some(overall_brightness)))
                .collect(),
            source: SegmentSource::SegmentEffectRule,
            brightness: overall_brightness,
            effect_id: Some(LIVE_DESIGN_ID.to_string()),
            effect_name: Some(LIVE_DESIGN_NAME.to_string()),
            animated: self.motion.is_some(),
            animation: self.motion.as_ref().and_then(|(motion, speed)| Some(SegmentAnimation {
                motion: serde_json::to_value(motion).ok()?.as_str()?.to_string(),
                speed: *speed,
                carousel_colors: Vec::new(),
            })),
            design: Some(self.segments.iter()
                .map(|&[hue, saturation, brightness, _]| SegmentColor::Color { hue, saturation, brightness })
                .collect()),
            can_change_motion: true,
            save_problem: Some("Music is playing".to_string()),
        }
    }
}

/// Returns the colors for the moment `until`. A segment that flashed after `from` and is already
/// darker again keeps the color of its flash, so that slow updates do not swallow it.
pub fn keep_short_flashes(
    from: Instant,
    until: Instant,
    mut colors_at: impl FnMut(Instant) -> Vec<SegmentState>,
) -> Vec<SegmentState> {
    let first_colors = colors_at(from);
    let mut samples = Vec::new();
    let mut moment = from + SAMPLE_INTERVAL;
    while moment < until {
        samples.push(colors_at(moment));
        moment += SAMPLE_INTERVAL;
    }
    let last_colors = colors_at(until);
    let mut colors = last_colors.clone();
    for sample in samples {
        for (position, sample_color) in sample.into_iter().enumerate() {
            let neighbor_brightness = first_colors[position][2].max(last_colors[position][2]);
            if sample_color[2] >= neighbor_brightness + SHORT_FLASH_BRIGHTNESS && sample_color[2] > colors[position][2] {
                colors[position] = sample_color;
            }
        }
    }
    colors
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIM_RED: SegmentState = [0, 100, 10, 0];
    const BLUE: SegmentState = [240, 100, 100, 0];

    fn milliseconds(count: u64) -> Duration {
        Duration::from_millis(count)
    }

    #[test]
    fn a_flash_between_two_frames_is_kept() {
        let start = Instant::now();
        // Only the first segment flashes, for 40 of the 200 milliseconds
        let colors_at = |moment: Instant| {
            let is_flashing = (milliseconds(80)..milliseconds(120)).contains(&(moment - start));
            vec![if is_flashing { BLUE } else { DIM_RED }, DIM_RED]
        };
        assert_eq!(keep_short_flashes(start, start + milliseconds(200), colors_at), [BLUE, DIM_RED]);
        assert_eq!(keep_short_flashes(start + milliseconds(120), start + milliseconds(300), colors_at), [DIM_RED, DIM_RED]);
    }

    #[test]
    fn a_fade_shows_its_newest_color() {
        let start = Instant::now();
        let colors_at = |moment: Instant| vec![[0, 100, 100 - ((moment - start).as_millis() / 4) as u16, 0]];
        assert_eq!(keep_short_flashes(start, start + milliseconds(200), colors_at), [[0, 100, 50, 0]]);
    }

    #[test]
    fn frames_use_one_id_and_send_a_speed_only_with_a_motion() {
        let still = Frame::still(vec![BLUE, [10, 20, 0, 0]]);
        let mut moving = still.clone();
        moving.motion = Some((SegmentEffectType::Circulating, 7));
        assert_eq!(still.segments, [BLUE, OFF]);
        let (still, moving) = (still.design(40).unwrap(), moving.design(40).unwrap());
        assert_eq!((still.id.as_str(), still.brightness, still.speed), (LIVE_DESIGN_ID, 40, None));
        assert_eq!((moving.id.as_str(), moving.brightness, moving.speed), (LIVE_DESIGN_ID, 40, Some(7)));
    }
}
