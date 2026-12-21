//! Feeds the steps of an evolving scene to the frame writer, each one when it is due.
use std::sync::Arc;
use tapo::requests::SegmentEffectType;
use tokio::time::Instant;

use super::evolution::{Evolution, StepAt};
use crate::music::frame::Frame;
use crate::music::frame_writer::FrameSource;
use crate::music::live_activity::{ActivityReader, LiveActivity, LiveSource};

pub struct EvolvingSource {
    evolution: Arc<Evolution>,
    segment_count: usize,
    started_at: Instant,
    /// The writer asks again while a step lasts, so its frame is kept.
    last_frame: Option<(usize, Frame)>,
}

impl EvolvingSource {
    pub fn new(evolution: Evolution, segment_count: usize) -> Self {
        Self { evolution: Arc::new(evolution), segment_count, started_at: Instant::now(), last_frame: None }
    }
}

impl FrameSource for EvolvingSource {
    /// Gives the step that is due, which the writer sends only when it changes, and `None` after
    /// the last step of a scene that ends.
    fn next_frame(&mut self, _from: Instant, until: Instant) -> Option<Frame> {
        let seconds = until.saturating_duration_since(self.started_at).as_secs_f64();
        let StepAt::Step(index) = self.evolution.step_at(seconds) else { return None };
        if let Some((last_index, frame)) = &self.last_frame {
            if *last_index == index {
                return Some(frame.clone());
            }
        }
        let design = &self.evolution.steps[index].design;
        let mut frame = Frame::still(design.segment_colors(self.segment_count));
        if design.motion != SegmentEffectType::None {
            frame.motion = Some((design.motion.clone(), design.speed.clamp(1, 10)));
        }
        self.last_frame = Some((index, frame.clone()));
        Some(frame)
    }
}

impl LiveSource for EvolvingSource {
    fn activity_reader(&self) -> ActivityReader {
        let (evolution, started_at) = (self.evolution.clone(), self.started_at);
        Arc::new(move || Some(LiveActivity::Scene { progress: evolution.progress_at(started_at.elapsed().as_secs_f64()) }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::time::Duration;
    use crate::evolving_scenes::evolution::EvolvingSettings;
    use crate::music::frame_writer::{write_frames, FrameTarget, WriterEnd};
    use crate::scene_designs::Layout;

    /// A strip that answers at once and remembers when each frame came.
    struct QuickStrip {
        sent: Mutex<Vec<(Duration, Frame)>>,
        started_at: Instant,
        stops_at: Instant,
    }

    impl FrameTarget for QuickStrip {
        async fn overall_brightness(&self) -> Option<u8> {
            (Instant::now() < self.stops_at).then_some(50)
        }

        async fn write_frame(&self, frame: &Frame) -> Result<Option<u8>, String> {
            self.sent.lock().unwrap().push((Instant::now() - self.started_at, frame.clone()));
            Ok(Some(50))
        }
    }

    fn quick_strip(seconds: u64) -> QuickStrip {
        let now = Instant::now();
        QuickStrip { sent: Mutex::new(Vec::new()), started_at: now, stops_at: now + Duration::from_secs(seconds) }
    }

    #[tokio::test(start_paused = true)]
    async fn each_step_is_sent_once_when_it_is_due_with_its_motion() {
        let drift = EvolvingSettings::Drift {
            palettes: vec![vec![[0, 100, 100, 0]], vec![[30, 100, 100, 0]], vec![[60, 100, 100, 0]]],
            layout: Layout::Gradient,
            motion: SegmentEffectType::Breathe,
            speed: 1,
            seconds_per_step: 120,
        };
        let strip = quick_strip(600);
        let mut source = EvolvingSource::new(drift.evolution(), 50);
        assert_eq!(write_frames(&strip, &mut source, || Duration::ZERO, |_| {}, |_| {}).await, WriterEnd::Stopped);
        let sent = strip.sent.lock().unwrap();
        let moments: Vec<u64> = sent.iter().map(|(moment, _)| moment.as_secs()).collect();
        assert_eq!(moments, [0, 120, 240, 360, 480]);
        assert_eq!(sent[1].1.segments[0], [30, 100, 100, 0]);
        assert_eq!(sent[3].1.segments[0], [0, 100, 100, 0], "it starts again after the last palette");
        assert!(sent.iter().all(|(_, frame)| frame.motion == Some((SegmentEffectType::Breathe, 1))));
    }

    #[tokio::test(start_paused = true)]
    async fn sunrise_ends_after_its_last_step() {
        let strip = quick_strip(3600);
        let mut source = EvolvingSource::new(EvolvingSettings::Sunrise { minutes: 10 }.evolution(), 50);
        assert_eq!(write_frames(&strip, &mut source, || Duration::ZERO, |_| {}, |_| {}).await, WriterEnd::Finished);
        let sent = strip.sent.lock().unwrap();
        assert_eq!(sent.len(), 61);
        assert_eq!(sent.last().unwrap().0, Duration::from_secs(600));
        assert!(sent.iter().all(|(_, frame)| frame.motion.is_none()));
        assert!(Instant::now() - strip.started_at <= Duration::from_secs(611));
    }
}
