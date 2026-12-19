use std::time::Duration;
use serde::{Deserialize, Serialize};
use tapo::requests::SegmentEffectType;
use tokio::time::Instant;

use super::frame::{keep_short_flashes, Frame};
use super::frame_writer::{FrameSource, WriteReport};
use crate::segments::SegmentState;

const TEST_DURATION: Duration = Duration::from_secs(30);
const PULSES_PER_SECOND: f32 = 2.0;
const MOVED_SEGMENTS_PER_SECOND: f32 = 25.0;
const BLOCK_LENGTH: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeedTest {
    Pulses,
    MovingColors,
    MotionSpeed,
}

pub struct SpeedTestSource {
    test: SpeedTest,
    segment_count: usize,
    started_at: Option<Instant>,
}

impl SpeedTestSource {
    pub fn new(test: SpeedTest, segment_count: usize) -> Self {
        Self { test, segment_count, started_at: None }
    }
}

fn block_color(position: usize) -> SegmentState {
    [(position / BLOCK_LENGTH * 72 % 360) as u16, 100, 100, 0]
}

impl FrameSource for SpeedTestSource {
    fn next_frame(&mut self, from: Instant, until: Instant) -> Option<Frame> {
        let started_at = *self.started_at.get_or_insert(from);
        let elapsed = until - started_at;
        if elapsed >= TEST_DURATION {
            return None;
        }
        let segment_count = self.segment_count;
        Some(match self.test {
            SpeedTest::Pulses => Frame::still(keep_short_flashes(from, until, |moment| {
                let pulse_progress = (moment - started_at).as_secs_f32() * PULSES_PER_SECOND % 1.0;
                vec![[200, 100, (100.0 - 90.0 * pulse_progress) as u16, 0]; segment_count]
            })),
            SpeedTest::MovingColors => {
                let shift = (elapsed.as_secs_f32() * MOVED_SEGMENTS_PER_SECOND) as usize % segment_count;
                Frame::still((0..segment_count)
                    .map(|position| block_color((position + segment_count - shift) % segment_count))
                    .collect())
            }
            // Slower than the strip could take it, as the question is how a change looks
            SpeedTest::MotionSpeed => {
                let speed = [3, 5, 7, 9, 7, 5][elapsed.as_secs() as usize % 6];
                let mut frame = Frame::still((0..segment_count).map(block_color).collect());
                frame.motion = Some((SegmentEffectType::Circulating, speed));
                frame
            }
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SpeedTestResult {
    change_count: usize,
    changes_per_second: f32,
    typical_milliseconds: u64,
    slowest_milliseconds: u64,
    failure_count: usize,
}

#[derive(Default)]
pub struct SpeedTestMeasurement {
    started_at: Option<Instant>,
    durations: Vec<Duration>,
    failure_count: usize,
}

impl SpeedTestMeasurement {
    pub fn add(&mut self, write: &WriteReport) -> SpeedTestResult {
        let now = Instant::now();
        match write {
            WriteReport::Sent { duration, .. } => {
                self.started_at.get_or_insert(now - *duration);
                self.durations.push(*duration);
            }
            WriteReport::Failed => {
                self.started_at.get_or_insert(now);
                self.failure_count += 1;
            }
        }

        let mut sorted_durations = self.durations.clone();
        sorted_durations.sort();
        let milliseconds = |duration: Option<&Duration>| duration.map_or(0, |duration| duration.as_millis() as u64);
        let elapsed_seconds = self.started_at.map_or(0.0, |started_at| (now - started_at).as_secs_f32());
        SpeedTestResult {
            change_count: self.durations.len(),
            changes_per_second: if elapsed_seconds > 0.0 { self.durations.len() as f32 / elapsed_seconds } else { 0.0 },
            typical_milliseconds: milliseconds(sorted_durations.get(sorted_durations.len() / 2)),
            slowest_milliseconds: milliseconds(sorted_durations.last()),
            failure_count: self.failure_count,
        }
    }
}
