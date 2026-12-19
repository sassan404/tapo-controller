use std::future::Future;
use serde::Serialize;
use tokio::sync::{Mutex, MutexGuard};

use super::earlier_lights::{lit_view, restore_lights, StripAccess, StripWrite};
use super::frame::Frame;
use crate::device::RawSegmentData;
use crate::scenes::SceneEffect;

#[derive(Clone)]
struct RunningOutput {
    /// Frames of an output that has been replaced are refused.
    id: u64,
    earlier_lights: RawSegmentData,
    overall_brightness: u8,
    needs_turning_on: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct LiveOutputStatus {
    pub running: bool,
    /// Why the last output stopped, if the user should know.
    pub message: String,
}

#[derive(Default)]
struct State {
    running: Option<RunningOutput>,
    last_id: u64,
    message: String,
}

pub struct StartedOutput {
    pub id: u64,
    pub segment_count: usize,
    pub earlier_lights: RawSegmentData,
}

/// Decides who may change one strip: the music, which writes many frames, or anything else, which
/// stops the music.
#[derive(Default)]
pub struct LiveOutput {
    /// Held by everything that changes the strip, from its first read to its last write.
    /// Locking it twice in one task never returns.
    change_lock: Mutex<()>,
    state: std::sync::Mutex<State>,
}

impl LiveOutput {
    /// For a change that wins over the music. It starts from the last frame.
    pub async fn begin_change(&self) -> MutexGuard<'_, ()> {
        let change_guard = self.change_lock.lock().await;
        if self.status().running {
            self.finish("Stopped, because the lights were changed.");
        }
        change_guard
    }

    /// Like `begin_change`, but brings the earlier lights back first, as switching the strip off
    /// and on again would otherwise show the last frame of the music.
    pub async fn begin_power_change(&self, strip: &impl StripAccess) -> MutexGuard<'_, ()> {
        let change_guard = self.change_lock.lock().await;
        if self.status().running {
            self.restore(strip, "Stopped, because the power was switched.").await;
        }
        change_guard
    }

    /// For a change of the brightness, which the music takes over.
    /// Returns `None` if it did, and otherwise the lock for changing the strip.
    pub async fn begin_dimming(&self, overall_brightness: u8) -> Option<MutexGuard<'_, ()>> {
        let change_guard = self.change_lock.lock().await;
        match &mut self.state.lock().unwrap().running {
            Some(running) => {
                running.overall_brightness = overall_brightness;
                None
            }
            None => Some(change_guard),
        }
    }

    /// Remembers the lights, or keeps the remembered ones when another output is running.
    pub async fn start(&self, strip: &impl StripAccess) -> Result<StartedOutput, String> {
        let _change_guard = self.change_lock.lock().await;
        let running = self.state.lock().unwrap().running.clone();
        let running = match running {
            Some(running) => running,
            None => {
                let earlier_lights = strip.read().await?;
                RunningOutput {
                    id: 0,
                    overall_brightness: lit_view(&earlier_lights).brightness.clamp(1, 100),
                    needs_turning_on: !earlier_lights.device.device_on,
                    earlier_lights,
                }
            }
        };
        let segment_count = usize::from(running.earlier_lights.segment_count.unwrap_or(0));
        if segment_count == 0 {
            return Err("This strip has no segment support".to_string());
        }

        let mut state = self.state.lock().unwrap();
        state.last_id += 1;
        state.message.clear();
        let id = state.last_id;
        state.running = Some(RunningOutput { id, ..running.clone() });
        Ok(StartedOutput { id, segment_count, earlier_lights: running.earlier_lights.clone() })
    }

    /// Returns the overall brightness of the running output.
    pub fn running_brightness(&self) -> Option<u8> {
        self.state.lock().unwrap().running.as_ref().map(|running| running.overall_brightness)
    }

    /// Returns `None` when this output no longer runs.
    pub fn overall_brightness(&self, id: u64) -> Option<u8> {
        let state = self.state.lock().unwrap();
        state.running.as_ref().filter(|running| running.id == id).map(|running| running.overall_brightness)
    }

    /// Returns the overall brightness that was sent, or `None` when this output no longer runs.
    pub async fn write_frame(&self, strip: &impl StripAccess, id: u64, frame: &Frame) -> Result<Option<u8>, String> {
        let _change_guard = self.change_lock.lock().await;
        let Some(overall_brightness) = self.overall_brightness(id) else {
            return Ok(None);
        };
        strip.write(StripWrite::Effect(SceneEffect::Segment(frame.design(overall_brightness)?))).await?;

        let needs_turning_on = self.state.lock().unwrap().running.as_ref().is_some_and(|running| running.needs_turning_on);
        if needs_turning_on {
            strip.write(StripWrite::On).await?;
            if let Some(running) = &mut self.state.lock().unwrap().running {
                running.needs_turning_on = false;
            }
        }
        Ok(Some(overall_brightness))
    }

    /// Stops the music and gives the lights back.
    pub async fn stop(&self, strip: &impl StripAccess) {
        let _change_guard = self.change_lock.lock().await;
        self.restore(strip, "").await;
    }

    /// Stops this output without touching the strip.
    pub async fn give_up(&self, id: u64, message: &str) {
        let _change_guard = self.change_lock.lock().await;
        if self.overall_brightness(id).is_some() {
            self.finish(message);
        }
    }

    pub fn status(&self) -> LiveOutputStatus {
        let state = self.state.lock().unwrap();
        LiveOutputStatus { running: state.running.is_some(), message: state.message.clone() }
    }

    /// Needs the change lock. The output counts as running until the lights are back.
    fn restore<'output>(
        &'output self,
        strip: &'output impl StripAccess,
        message: &'output str,
    ) -> impl Future<Output = ()> + Send + 'output {
        async move {
            let running = self.state.lock().unwrap().running.clone();
            let Some(running) = running else { return };
            match restore_lights(strip, running.earlier_lights, running.overall_brightness).await {
                Ok(()) => self.finish(message),
                Err(reason) => self.finish(&format!("Your earlier lights could not be fully restored: {reason}.")),
            }
        }
    }

    fn finish(&self, message: &str) {
        let mut state = self.state.lock().unwrap();
        state.running = None;
        state.message = message.to_string();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use crate::music::fake_strip::{strip_data, FakeStrip};
    use crate::segments::build_segment_view;

    fn red_frame() -> Frame {
        Frame::still(vec![[0, 100, 100, 0]; 50])
    }

    /// A white strip at brightness 60 that plays one frame.
    async fn playing(device_on: bool) -> (FakeStrip, LiveOutput, u64, RawSegmentData) {
        let earlier = strip_data(device_on, 2700, Value::Null, Value::Null);
        let strip = FakeStrip::new(earlier.clone());
        let output = LiveOutput::default();
        let started = output.start(&strip).await.unwrap();
        assert_eq!(started.segment_count, 50);
        assert_eq!(output.write_frame(&strip, started.id, &red_frame()).await, Ok(Some(60)));
        assert!(output.status().running);
        (strip, output, started.id, earlier)
    }

    #[tokio::test]
    async fn stop_gives_the_lights_back() {
        let (strip, output, id, earlier) = playing(true).await;
        output.stop(&strip).await;
        assert_eq!(build_segment_view(&strip.raw()), build_segment_view(&earlier));
        assert_eq!(output.status(), LiveOutputStatus { running: false, message: String::new() });
        assert_eq!(output.write_frame(&strip, id, &red_frame()).await, Ok(None));
    }

    #[tokio::test]
    async fn a_strip_that_was_off_turns_on_after_the_first_frame_and_off_again_at_the_end() {
        let (strip, output, _, _) = playing(false).await;
        assert!(matches!(strip.writes.lock().unwrap()[..], [StripWrite::Effect(_), StripWrite::On]));
        output.stop(&strip).await;
        assert!(!strip.raw().device.device_on);
    }

    #[tokio::test]
    async fn other_changes_stop_the_music_without_restoring() {
        let (strip, output, id, _) = playing(true).await;
        let write_count = strip.writes.lock().unwrap().len();
        drop(output.begin_change().await);
        assert_eq!(output.status().message, "Stopped, because the lights were changed.");
        assert!(!output.status().running);
        assert_eq!(strip.writes.lock().unwrap().len(), write_count);
        assert_eq!(output.write_frame(&strip, id, &red_frame()).await, Ok(None));
        // Stopping afterwards must not bring the earlier lights back over the change
        output.stop(&strip).await;
        assert_eq!(strip.writes.lock().unwrap().len(), write_count);
    }

    #[tokio::test]
    async fn switching_the_power_restores_first_and_stops_the_music() {
        let (strip, output, _, earlier) = playing(true).await;
        drop(output.begin_power_change(&strip).await);
        assert_eq!(build_segment_view(&strip.raw()), build_segment_view(&earlier));
        assert_eq!(output.status().message, "Stopped, because the power was switched.");
    }

    #[tokio::test]
    async fn the_brightness_slider_dims_the_music_and_the_restored_lights() {
        let (strip, output, id, _) = playing(true).await;
        assert!(output.begin_dimming(25).await.is_none());
        assert!(output.status().running);
        assert_eq!(output.write_frame(&strip, id, &red_frame()).await, Ok(Some(25)));
        output.stop(&strip).await;
        assert_eq!(build_segment_view(&strip.raw()).brightness, 25);
        assert!(output.begin_dimming(40).await.is_some(), "without music the strip itself is dimmed");
    }

    #[tokio::test]
    async fn a_new_output_keeps_the_first_earlier_lights() {
        let (strip, output, first_id, earlier) = playing(true).await;
        let second = output.start(&strip).await.unwrap();
        assert_eq!(output.write_frame(&strip, first_id, &red_frame()).await, Ok(None));
        assert_eq!(output.write_frame(&strip, second.id, &red_frame()).await, Ok(Some(60)));
        output.stop(&strip).await;
        assert_eq!(build_segment_view(&strip.raw()), build_segment_view(&earlier));
    }

    #[tokio::test]
    async fn a_design_of_a_strip_that_was_off_keeps_its_own_brightness() {
        let design = crate::segments::build_design(vec![[0, 100, 100, 0]; 50], 40, tapo::requests::SegmentEffectType::None).unwrap();
        let earlier = strip_data(false, 0, serde_json::to_value(design).unwrap(), Value::Null);
        let strip = FakeStrip::new(earlier.clone());
        let output = LiveOutput::default();
        let started = output.start(&strip).await.unwrap();
        assert_eq!(output.write_frame(&strip, started.id, &red_frame()).await, Ok(Some(40)));
        output.stop(&strip).await;
        assert_eq!(lit_view(&strip.raw()), lit_view(&earlier));
        assert!(!strip.raw().device.device_on);
    }

    #[tokio::test]
    async fn giving_up_leaves_the_strip_alone() {
        let (strip, output, id, _) = playing(true).await;
        let write_count = strip.writes.lock().unwrap().len();
        output.give_up(id, "lost").await;
        assert_eq!(output.status(), LiveOutputStatus { running: false, message: "lost".to_string() });
        assert_eq!(strip.writes.lock().unwrap().len(), write_count);
    }
}
