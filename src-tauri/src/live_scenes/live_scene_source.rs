//! Feeds a live scene to the frame writer, at most at the scene's frame rate.
use std::sync::Arc;
use std::time::Duration;
use tokio::time::Instant;

use super::live_scene_frames::live_frame;
use super::live_scene_list::LiveScene;
use crate::music::frame::Frame;
use crate::music::frame_writer::FrameSource;
use crate::music::live_activity::{ActivityReader, LiveActivity, LiveSource};
use crate::segments::SegmentState;

pub struct LiveSceneSource {
    scene: LiveScene,
    colors: Vec<SegmentState>,
    seed: u64,
    segment_count: usize,
    started_at: Instant,
    frame_interval: Duration,
    /// The writer asks again while a frame stays the same, so the last one is kept.
    last_frame: Option<(u64, Frame)>,
}

impl LiveSceneSource {
    pub fn new(scene: LiveScene, colors: Vec<SegmentState>, seed: u64, segment_count: usize) -> Self {
        Self {
            scene,
            colors,
            seed,
            segment_count,
            started_at: Instant::now(),
            frame_interval: Duration::from_secs(1) / scene.frames_per_second(),
            last_frame: None,
        }
    }
}

impl FrameSource for LiveSceneSource {
    /// Gives the same frame until the next one is due, which the writer does not send again.
    fn next_frame(&mut self, _from: Instant, until: Instant) -> Option<Frame> {
        let elapsed = until.saturating_duration_since(self.started_at);
        let number = (elapsed.as_nanos() / self.frame_interval.as_nanos()) as u64;
        if let Some((last_number, frame)) = &self.last_frame {
            if *last_number == number {
                return Some(frame.clone());
            }
        }
        let seconds = (self.frame_interval * number as u32).as_secs_f32();
        let frame = Frame::still(live_frame(self.scene, &self.colors, self.seed, seconds, self.segment_count));
        self.last_frame = Some((number, frame.clone()));
        Some(frame)
    }
}

impl LiveSource for LiveSceneSource {
    fn activity_reader(&self) -> ActivityReader {
        Arc::new(|| Some(LiveActivity::Scene { progress: None }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use crate::music::frame_writer::{write_frames, FrameTarget, WriterEnd};

    /// A strip that answers at once and stops after a while.
    struct QuickStrip {
        sent: Mutex<Vec<Frame>>,
        stops_at: Instant,
    }

    impl FrameTarget for QuickStrip {
        async fn overall_brightness(&self) -> Option<u8> {
            (Instant::now() < self.stops_at).then_some(50)
        }

        async fn write_frame(&self, frame: &Frame) -> Result<Option<u8>, String> {
            self.sent.lock().unwrap().push(frame.clone());
            Ok(Some(50))
        }
    }

    #[tokio::test(start_paused = true)]
    async fn at_most_four_frames_per_second_are_sent() {
        for scene in LiveScene::ALL {
            let strip = QuickStrip { sent: Mutex::new(Vec::new()), stops_at: Instant::now() + Duration::from_secs(10) };
            let mut source = LiveSceneSource::new(scene, vec![[0, 100, 100, 0], [240, 100, 100, 0]], 1, 50);
            let end = write_frames(&strip, &mut source, || Duration::ZERO, |_| {}, |_| {}).await;
            assert_eq!(end, WriterEnd::Stopped);
            let sent = strip.sent.lock().unwrap().len();
            assert!((30..=41).contains(&sent), "{scene:?}: {sent} frames in 10 seconds");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn frames_follow_the_scene_and_are_still() {
        let colors = vec![[0, 100, 100, 0], [240, 100, 100, 0]];
        let mut source = LiveSceneSource::new(LiveScene::Waves, colors.clone(), 4, 50);
        let start = source.started_at;
        let frame = source.next_frame(start, start + Duration::from_millis(600)).unwrap();
        assert_eq!(frame.segments, live_frame(LiveScene::Waves, &colors, 4, 0.5, 50));
        assert_eq!(frame.motion, None);
        // Within the same quarter of a second, the frame stays the same
        assert_eq!(source.next_frame(start, start + Duration::from_millis(740)), Some(frame));
    }
}
