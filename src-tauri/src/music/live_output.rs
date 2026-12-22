use std::future::Future;
use std::sync::Arc;
use serde::Serialize;
use tokio::sync::{Mutex, MutexGuard};

use super::earlier_lights::{lit_view, restore_lights, StripAccess, StripWrite};
use super::frame::{Frame, LIVE_DESIGN_ID, LIVE_DESIGN_NAME};
use super::live_activity::{ActivityKind, ActivityReader, LiveActivity};
use crate::device::RawSegmentData;
use crate::scene_settings::{SceneOptions, SceneSettings};
use crate::scenes::SceneEffect;
use crate::segments::SegmentView;
use crate::strip_looks::{describe_output, ConditionKind, StripCondition, StripLook};

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputKind {
    /// Music, a light show or the light delay click. Stopping brings the earlier lights back.
    Music,
    /// A live or evolving scene. Stopping keeps the last frame.
    Scene,
}

/// Which scene of the app runs, by the key the interface knows it by, and what was chosen for it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunningScene {
    pub key: String,
    pub options: SceneOptions,
}

/// What an output shows, as the strip and the interface name it.
#[derive(Debug, Clone, PartialEq)]
pub struct OutputLabel {
    pub kind: OutputKind,
    /// The strip reports this id while the output runs, and after a scene stops.
    pub id: String,
    pub name: String,
    pub scene: Option<RunningScene>,
    /// What saving the running scene keeps.
    pub settings: Option<SceneSettings>,
    /// Whether the strip turns off when the scene ends by itself.
    pub turns_off_at_end: bool,
}

impl OutputLabel {
    pub fn music() -> Self {
        Self {
            kind: OutputKind::Music,
            id: LIVE_DESIGN_ID.to_string(),
            name: LIVE_DESIGN_NAME.to_string(),
            scene: None,
            settings: None,
            turns_off_at_end: false,
        }
    }

    /// Like music for everything else: it goes on in the tray, and stopping it brings the earlier
    /// lights back.
    pub fn play() -> Self {
        Self { name: "Play".to_string(), ..Self::music() }
    }

    /// Names the view of a frame after this output.
    pub fn label_view(&self, mut view: SegmentView) -> SegmentView {
        view.effect_id = Some(self.id.clone());
        view.effect_name = Some(self.name.clone());
        view.save_problem = Some(match self.kind {
            OutputKind::Music => "Music is playing".to_string(),
            OutputKind::Scene => "A scene of the app is running".to_string(),
        });
        view
    }
}

#[derive(Clone)]
struct RunningOutput {
    /// Frames of an output that has been replaced are refused.
    id: u64,
    earlier_lights: RawSegmentData,
    overall_brightness: u8,
    needs_turning_on: bool,
    label: OutputLabel,
    /// Set once the source of the frames exists.
    read_activity: Option<ActivityReader>,
    last_frame: Option<Frame>,
    /// Whether the strip did not take the last frame.
    is_failing: bool,
    /// The share of recent frames that the flash limiter changed.
    flash_limit_share: Arc<std::sync::Mutex<f32>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct LiveOutputStatus {
    pub running: bool,
    /// Why the last output stopped, if the user should know.
    pub message: String,
    /// Of the running output, or else of the last one.
    pub kind: Option<OutputKind>,
    /// Only while a scene of the app runs.
    pub scene: Option<RunningScene>,
}

/// What the interface is told: the status, and what the strip shows with it.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct LiveOutputReport {
    #[serde(flatten)]
    pub status: LiveOutputStatus,
    /// What runs, as music, a show and the click are all of the kind music.
    pub activity: Option<ActivityKind>,
    pub uses_microphone: bool,
    /// Only while something runs.
    pub look: Option<StripLook>,
    /// Set while the strip does not take the frames.
    pub condition: Option<StripCondition>,
    /// The share of the last five seconds of frames that the flash limiter changed.
    pub held_back_share: f32,
}

#[derive(Default)]
struct State {
    running: Option<RunningOutput>,
    last_id: u64,
    message: String,
    last_kind: Option<OutputKind>,
    /// The id and logged reason of the output that stopped last, for the writer task.
    stopped: Option<(u64, String)>,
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
            self.finish("Stopped, because the lights were changed.", "another look");
        }
        change_guard
    }

    /// Like `begin_change`, but brings the earlier lights of the music back first, as switching the
    /// strip off and on again would otherwise show its last frame. A live scene keeps it.
    pub async fn begin_power_change(&self, strip: &impl StripAccess) -> MutexGuard<'_, ()> {
        let change_guard = self.change_lock.lock().await;
        if self.status().running {
            self.end(strip, "Stopped, because the power was switched.", "the power was switched").await;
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

    /// Remembers the lights, or keeps the remembered ones when music is running. After a live
    /// scene, its last frame counts as the earlier lights.
    pub async fn start(&self, strip: &impl StripAccess, label: OutputLabel) -> Result<StartedOutput, String> {
        let _change_guard = self.change_lock.lock().await;
        let running = self.state.lock().unwrap().running.clone();
        let running = match running {
            Some(running) if running.label.kind == OutputKind::Music => RunningOutput {
                label,
                read_activity: None,
                flash_limit_share: Arc::new(std::sync::Mutex::new(0.0)),
                ..running
            },
            _ => {
                let earlier_lights = strip.read().await?;
                RunningOutput {
                    id: 0,
                    overall_brightness: lit_view(&earlier_lights).brightness.clamp(1, 100),
                    needs_turning_on: !earlier_lights.device.device_on,
                    earlier_lights,
                    label,
                    read_activity: None,
                    last_frame: None,
                    is_failing: false,
                    flash_limit_share: Arc::new(std::sync::Mutex::new(0.0)),
                }
            }
        };
        let segment_count = usize::from(running.earlier_lights.segment_count.unwrap_or(0));
        if segment_count == 0 {
            return Err("This strip has no segment support".to_string());
        }

        let mut state = self.state.lock().unwrap();
        if let Some(previous) = &state.running {
            state.stopped = Some((previous.id, "another look started".to_string()));
        }
        state.last_id += 1;
        state.message.clear();
        state.last_kind = Some(running.label.kind);
        let id = state.last_id;
        state.running = Some(RunningOutput { id, ..running.clone() });
        Ok(StartedOutput { id, segment_count, earlier_lights: running.earlier_lights.clone() })
    }

    /// Lets the output with this id say what it does.
    pub fn set_activity(&self, id: u64, read_activity: ActivityReader) {
        if let Some(running) = self.state.lock().unwrap().running.as_mut().filter(|running| running.id == id) {
            running.read_activity = Some(read_activity);
        }
    }

    /// Describes what runs at this moment.
    pub fn report(&self) -> LiveOutputReport {
        let status = self.status();
        let running = self.state.lock().unwrap().running.clone();
        // Reading locks the source's settings, so it must not happen under the lock of the state
        let activity = running.as_ref().and_then(|running| running.read_activity.as_ref()?());
        let look = running.as_ref().zip(activity.as_ref()).map(|(running, activity)| describe_output(&running.label, activity));
        let is_failing = running.as_ref().is_some_and(|running| running.is_failing);
        let held_back_share = running.as_ref()
            .map_or(0.0, |running| *running.flash_limit_share.lock().unwrap());
        LiveOutputReport {
            status,
            uses_microphone: activity.as_ref().is_some_and(LiveActivity::uses_microphone),
            activity: activity.map(|activity| activity.kind()),
            look,
            condition: is_failing.then(|| StripCondition::new(ConditionKind::Unreachable)),
            held_back_share,
        }
    }

    /// The shared share of recent frames that the flash limiter changed.
    pub fn flash_limit_share(&self, id: u64) -> Option<Arc<std::sync::Mutex<f32>>> {
        let state = self.state.lock().unwrap();
        state.running.as_ref().filter(|running| running.id == id).map(|running| running.flash_limit_share.clone())
    }

    /// What the strip shows of the running output, without asking the strip. The outer `None` means
    /// that nothing runs, and the inner one that no frame has been sent yet.
    pub fn shown_view(&self) -> Option<Option<SegmentView>> {
        let state = self.state.lock().unwrap();
        let running = state.running.as_ref()?;
        Some(running.last_frame.as_ref().map(|frame| running.label.label_view(frame.view(running.overall_brightness))))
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
        let label = self.state.lock().unwrap().running.as_ref().map(|running| running.label.clone());
        let design = match label {
            Some(label) => frame.design(overall_brightness)?.with_id(&label.id).with_name(&label.name),
            None => return Ok(None),
        };
        let written = strip.write(StripWrite::Effect(SceneEffect::Segment(design))).await;
        if let Some(running) = &mut self.state.lock().unwrap().running {
            running.is_failing = written.is_err();
            if written.is_ok() {
                running.last_frame = Some(frame.clone());
            }
        }
        written?;

        let needs_turning_on = self.state.lock().unwrap().running.as_ref().is_some_and(|running| running.needs_turning_on);
        if needs_turning_on {
            strip.write(StripWrite::On).await?;
            if let Some(running) = &mut self.state.lock().unwrap().running {
                running.needs_turning_on = false;
            }
        }
        Ok(Some(overall_brightness))
    }

    /// Stops the music and gives the lights back, or stops a scene and keeps its last frame.
    pub async fn stop(&self, strip: &impl StripAccess, reason: &str) {
        let _change_guard = self.change_lock.lock().await;
        self.end(strip, "", reason).await;
    }

    /// Stops a scene of the app and keeps its last frame, but leaves music playing.
    pub async fn stop_scene(&self, reason: &str) {
        let _change_guard = self.change_lock.lock().await;
        if self.running_kind() == Some(OutputKind::Scene) {
            self.finish("", reason);
        }
    }

    /// For a source that has ended: music gives the lights back, and a scene keeps its last frame or
    /// turns the strip off.
    pub async fn finish_source(&self, strip: &impl StripAccess, id: u64) {
        let _change_guard = self.change_lock.lock().await;
        if self.overall_brightness(id).is_none() {
            return;
        }
        let turns_off = self.state.lock().unwrap().running.as_ref().is_some_and(|running| running.label.turns_off_at_end);
        if !turns_off {
            let message = if self.running_kind() == Some(OutputKind::Scene) { "Finished." } else { "" };
            return self.end(strip, message, "the source ended").await;
        }
        match strip.write(StripWrite::Off).await {
            Ok(()) => self.finish("Finished, and the strip was turned off.", "the source ended"),
            Err(error) => self.finish(&format!("The strip could not be turned off at the end: {error}"), "the source ended"),
        }
    }

    /// What saving the running scene keeps, or `None` for music.
    pub fn running_settings(&self) -> Option<SceneSettings> {
        self.state.lock().unwrap().running.as_ref().and_then(|running| running.label.settings.clone())
    }

    fn running_kind(&self) -> Option<OutputKind> {
        self.state.lock().unwrap().running.as_ref().map(|running| running.label.kind)
    }

    /// Why the output with this id stopped, for logging.
    pub fn stop_reason(&self, id: u64) -> Option<String> {
        self.state.lock().unwrap().stopped.as_ref().filter(|(stopped_id, _)| *stopped_id == id).map(|(_, reason)| reason.clone())
    }

    /// Needs the change lock.
    async fn end(&self, strip: &impl StripAccess, message: &str, reason: &str) {
        match self.running_kind() {
            Some(OutputKind::Scene) => self.finish(message, reason),
            _ => self.restore(strip, message, reason).await,
        }
    }

    /// Stops this output without touching the strip.
    pub async fn give_up(&self, id: u64, message: &str) {
        let _change_guard = self.change_lock.lock().await;
        if self.overall_brightness(id).is_some() {
            self.finish(message, "the strip was lost");
        }
    }

    pub fn status(&self) -> LiveOutputStatus {
        let state = self.state.lock().unwrap();
        LiveOutputStatus {
            running: state.running.is_some(),
            message: state.message.clone(),
            kind: state.running.as_ref().map(|running| running.label.kind).or(state.last_kind),
            scene: state.running.as_ref().and_then(|running| running.label.scene.clone()),
        }
    }

    /// Needs the change lock. The output counts as running until the lights are back.
    fn restore<'output>(
        &'output self,
        strip: &'output impl StripAccess,
        message: &'output str,
        stop_reason: &'output str,
    ) -> impl Future<Output = ()> + Send + 'output {
        async move {
            let running = self.state.lock().unwrap().running.clone();
            let Some(running) = running else { return };
            match restore_lights(strip, running.earlier_lights, running.overall_brightness).await {
                Ok(()) => self.finish(message, stop_reason),
                Err(reason) => self.finish(&format!("Your earlier lights could not be fully restored: {reason}."), stop_reason),
            }
        }
    }

    fn finish(&self, message: &str, reason: &str) {
        let mut state = self.state.lock().unwrap();
        if let Some(running) = &state.running {
            state.stopped = Some((running.id, reason.to_string()));
        }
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
        let started = output.start(&strip, OutputLabel::music()).await.unwrap();
        assert_eq!(started.segment_count, 50);
        assert_eq!(output.write_frame(&strip, started.id, &red_frame()).await, Ok(Some(60)));
        assert!(output.status().running);
        (strip, output, started.id, earlier)
    }

    #[tokio::test]
    async fn stop_gives_the_lights_back() {
        let (strip, output, id, earlier) = playing(true).await;
        output.stop(&strip, "Stop").await;
        assert_eq!(build_segment_view(&strip.raw()), build_segment_view(&earlier));
        assert_eq!(output.status(), LiveOutputStatus { running: false, message: String::new(), kind: Some(OutputKind::Music), scene: None });
        assert_eq!(output.write_frame(&strip, id, &red_frame()).await, Ok(None));
    }

    #[tokio::test]
    async fn a_strip_that_was_off_turns_on_after_the_first_frame_and_off_again_at_the_end() {
        let (strip, output, _, _) = playing(false).await;
        assert!(matches!(strip.writes.lock().unwrap()[..], [StripWrite::Effect(_), StripWrite::On]));
        output.stop(&strip, "Stop").await;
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
        output.stop(&strip, "Stop").await;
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
        output.stop(&strip, "Stop").await;
        assert_eq!(build_segment_view(&strip.raw()).brightness, 25);
        assert!(output.begin_dimming(40).await.is_some(), "without music the strip itself is dimmed");
    }

    #[tokio::test]
    async fn a_new_output_keeps_the_first_earlier_lights() {
        let (strip, output, first_id, earlier) = playing(true).await;
        let second = output.start(&strip, OutputLabel::music()).await.unwrap();
        assert_eq!(output.write_frame(&strip, first_id, &red_frame()).await, Ok(None));
        assert_eq!(output.write_frame(&strip, second.id, &red_frame()).await, Ok(Some(60)));
        output.stop(&strip, "Stop").await;
        assert_eq!(build_segment_view(&strip.raw()), build_segment_view(&earlier));
    }

    #[tokio::test]
    async fn a_design_of_a_strip_that_was_off_keeps_its_own_brightness() {
        let design = crate::segments::build_design(vec![[0, 100, 100, 0]; 50], 40, tapo::requests::SegmentEffectType::None).unwrap();
        let earlier = strip_data(false, 0, serde_json::to_value(design).unwrap(), Value::Null);
        let strip = FakeStrip::new(earlier.clone());
        let output = LiveOutput::default();
        let started = output.start(&strip, OutputLabel::music()).await.unwrap();
        assert_eq!(output.write_frame(&strip, started.id, &red_frame()).await, Ok(Some(40)));
        output.stop(&strip, "Stop").await;
        assert_eq!(lit_view(&strip.raw()), lit_view(&earlier));
        assert!(!strip.raw().device.device_on);
    }

    #[tokio::test]
    async fn each_way_of_stopping_records_why_for_the_log() {
        let (strip, output, id, _) = playing(true).await;
        output.stop(&strip, "Stop").await;
        assert_eq!(output.stop_reason(id).as_deref(), Some("Stop"));

        let (_strip, output, id) = showing_a_live_scene().await;
        drop(output.begin_change().await);
        assert_eq!(output.stop_reason(id).as_deref(), Some("another look"));

        let (_strip, output, id) = showing_a_live_scene().await;
        output.stop_scene("the window was closing").await;
        assert_eq!(output.stop_reason(id).as_deref(), Some("the window was closing"));

        let (strip, output, id, _) = playing(true).await;
        let next = output.start(&strip, OutputLabel::music()).await.unwrap();
        assert_eq!(output.stop_reason(id).as_deref(), Some("another look started"));
        assert_eq!(output.stop_reason(next.id), None);
    }

    #[tokio::test]
    async fn giving_up_leaves_the_strip_alone() {
        let (strip, output, id, _) = playing(true).await;
        let write_count = strip.writes.lock().unwrap().len();
        output.give_up(id, "lost").await;
        assert_eq!(output.status(), LiveOutputStatus { running: false, message: "lost".to_string(), kind: Some(OutputKind::Music), scene: None });
        assert_eq!(strip.writes.lock().unwrap().len(), write_count);
    }

    fn live_scene_label() -> OutputLabel {
        OutputLabel {
            kind: OutputKind::Scene,
            id: "TapoController_LiveWaves".to_string(),
            name: "Waves".to_string(),
            scene: Some(RunningScene {
                key: "live:waves".to_string(),
                options: SceneOptions { colors: Some("deep_ocean".to_string()), ..SceneOptions::default() },
            }),
            settings: Some(SceneSettings::Live { scene: "live:waves".to_string(), colors: vec![[240, 100, 70, 0]] }),
            turns_off_at_end: false,
        }
    }

    fn blue_frame() -> Frame {
        Frame::still(vec![[240, 100, 70, 0]; 50])
    }

    /// A white strip that shows one frame of a live scene.
    async fn showing_a_live_scene() -> (FakeStrip, LiveOutput, u64) {
        let strip = FakeStrip::new(strip_data(true, 2700, Value::Null, Value::Null));
        let output = LiveOutput::default();
        let started = output.start(&strip, live_scene_label()).await.unwrap();
        assert_eq!(output.write_frame(&strip, started.id, &blue_frame()).await, Ok(Some(60)));
        (strip, output, started.id)
    }

    /// The strip still shows the last frame, as a still design that can be painted.
    fn assert_keeps_the_last_frame(strip: &FakeStrip, write_count: usize) {
        assert_eq!(strip.writes.lock().unwrap().len(), write_count, "nothing more was sent");
        let view = build_segment_view(&strip.raw());
        assert_eq!((view.effect_id.as_deref(), view.effect_name.as_deref()), (Some("TapoController_LiveWaves"), Some("Waves")));
        assert_eq!(view.design.unwrap()[0], crate::segments::SegmentColor::Color { hue: 240, saturation: 100, brightness: 70 });
        assert!(!view.animated);
    }

    #[tokio::test]
    async fn a_live_scene_is_named_and_reported_while_it_runs() {
        let (strip, output, _) = showing_a_live_scene().await;
        let status = output.status();
        assert_eq!((status.running, status.kind), (true, Some(OutputKind::Scene)));
        assert_eq!(status.scene.unwrap().options.colors.as_deref(), Some("deep_ocean"));
        let view = live_scene_label().label_view(blue_frame().view(60));
        assert_eq!(view.effect_name.as_deref(), Some("Waves"));
        assert_eq!(view.save_problem.as_deref(), Some("A scene of the app is running"));
        assert_keeps_the_last_frame(&strip, 1);
    }

    #[tokio::test]
    async fn the_report_says_what_runs_and_the_last_frame_is_known_without_asking_the_strip() {
        use crate::music::music_styles::MusicStyle;
        use crate::music::sound_input::SoundSource;
        let (strip, output, first_id, _) = playing(true).await;
        assert_eq!(output.report().activity, None, "the source has not said what it does yet");
        let music = LiveActivity::Music { style: MusicStyle::Level, colors: vec![[0, 100, 100, 0]], source: SoundSource::ThisComputer, rules: None };
        output.set_activity(first_id, std::sync::Arc::new(move || Some(music.clone())));
        let report = output.report();
        assert_eq!((report.activity, report.look.unwrap().name.as_str()), (Some(ActivityKind::Music), "Music: Level"));
        assert!(!report.uses_microphone);
        let room = LiveActivity::Music { style: MusicStyle::Level, colors: vec![[0, 100, 100, 0]], source: SoundSource::Room { microphone_id: None }, rules: None };
        output.set_activity(first_id, std::sync::Arc::new(move || Some(room.clone())));
        assert!(output.report().uses_microphone);
        assert_eq!(output.shown_view().unwrap().unwrap().segments[0], build_segment_view(&strip.raw()).segments[0]);
        output.begin_dimming(25).await;
        assert_eq!(output.shown_view().unwrap().unwrap().brightness, 25, "the slider must not jump back");

        // An output that was replaced can no longer say what runs
        let second = output.start(&strip, OutputLabel::music()).await.unwrap();
        assert_eq!(output.report().look, None);
        output.set_activity(first_id, std::sync::Arc::new(|| Some(LiveActivity::LightDelayTest)));
        assert_eq!(output.report().activity, None);
        output.set_activity(second.id, std::sync::Arc::new(|| Some(LiveActivity::LightDelayTest)));
        assert_eq!(output.report().activity, Some(ActivityKind::LightDelayTest));

        output.stop(&strip, "Stop").await;
        assert_eq!((output.report().look, output.shown_view()), (None, None));
    }

    /// A strip that has been unplugged.
    struct LostStrip;

    impl StripAccess for LostStrip {
        async fn read(&self) -> Result<RawSegmentData, String> {
            Err("unreachable".to_string())
        }

        async fn write(&self, _write: StripWrite) -> Result<(), String> {
            Err("unreachable".to_string())
        }
    }

    #[tokio::test]
    async fn a_strip_that_takes_no_frames_is_reported_until_it_takes_one_again() {
        let (strip, output, id, _) = playing(true).await;
        assert_eq!(output.report().condition, None);
        assert!(output.write_frame(&LostStrip, id, &blue_frame()).await.is_err());
        assert_eq!(output.report().condition.unwrap().kind, ConditionKind::Unreachable);
        output.write_frame(&strip, id, &red_frame()).await.unwrap();
        assert_eq!(output.report().condition, None);
    }

    #[tokio::test]
    async fn every_way_of_stopping_a_live_scene_keeps_its_last_frame() {
        type Stop = for<'test> fn(&'test FakeStrip, &'test LiveOutput) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + 'test>>;
        let stops: [(&str, Stop); 4] = [
            ("stop", |strip, output| Box::pin(output.stop(strip, "Stop"))),
            ("stop only a scene", |_, output| Box::pin(output.stop_scene("Stop"))),
            ("power", |strip, output| Box::pin(async move { drop(output.begin_power_change(strip).await) })),
            ("other change", |_, output| Box::pin(async move { drop(output.begin_change().await) })),
        ];
        for (name, stop) in stops {
            let (strip, output, id) = showing_a_live_scene().await;
            stop(&strip, &output).await;
            assert!(!output.status().running, "{name}");
            assert_eq!(output.status().kind, Some(OutputKind::Scene), "{name}");
            assert_keeps_the_last_frame(&strip, 1);
            assert_eq!(output.write_frame(&strip, id, &red_frame()).await, Ok(None), "{name}");
        }
        let (strip, output, id) = showing_a_live_scene().await;
        output.give_up(id, "lost").await;
        assert_keeps_the_last_frame(&strip, 1);
    }

    #[tokio::test]
    async fn stopping_live_scenes_leaves_music_playing() {
        let (strip, output, id, _) = playing(true).await;
        output.stop_scene("Stop").await;
        assert!(output.status().running);
        assert_eq!(output.write_frame(&strip, id, &red_frame()).await, Ok(Some(60)));
    }

    #[tokio::test]
    async fn one_output_per_strip_and_music_after_a_live_scene_gives_back_its_last_frame() {
        // Music, then a live scene: the music's frames are refused
        let (strip, output, music_id, _) = playing(true).await;
        let live = output.start(&strip, live_scene_label()).await.unwrap();
        assert_eq!(output.write_frame(&strip, music_id, &red_frame()).await, Ok(None));
        assert_eq!(output.write_frame(&strip, live.id, &blue_frame()).await, Ok(Some(60)));
        assert_eq!(output.status().kind, Some(OutputKind::Scene));

        // Then music again: stopping it brings back the live scene's last frame, not the white
        let music = output.start(&strip, OutputLabel::music()).await.unwrap();
        assert_eq!(output.write_frame(&strip, live.id, &blue_frame()).await, Ok(None));
        assert_eq!(output.write_frame(&strip, music.id, &red_frame()).await, Ok(Some(60)));
        let write_count = strip.writes.lock().unwrap().len();
        output.stop(&strip, "Stop").await;
        let view = build_segment_view(&strip.raw());
        assert_eq!(view.effect_name.as_deref(), Some("Waves"));
        assert!(strip.writes.lock().unwrap().len() > write_count);

        // A live scene that replaces another one
        let first = output.start(&strip, live_scene_label()).await.unwrap();
        let second = output.start(&strip, live_scene_label()).await.unwrap();
        assert_eq!(output.write_frame(&strip, first.id, &blue_frame()).await, Ok(None));
        assert_eq!(output.write_frame(&strip, second.id, &blue_frame()).await, Ok(Some(60)));
    }

    #[tokio::test]
    async fn a_scene_that_ends_keeps_its_last_frame_or_turns_the_strip_off() {
        let (strip, output, id) = showing_a_live_scene().await;
        output.finish_source(&strip, id).await;
        assert_eq!((output.status().running, output.status().message.as_str()), (false, "Finished."));
        assert_keeps_the_last_frame(&strip, 1);

        let strip = FakeStrip::new(strip_data(true, 2700, Value::Null, Value::Null));
        let output = LiveOutput::default();
        let started = output.start(&strip, OutputLabel { turns_off_at_end: true, ..live_scene_label() }).await.unwrap();
        output.write_frame(&strip, started.id, &blue_frame()).await.unwrap();
        output.finish_source(&strip, started.id).await;
        assert!(!output.status().running);
        assert!(matches!(strip.writes.lock().unwrap()[..], [StripWrite::Effect(_), StripWrite::Off]));
        assert!(!strip.raw().device.device_on);
        // Switched on again, the strip shows the last step
        assert_eq!(lit_view(&strip.raw()).effect_name.as_deref(), Some("Waves"));

        // An ended source of an output that was replaced meanwhile changes nothing
        output.finish_source(&strip, started.id).await;
        assert_eq!(strip.writes.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn the_running_scene_can_be_saved_but_music_cannot() {
        let (_, output, _) = showing_a_live_scene().await;
        assert!(matches!(output.running_settings(), Some(SceneSettings::Live { .. })));
        let (_, output, _, _) = playing(true).await;
        assert_eq!(output.running_settings(), None);
    }

    #[tokio::test]
    async fn the_brightness_slider_dims_a_live_scene_that_keeps_running() {
        let (strip, output, id) = showing_a_live_scene().await;
        assert!(output.begin_dimming(30).await.is_none());
        assert!(output.status().running);
        assert_eq!(output.write_frame(&strip, id, &blue_frame()).await, Ok(Some(30)));
    }
}
