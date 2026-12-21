//! Describes an evolving scene: its colors, the look of its steps and their timing.
use tapo::requests::SegmentEffectType;

use super::evolution::{EvolvingSettings, SECONDS_PER_SUN_STEP};
use crate::scene_descriptions::{colors_of, description_of, layout_wording, motion_wording, named_colors, speed_wording, SceneDescription, SceneKind};

/// Such as "2 minutes" or "90 seconds".
fn duration_wording(seconds: u32) -> String {
    match seconds {
        60 => "1 minute".to_string(),
        seconds if seconds % 60 == 0 => format!("{} minutes", seconds / 60),
        1 => "1 second".to_string(),
        seconds => format!("{seconds} seconds"),
    }
}

pub fn describe_evolving(settings: &EvolvingSettings) -> SceneDescription {
    let evolution = settings.evolution();
    let main_colors = colors_of(&settings.main_colors());
    let description = match settings {
        EvolvingSettings::Sunrise { minutes } | EvolvingSettings::Sunset { minutes, .. } => {
            let (name, change) = match settings {
                EvolvingSettings::Sunrise { .. } => ("Sunrise", "from dim deep red to bright warm white"),
                _ => ("Sunset", "from bright warm white to dim deep red"),
            };
            let end = if evolution.turns_off_at_end { "then the strip turns off" } else { "then it stays" };
            let step_count = evolution.steps.len();
            SceneDescription {
                timing: Some(format!(
                    "{step_count} small steps, one every {}, over {}, {end}",
                    duration_wording(SECONDS_PER_SUN_STEP), duration_wording(minutes * 60),
                )),
                ..description_of(&main_colors, Some("Smooth gradient from one end to the other".to_string()),
                    format!("{name}: {change}, each step still"), None, None)
            }
        }
        EvolvingSettings::Drift { .. } => {
            let first = evolution.steps.first();
            let layout = first.map(|step| layout_wording(&step.design, named_colors(&colors_of(&step.design.colors)).1).to_string());
            let motion = first.map_or(SegmentEffectType::None, |step| step.design.motion.clone());
            let speed = first.filter(|_| motion != SegmentEffectType::None).map(|step| speed_wording(step.design.speed));
            let seconds = first.map_or(0, |step| step.seconds);
            SceneDescription {
                timing: Some(format!(
                    "A neighboring palette every {}, through {} palettes and around again",
                    duration_wording(seconds), evolution.steps.len(),
                )),
                ..description_of(&main_colors, layout, motion_wording(&motion).to_string(), speed, None)
            }
        }
    };
    SceneDescription { kind: SceneKind::Evolving, moves: true, ..description }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene_designs::Layout;

    #[test]
    fn sunrise_and_sunset_tell_their_length_and_their_end() {
        let sunrise = describe_evolving(&EvolvingSettings::Sunrise { minutes: 20 });
        assert_eq!(sunrise.kind, SceneKind::Evolving);
        assert_eq!(sunrise.timing.as_deref(), Some("121 small steps, one every 10 seconds, over 20 minutes, then it stays"));
        assert_eq!(sunrise.motion, "Sunrise: from dim deep red to bright warm white, each step still");
        assert_eq!(sunrise.speed, None);
        assert!(sunrise.colors.len() >= 3);

        let sunset = describe_evolving(&EvolvingSettings::Sunset { minutes: 10, turn_off_at_end: true });
        assert_eq!(sunset.timing.as_deref(), Some("61 small steps, one every 10 seconds, over 10 minutes, then the strip turns off"));
        assert!(sunset.motion.starts_with("Sunset: from bright warm white"));
    }

    #[test]
    fn drift_tells_its_palettes_motion_and_speed() {
        let drift = describe_evolving(&EvolvingSettings::Drift {
            palettes: vec![vec![[0, 100, 100, 0], [30, 100, 100, 0]], vec![[60, 100, 100, 0]]],
            layout: Layout::Gradient,
            motion: SegmentEffectType::Breathe,
            speed: 1,
            seconds_per_step: 120,
        });
        assert_eq!(drift.timing.as_deref(), Some("A neighboring palette every 2 minutes, through 2 palettes and around again"));
        assert_eq!(drift.motion, "Breathe: the colors fade in and out together");
        assert_eq!(drift.speed.as_deref(), Some("Slow (1)"));
        assert_eq!(drift.layout.as_deref(), Some("Smooth gradient from one end to the other"));
        assert_eq!(drift.colors.iter().map(|color| color.name.as_str()).collect::<Vec<_>>(), ["red", "orange"]);
        assert_eq!(duration_wording(90), "90 seconds");
        assert_eq!(duration_wording(60), "1 minute");
    }
}
