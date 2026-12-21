//! An evolving scene is a list of steps. The app sends each step's design when it is due, and the
//! strip runs the design's own motion until the next one.
use serde::{Deserialize, Serialize};
use tapo::requests::SegmentEffectType;

use crate::scene_designs::{blend, Layout, SceneDesign};
use crate::segments::SegmentState;

/// The strip jumps from one design to the next, so a sunrise takes many steps that are each too
/// small to notice.
pub const SECONDS_PER_SUN_STEP: u32 = 10;
const LONGEST_MINUTES: u32 = 180;
const FEWEST_SECONDS_PER_STEP: u32 = 10;

/// From dim deep red to bright warm white.
const SUN_COLORS: [SegmentState; 5] = [[0, 100, 4, 0], [6, 100, 22, 0], [20, 100, 50, 0], [33, 85, 78, 0], [32, 30, 100, 0]];
/// The end of the strip where the sun is runs this far ahead.
const SUN_LEAD: f32 = 0.15;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "pattern", rename_all = "snake_case")]
pub enum EvolvingSettings {
    Sunrise { minutes: u32 },
    Sunset { minutes: u32, turn_off_at_end: bool },
    /// Moves from one palette to the next and around again.
    Drift {
        palettes: Vec<Vec<SegmentState>>,
        layout: Layout,
        motion: SegmentEffectType,
        speed: u8,
        seconds_per_step: u32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct EvolvingStep {
    pub design: SceneDesign,
    /// Until the next step, or until the end after the last one.
    pub seconds: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Evolution {
    pub steps: Vec<EvolvingStep>,
    /// Starts again after the last step instead of ending.
    pub repeats: bool,
    pub turns_off_at_end: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StepAt {
    Step(usize),
    Ended,
}

/// Where an evolution is at a moment.
#[derive(Debug, Clone, PartialEq)]
pub struct EvolutionProgress {
    /// Counting from 1.
    pub step: usize,
    pub step_count: usize,
    /// Until the end, or until the next step when it repeats.
    pub seconds_left: f64,
    pub repeats: bool,
    pub turns_off_at_end: bool,
}

impl Evolution {
    /// Returns `None` after the end.
    pub fn progress_at(&self, seconds: f64) -> Option<EvolutionProgress> {
        let StepAt::Step(index) = self.step_at(seconds) else { return None };
        let seconds_through = |step_count: usize| f64::from(self.steps[..step_count].iter().map(|step| step.seconds.max(1)).sum::<u32>());
        let total = seconds_through(self.steps.len());
        let seconds_left = if self.repeats { seconds_through(index + 1) - seconds.rem_euclid(total) } else { total - seconds };
        Some(EvolutionProgress {
            step: index + 1,
            step_count: self.steps.len(),
            seconds_left,
            repeats: self.repeats,
            turns_off_at_end: self.turns_off_at_end,
        })
    }

    /// Which step is due this many seconds after the start.
    pub fn step_at(&self, seconds: f64) -> StepAt {
        let total = f64::from(self.steps.iter().map(|step| step.seconds.max(1)).sum::<u32>());
        if self.steps.is_empty() || !self.repeats && seconds >= total {
            return StepAt::Ended;
        }
        let mut moment = if self.repeats { seconds.rem_euclid(total) } else { seconds.max(0.0) };
        for (index, step) in self.steps.iter().enumerate() {
            let length = f64::from(step.seconds.max(1));
            if moment < length {
                return StepAt::Step(index);
            }
            moment -= length;
        }
        StepAt::Step(self.steps.len() - 1)
    }
}

fn sun_color(progress: f32) -> SegmentState {
    let place = progress.clamp(0.0, 1.0) * (SUN_COLORS.len() - 1) as f32;
    let index = (place.floor() as usize).min(SUN_COLORS.len() - 2);
    blend(SUN_COLORS[index], SUN_COLORS[index + 1], place - index as f32)
}

fn still_gradient(colors: Vec<SegmentState>) -> SceneDesign {
    SceneDesign { colors, layout: Layout::Gradient, motion: SegmentEffectType::None, speed: 0, color_choice: None }
}

/// Every step lasts `SECONDS_PER_SUN_STEP`, and the last one is the end color.
fn sun_steps(minutes: u32, rising: bool) -> Vec<EvolvingStep> {
    let step_count = minutes.clamp(1, LONGEST_MINUTES) * 60 / SECONDS_PER_SUN_STEP + 1;
    (0..step_count)
        .map(|number| {
            let progress = number as f32 / (step_count - 1) as f32;
            let sun = if rising { progress } else { 1.0 - progress };
            EvolvingStep {
                design: still_gradient(vec![sun_color(sun), sun_color((sun + SUN_LEAD).min(1.0))]),
                seconds: SECONDS_PER_SUN_STEP,
            }
        })
        .collect()
}

/// The colors that stand for the scene, such as in the Music tab, at full brightness.
pub fn sun_main_colors() -> Vec<SegmentState> {
    SUN_COLORS[1..].iter().map(|&[hue, saturation, _, _]| [hue, saturation, 100, 0]).collect()
}

/// Limits values that a file changed by hand could have.
fn checked_colors(colors: &[SegmentState]) -> Vec<SegmentState> {
    colors.iter().map(|&[hue, saturation, brightness, _]| [hue % 360, saturation.min(100), brightness.min(100), 0]).collect()
}

impl EvolvingSettings {
    pub fn evolution(&self) -> Evolution {
        match self {
            EvolvingSettings::Sunrise { minutes } =>
                Evolution { steps: sun_steps(*minutes, true), repeats: false, turns_off_at_end: false },
            EvolvingSettings::Sunset { minutes, turn_off_at_end } =>
                Evolution { steps: sun_steps(*minutes, false), repeats: false, turns_off_at_end: *turn_off_at_end },
            EvolvingSettings::Drift { palettes, layout, motion, speed, seconds_per_step } => Evolution {
                steps: palettes.iter()
                    .filter(|palette| !palette.is_empty())
                    .map(|palette| EvolvingStep {
                        design: SceneDesign {
                            colors: checked_colors(palette),
                            layout: *layout,
                            // Flicker is never sent by itself
                            motion: if *motion == SegmentEffectType::Flicker { SegmentEffectType::Breathe } else { motion.clone() },
                            speed: (*speed).clamp(1, 10),
                            color_choice: None,
                        },
                        seconds: (*seconds_per_step).max(FEWEST_SECONDS_PER_STEP),
                    })
                    .collect(),
                repeats: true,
                turns_off_at_end: false,
            },
        }
    }

    /// The colors that stand for the scene.
    pub fn main_colors(&self) -> Vec<SegmentState> {
        match self {
            EvolvingSettings::Sunrise { .. } | EvolvingSettings::Sunset { .. } => sun_main_colors(),
            EvolvingSettings::Drift { palettes, .. } => palettes.iter().find(|palette| !palette.is_empty())
                .map(|palette| checked_colors(palette)).unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drift(seconds_per_step: u32) -> EvolvingSettings {
        EvolvingSettings::Drift {
            palettes: vec![vec![[0, 100, 100, 0]], vec![[30, 100, 100, 0]], vec![[60, 100, 100, 0]]],
            layout: Layout::Gradient,
            motion: SegmentEffectType::Breathe,
            speed: 1,
            seconds_per_step,
        }
    }

    #[test]
    fn steps_come_at_the_right_times() {
        let evolution = drift(120).evolution();
        let expected = [(0.0, 0), (119.9, 0), (120.0, 1), (239.0, 1), (240.0, 2), (359.0, 2), (360.0, 0), (3600.0 * 5.0 + 130.0, 1)];
        for (seconds, step) in expected {
            assert_eq!(evolution.step_at(seconds), StepAt::Step(step), "{seconds} seconds");
        }
        assert!(evolution.repeats);
        assert!(evolution.steps.iter().all(|step| step.design.motion == SegmentEffectType::Breathe && step.design.speed == 1));
    }

    #[test]
    fn sunrise_and_sunset_take_their_time_and_end() {
        for minutes in [10, 20, 30] {
            let total = f64::from(minutes * 60);
            let sunrise = EvolvingSettings::Sunrise { minutes }.evolution();
            let sunset = EvolvingSettings::Sunset { minutes, turn_off_at_end: false }.evolution();
            for evolution in [&sunrise, &sunset] {
                assert_eq!(evolution.steps.len() as u32, minutes * 6 + 1);
                assert!(!evolution.repeats && !evolution.turns_off_at_end);
                assert_eq!(evolution.step_at(0.0), StepAt::Step(0));
                assert_eq!(evolution.step_at(total), StepAt::Step(evolution.steps.len() - 1), "the end color comes at the end");
                assert_eq!(evolution.step_at(total + 9.0), StepAt::Step(evolution.steps.len() - 1));
                assert_eq!(evolution.step_at(total + 10.0), StepAt::Ended);
                assert!(evolution.steps.iter().all(|step| step.design.motion == SegmentEffectType::None));
            }
            // Dim deep red to bright warm white, and the other way round
            let first = |evolution: &Evolution| evolution.steps[0].design.colors[0];
            let last = |evolution: &Evolution| evolution.steps.last().unwrap().design.colors[0];
            assert_eq!(first(&sunrise), [0, 100, 4, 0]);
            assert_eq!(last(&sunrise), [32, 30, 100, 0]);
            assert_eq!((first(&sunset), last(&sunset)), (last(&sunrise), first(&sunrise)));
            // Too small steps to notice, as the strip jumps between designs
            let brightness: Vec<u16> = sunrise.steps.iter().map(|step| step.design.colors[0][2]).collect();
            assert!(brightness.windows(2).all(|pair| pair[1] >= pair[0] && pair[1] - pair[0] <= 3), "{brightness:?}");
        }
    }

    #[test]
    fn sunset_can_turn_the_strip_off_at_the_end() {
        assert!(EvolvingSettings::Sunset { minutes: 10, turn_off_at_end: true }.evolution().turns_off_at_end);
        assert!(!EvolvingSettings::Sunrise { minutes: 10 }.evolution().turns_off_at_end);
    }

    #[test]
    fn settings_changed_by_hand_are_limited() {
        let long = EvolvingSettings::Sunrise { minutes: 100_000 }.evolution();
        assert_eq!(long.steps.len() as u32, LONGEST_MINUTES * 6 + 1);
        assert_eq!(EvolvingSettings::Sunrise { minutes: 0 }.evolution().steps.len(), 7);
        let fast = EvolvingSettings::Drift {
            palettes: vec![vec![[400, 200, 300, 9]], vec![]],
            layout: Layout::Blocks,
            motion: SegmentEffectType::Flicker,
            speed: 99,
            seconds_per_step: 0,
        }.evolution();
        assert_eq!(fast.steps.len(), 1);
        assert_eq!(fast.steps[0].design.colors, [[40, 100, 100, 0]]);
        assert_eq!((fast.steps[0].design.motion.clone(), fast.steps[0].design.speed, fast.steps[0].seconds), (SegmentEffectType::Breathe, 10, 10));
        let empty = EvolvingSettings::Drift { palettes: vec![], layout: Layout::Blocks, motion: SegmentEffectType::None, speed: 1, seconds_per_step: 60 };
        assert_eq!(empty.evolution().step_at(0.0), StepAt::Ended);
    }

    #[test]
    fn settings_are_saved_as_plain_values() {
        let settings = EvolvingSettings::Sunset { minutes: 20, turn_off_at_end: true };
        let saved = serde_json::to_value(&settings).unwrap();
        assert_eq!(saved, serde_json::json!({ "pattern": "sunset", "minutes": 20, "turn_off_at_end": true }));
        assert_eq!(serde_json::from_value::<EvolvingSettings>(saved).unwrap(), settings);
        let drift = drift(120);
        assert_eq!(serde_json::from_value::<EvolvingSettings>(serde_json::to_value(&drift).unwrap()).unwrap(), drift);
    }
}
