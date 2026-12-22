//! What an output does at this moment and with which settings, for the description of the strip.
use std::sync::Arc;
use serde::Serialize;

use super::frame_writer::FrameSource;
use super::music_styles::MusicStyle;
use super::sound_input::SoundSource;
use crate::evolving_scenes::evolution::EvolutionProgress;
use crate::play::play_source::PlayMode;
use crate::segments::SegmentState;

#[derive(Debug, Clone, PartialEq)]
pub enum LiveActivity {
    /// The output's label has the scene's settings. Only an evolving scene has a progress.
    Scene { progress: Option<EvolutionProgress> },
    Music { style: MusicStyle, colors: Vec<SegmentState>, source: SoundSource, rules: Option<usize> },
    Show { title: String, colors: Vec<SegmentState>, seconds: f64, length_seconds: f64, paused: bool },
    /// Colors that blink, blend or are played by hand, without music.
    Play { mode: PlayMode, colors: Vec<SegmentState> },
    /// The click that lines up the light delay.
    LightDelayTest,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityKind {
    Scene,
    Music,
    Show,
    Play,
    LightDelayTest,
}

impl LiveActivity {
    pub fn uses_microphone(&self) -> bool {
        matches!(self, LiveActivity::Music { source: SoundSource::Room { .. }, .. })
    }

    pub fn kind(&self) -> ActivityKind {
        match self {
            LiveActivity::Scene { .. } => ActivityKind::Scene,
            LiveActivity::Music { .. } => ActivityKind::Music,
            LiveActivity::Show { .. } => ActivityKind::Show,
            LiveActivity::Play { .. } => ActivityKind::Play,
            LiveActivity::LightDelayTest => ActivityKind::LightDelayTest,
        }
    }
}

/// Reads the activity of a running source. It returns `None` after the source has ended, and must
/// not keep the source's sound alive.
pub type ActivityReader = Arc<dyn Fn() -> Option<LiveActivity> + Send + Sync>;

/// A source that can say what it does.
pub trait LiveSource: FrameSource {
    fn activity_reader(&self) -> ActivityReader;
}
