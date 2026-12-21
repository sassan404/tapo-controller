use std::future::Future;
use std::time::Duration;
use tokio::time::{sleep, Instant};

use super::flash_limit::FlashLimiter;
use super::frame::Frame;

/// How often a source is asked again while its frame stays the same.
const IDLE_INTERVAL: Duration = Duration::from_millis(10);
const RETRY_INTERVAL: Duration = Duration::from_secs(1);
/// How long writes may fail before the strip counts as lost.
const LOST_AFTER: Duration = Duration::from_secs(30);

pub trait FrameSource: Send {
    /// Returns the colors for the moment `until`, or `None` at the end. The last frame was for the
    /// moment `from`, so a short flash since then belongs in this one.
    fn next_frame(&mut self, from: Instant, until: Instant) -> Option<Frame>;
}

/// The strip as one output sees it.
pub trait FrameTarget: Sync {
    /// Returns `None` when the output no longer runs.
    fn overall_brightness(&self) -> impl Future<Output = Option<u8>> + Send;
    /// Returns the overall brightness that was sent, or `None` when the output no longer runs.
    fn write_frame(&self, frame: &Frame) -> impl Future<Output = Result<Option<u8>, String>> + Send;
}

#[derive(Debug, PartialEq)]
pub enum WriterEnd {
    /// The source has no more frames.
    Finished,
    /// Something else stopped the output.
    Stopped,
    Lost(String),
}

pub enum WriteReport<'frame> {
    Sent { frame: &'frame Frame, overall_brightness: u8 },
    Failed,
}

/// Sends the newest frame whenever the strip has taken the last one, so nothing ever waits in line.
pub async fn write_frames(
    target: &impl FrameTarget,
    source: &mut impl FrameSource,
    light_delay: impl Fn() -> Duration + Send,
    mut on_flash_limit: impl FnMut(f32),
    mut report: impl FnMut(WriteReport) + Send,
) -> WriterEnd {
    let mut limiter = FlashLimiter::default();
    let mut last_sent: Option<(Frame, u8)> = None;
    let mut shown_until = Instant::now() + light_delay();
    let mut failing_since: Option<Instant> = None;

    loop {
        let Some(wanted_brightness) = target.overall_brightness().await else {
            return WriterEnd::Stopped;
        };
        let started_at = Instant::now();
        let appears_at = started_at + light_delay();
        let Some(mut frame) = source.next_frame(shown_until.min(appears_at), appears_at) else {
            return WriterEnd::Finished;
        };
        limiter.limit(&mut frame.segments, started_at);
        on_flash_limit(limiter.held_back_share());

        let is_shown = last_sent.as_ref()
            .is_some_and(|(sent_frame, brightness)| *sent_frame == frame && *brightness == wanted_brightness);
        if is_shown {
            shown_until = appears_at;
            sleep(IDLE_INTERVAL).await;
            continue;
        }

        match target.write_frame(&frame).await {
            Ok(Some(overall_brightness)) => {
                report(WriteReport::Sent { frame: &frame, overall_brightness });
                last_sent = Some((frame, overall_brightness));
                shown_until = appears_at;
                failing_since = None;
            }
            Ok(None) => return WriterEnd::Stopped,
            Err(error) => {
                report(WriteReport::Failed);
                // Unknown, as the strip may have taken a frame without answering
                last_sent = None;
                let first_failure = *failing_since.get_or_insert(started_at);
                if first_failure.elapsed() >= LOST_AFTER {
                    return WriterEnd::Lost(error);
                }
                sleep(RETRY_INTERVAL).await;
                // Flashes from before the pause are over
                shown_until = Instant::now() + light_delay();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use crate::music::frame::keep_short_flashes;
    use crate::segments::SegmentState;

    const REPLY_TIME: Duration = Duration::from_millis(200);
    const LIGHT_DELAY: Duration = Duration::from_millis(100);

    /// A strip that takes 200 milliseconds per frame and remembers when each frame was sent.
    struct SlowStrip {
        sent: Mutex<Vec<(Instant, Frame)>>,
        failing: bool,
        stops_after: usize,
    }

    impl SlowStrip {
        fn new() -> Self {
            Self { sent: Mutex::new(Vec::new()), failing: false, stops_after: usize::MAX }
        }
    }

    impl FrameTarget for SlowStrip {
        async fn overall_brightness(&self) -> Option<u8> {
            (self.sent.lock().unwrap().len() < self.stops_after).then_some(50)
        }

        async fn write_frame(&self, frame: &Frame) -> Result<Option<u8>, String> {
            let started_at = Instant::now();
            sleep(REPLY_TIME).await;
            if self.failing {
                return Err("unreachable".to_string());
            }
            self.sent.lock().unwrap().push((started_at, frame.clone()));
            Ok(Some(50))
        }
    }

    /// Calls a function of time for every frame, until a moment.
    struct TimedSource<Colors: Fn(Instant) -> Vec<SegmentState> + Send> {
        colors_at: Colors,
        ends_at: Instant,
    }

    impl<Colors: Fn(Instant) -> Vec<SegmentState> + Send> FrameSource for TimedSource<Colors> {
        fn next_frame(&mut self, from: Instant, until: Instant) -> Option<Frame> {
            (until < self.ends_at).then(|| Frame::still(keep_short_flashes(from, until, &self.colors_at)))
        }
    }

    async fn run(strip: &SlowStrip, seconds: u64, colors_at: impl Fn(Instant) -> Vec<SegmentState> + Send) -> (Instant, WriterEnd) {
        let start = Instant::now();
        let mut source = TimedSource { colors_at, ends_at: start + Duration::from_secs(seconds) };
        (start, write_frames(strip, &mut source, || LIGHT_DELAY, |_| {}, |_| {}).await)
    }

    /// The hue tells the moment, in steps of 10 milliseconds.
    fn moment_as_hue(start: Instant) -> impl Fn(Instant) -> Vec<SegmentState> + Send {
        move |moment| vec![[((moment - start).as_millis() / 10 % 360) as u16, 100, 50, 0]; 50]
    }

    #[tokio::test(start_paused = true)]
    async fn a_slow_strip_gets_only_the_newest_frame_one_at_a_time() {
        let strip = SlowStrip::new();
        let (start, end) = run(&strip, 3, moment_as_hue(Instant::now())).await;
        assert_eq!(end, WriterEnd::Finished);
        let sent = strip.sent.lock().unwrap();
        assert!((13..=15).contains(&sent.len()), "{} frames in 3 seconds", sent.len());
        for pair in sent.windows(2) {
            assert!(pair[1].0 - pair[0].0 >= REPLY_TIME, "a frame was sent before the last one was taken");
        }
        for (sent_at, frame) in sent.iter() {
            let shown_at = *sent_at + LIGHT_DELAY - start;
            assert_eq!(u128::from(frame.segments[0][0]), shown_at.as_millis() / 10 % 360);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn identical_frames_are_sent_once() {
        let strip = SlowStrip::new();
        run(&strip, 3, |_| vec![[0, 100, 50, 0]; 50]).await;
        assert_eq!(strip.sent.lock().unwrap().len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_flash_shorter_than_a_frame_is_shown() {
        let strip = SlowStrip::new();
        let start = Instant::now();
        let flash = start + Duration::from_millis(1030)..start + Duration::from_millis(1070);
        run(&strip, 3, move |moment| vec![[0, 100, if flash.contains(&moment) { 100 } else { 10 }, 0]; 50]).await;
        let bright_frames = strip.sent.lock().unwrap().iter().filter(|(_, frame)| frame.segments[0][2] == 100).count();
        assert_eq!(bright_frames, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_lost_strip_ends_the_output_after_a_while() {
        let strip = SlowStrip { failing: true, ..SlowStrip::new() };
        let (start, end) = run(&strip, 3600, moment_as_hue(Instant::now())).await;
        assert_eq!(end, WriterEnd::Lost("unreachable".to_string()));
        assert!((LOST_AFTER..LOST_AFTER + Duration::from_secs(2)).contains(&(Instant::now() - start)));
    }

    #[tokio::test(start_paused = true)]
    async fn an_output_stopped_elsewhere_ends_the_writer() {
        let strip = SlowStrip { stops_after: 3, ..SlowStrip::new() };
        let (_, end) = run(&strip, 3600, moment_as_hue(Instant::now())).await;
        assert_eq!(end, WriterEnd::Stopped);
        assert_eq!(strip.sent.lock().unwrap().len(), 3);
    }
}
