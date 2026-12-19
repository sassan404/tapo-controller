//! Scenes that the app builds as designs: the extra scenes, surprises and saved scenes.
use tapo::requests::{SegmentEffect, SegmentEffectType};

use crate::device::RawSegmentData;
use crate::segments::{build_design, build_segment_view, spread_evenly, SegmentState};

pub const SURPRISE_ID: &str = "TapoController_Surprise";
pub const SURPRISE_NAME: &str = "Surprise";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Layout {
    /// Blends each color into the next, and for `circulating` the last one back into the first.
    Gradient,
    /// Equal bands of plain color.
    Blocks,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneDesign {
    /// Unscaled, and spread over the strip by the layout.
    pub colors: Vec<SegmentState>,
    pub layout: Layout,
    pub motion: SegmentEffectType,
    /// 1 to 10, and ignored without a motion.
    pub speed: u8,
}

impl SceneDesign {
    /// One color for each segment.
    pub fn segment_colors(&self, segment_count: usize) -> Vec<SegmentState> {
        match self.layout {
            Layout::Blocks => spread_evenly(&self.colors, segment_count),
            Layout::Gradient => gradient(&self.colors, segment_count, self.motion == SegmentEffectType::Circulating),
        }
    }
}

/// Mixes two colors, taking the shorter way around the color wheel.
fn blend(from: SegmentState, to: SegmentState, share: f32) -> SegmentState {
    let hue_step = (f32::from(to[0]) - f32::from(from[0]) + 540.0).rem_euclid(360.0) - 180.0;
    let hue = (f32::from(from[0]) + hue_step * share).rem_euclid(360.0).round() as u16 % 360;
    let mix = |part: usize| (f32::from(from[part]) + (f32::from(to[part]) - f32::from(from[part])) * share).round() as u16;
    [hue, mix(1), mix(2), 0]
}

/// Starts with the first color. `closed` also blends the last color back into the first.
fn gradient(colors: &[SegmentState], segment_count: usize, closed: bool) -> Vec<SegmentState> {
    if colors.len() < 2 || segment_count < 2 {
        return spread_evenly(colors, segment_count);
    }
    let span_count = if closed { colors.len() } else { colors.len() - 1 };
    let last_place = if closed { segment_count } else { segment_count - 1 };
    (0..segment_count)
        .map(|position| {
            let place = (position * span_count) as f32 / last_place as f32;
            let span = (place.floor() as usize).min(span_count);
            let from = colors[span % colors.len()];
            let to = colors[(span + 1) % colors.len()];
            blend(from, to, place - span as f32)
        })
        .collect()
}

/// Builds the design with this id and name, at the strip's current overall brightness.
pub fn design_effect(raw: &RawSegmentData, design: &SceneDesign, id: &str, name: &str) -> Result<SegmentEffect, String> {
    let segment_count = match raw.segment_count {
        Some(segment_count) if segment_count > 0 => usize::from(segment_count),
        _ => return Err("This strip has no segment support".to_string()),
    };
    if design.colors.is_empty() {
        return Err("The scene has no colors".to_string());
    }
    let speed = if design.motion == SegmentEffectType::None { 0 } else { design.speed.clamp(1, 10) };
    Ok(build_design(design.segment_colors(segment_count), build_segment_view(raw).brightness, design.motion.clone())?
        .with_speed(speed)
        .with_carousel(false)
        .with_id(id)
        .with_name(name))
}

pub struct ExtraScene {
    pub name: &'static str,
    pub design: SceneDesign,
}

/// The scenes of the Extra group. Colors are hue, saturation and brightness.
pub fn extra_scenes() -> Vec<ExtraScene> {
    use Layout::*;
    use SegmentEffectType::*;
    let scene = |name, colors: &[[u16; 3]], layout, motion, speed| ExtraScene {
        name,
        design: SceneDesign {
            colors: colors.iter().map(|&[hue, saturation, brightness]| [hue, saturation, brightness, 0]).collect(),
            layout,
            motion,
            speed,
        },
    };
    vec![
        scene("Lava", &[[0, 100, 100], [15, 100, 100], [35, 100, 100], [10, 100, 70]], Gradient, Breathe, 3),
        scene("Ember", &[[8, 100, 60], [20, 100, 100], [5, 100, 40]], Gradient, Breathe, 2),
        scene("Fireplace", &[[18, 100, 100], [30, 100, 100], [10, 100, 80]], Gradient, Breathe, 4),
        scene("Golden Hour", &[[38, 85, 100], [28, 90, 100], [45, 60, 100]], Gradient, None, 0),
        scene("Sunset Beach", &[[45, 90, 100], [25, 100, 100], [345, 75, 100], [280, 70, 70]], Gradient, None, 0),
        scene("Sakura", &[[340, 35, 100], [350, 20, 100], [330, 55, 100]], Gradient, Circulating, 2),
        scene("Cotton Candy", &[[330, 45, 100], [195, 45, 100], [270, 35, 100]], Gradient, Circulating, 3),
        scene("Lavender Field", &[[265, 45, 90], [280, 60, 100], [250, 50, 70]], Gradient, Breathe, 2),
        scene("Forest Morning", &[[95, 80, 80], [130, 90, 70], [60, 70, 100]], Gradient, Breathe, 2),
        scene("Mint Tea", &[[150, 45, 100], [165, 60, 85], [90, 35, 100]], Gradient, None, 0),
        scene("Firefly", &[[65, 90, 100], [120, 100, 25], [75, 80, 90], [130, 100, 20]], Gradient, Chasing, 2),
        scene("Deep Ocean", &[[220, 100, 70], [195, 100, 100], [175, 80, 90], [235, 100, 50]], Gradient, Circulating, 2),
        scene("Ice Cave", &[[190, 60, 100], [205, 90, 90], [180, 25, 100]], Gradient, Breathe, 2),
        scene("Northern Lights", &[[140, 90, 90], [165, 100, 100], [265, 80, 80], [290, 70, 70]], Gradient, Circulating, 3),
        scene("Midnight", &[[235, 100, 50], [255, 90, 60], [215, 90, 40]], Gradient, Breathe, 1),
        scene("Neon City", &[[300, 100, 100], [185, 100, 100], [265, 100, 100]], Gradient, Circulating, 6),
        scene("Retro Wave", &[[285, 100, 90], [320, 95, 100], [25, 95, 100]], Gradient, Circulating, 4),
        scene("Citrus", &[[55, 100, 100], [35, 100, 100], [85, 90, 95]], Gradient, Bloom, 4),
        scene("Arcade", &[[320, 100, 100], [55, 100, 100], [185, 100, 100], [110, 90, 100]], Blocks, Chasing, 6),
        scene("Confetti", &[[0, 90, 100], [45, 100, 100], [130, 80, 100], [210, 90, 100], [300, 80, 100]], Blocks, Stacking, 6),
    ]
}

/// Invents a scene from 16 random bytes: one hue, and 3 or 4 colors that suit it.
/// Bytes 6 and 8 are not used, as a version 4 UUID fixes some of their bits.
pub fn surprise(random_bytes: &[u8; 16]) -> SceneDesign {
    use SegmentEffectType::*;
    let base_hue = u16::from_le_bytes([random_bytes[0], random_bytes[1]]) % 360;
    let color_count = 3 + usize::from(random_bytes[3] % 2);
    // Neighboring hues, opposite hues, three evenly spaced hues, or shades of one hue
    let hue_offsets: [u16; 4] = match random_bytes[2] % 4 {
        0 => [0, 25, 50, 335],
        1 => [0, 180, 20, 200],
        2 => [0, 120, 240, 20],
        _ => [0, 8, 352, 4],
    };
    let is_shades = random_bytes[2] % 4 == 3;
    let saturation_bytes = [random_bytes[4], random_bytes[5], random_bytes[7], random_bytes[9]];
    let brightness_bytes = [random_bytes[10], random_bytes[11], random_bytes[12], random_bytes[13]];
    let colors = (0..color_count)
        .map(|index| {
            // Shades differ mostly in brightness, so that they stay apart
            let brightness = if is_shades { [100, 65, 85, 60][index] } else { 60 + u16::from(brightness_bytes[index]) % 41 };
            [(base_hue + hue_offsets[index]) % 360, 60 + u16::from(saturation_bytes[index]) % 41, brightness, 0]
        })
        .collect();
    // Mostly calm motions or none, and sometimes a livelier one. Never flicker.
    let motion = match random_bytes[14] % 12 {
        0..=2 => Breathe,
        3..=5 => Circulating,
        6..=8 => None,
        9 => Bloom,
        10 => Chasing,
        _ => Stacking,
    };
    SceneDesign { colors, layout: Layout::Gradient, motion, speed: 1 + random_bytes[15] % 5 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::collections::HashSet;

    fn hue_distance(first: u16, second: u16) -> u16 {
        let difference = first.abs_diff(second) % 360;
        difference.min(360 - difference)
    }

    fn design(colors: &[SegmentState], layout: Layout, motion: SegmentEffectType) -> SceneDesign {
        SceneDesign { colors: colors.to_vec(), layout, motion, speed: 3 }
    }

    #[test]
    fn a_gradient_starts_with_the_first_color_and_ends_with_the_last() {
        let colors = [[0, 100, 100, 0], [120, 50, 60, 0], [240, 100, 100, 0]];
        let segments = design(&colors, Layout::Gradient, SegmentEffectType::Breathe).segment_colors(50);
        assert_eq!(segments.len(), 50);
        assert_eq!(segments[0], colors[0]);
        assert_eq!(segments[49], colors[2]);
        assert!(segments.windows(2).all(|pair| pair[0][0] <= pair[1][0]), "{segments:?}");
    }

    #[test]
    fn a_gradient_takes_the_shorter_way_around_the_color_wheel() {
        let segments = design(&[[350, 100, 100, 0], [10, 100, 100, 0]], Layout::Gradient, SegmentEffectType::None)
            .segment_colors(21);
        assert_eq!(segments[10][0], 0);
        assert!(segments.iter().all(|state| state[0] >= 350 || state[0] <= 10), "{segments:?}");
        let backwards = design(&[[10, 100, 100, 0], [350, 100, 100, 0]], Layout::Gradient, SegmentEffectType::None)
            .segment_colors(21);
        assert!(backwards.iter().all(|state| state[0] >= 350 || state[0] <= 10), "{backwards:?}");
    }

    #[test]
    fn a_circulating_gradient_has_no_seam() {
        for scene in extra_scenes().into_iter().filter(|scene| scene.design.motion == SegmentEffectType::Circulating) {
            let segments = scene.design.segment_colors(50);
            let step = |from: SegmentState, to: SegmentState| {
                hue_distance(from[0], to[0]).max(from[1].abs_diff(to[1])).max(from[2].abs_diff(to[2]))
            };
            let largest_step = segments.windows(2).map(|pair| step(pair[0], pair[1])).max().unwrap();
            assert!(step(segments[49], segments[0]) <= largest_step + 1, "{}: {segments:?}", scene.name);
        }
        // Without circulating, the strip ends in the last color
        let open = design(&[[0, 100, 100, 0], [120, 100, 100, 0]], Layout::Gradient, SegmentEffectType::Breathe).segment_colors(50);
        assert_eq!(open[49][0], 120);
    }

    #[test]
    fn arcade_and_confetti_use_equal_blocks_of_plain_color() {
        let scenes = extra_scenes();
        for name in ["Arcade", "Confetti"] {
            let scene = scenes.iter().find(|scene| scene.name == name).unwrap();
            assert_eq!(scene.design.layout, Layout::Blocks);
            let colors = &scene.design.colors;
            let segments = scene.design.segment_colors(50);
            assert_eq!(segments[0], colors[0]);
            let color_changes = segments.windows(2).filter(|pair| pair[0] != pair[1]).count();
            assert_eq!(color_changes, colors.len() - 1, "{name}: {segments:?}");
            for color in colors {
                let length = segments.iter().filter(|state| *state == color).count();
                assert!((50 / colors.len()..=50 / colors.len() + 1).contains(&length), "{name}: {segments:?}");
            }
        }
        let gradients = scenes.iter().filter(|scene| scene.design.layout == Layout::Gradient).count();
        assert_eq!(gradients, 18);
    }

    fn many_random_bytes() -> impl Iterator<Item = [u8; 16]> {
        let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
        (0..5000).map(move |_| {
            let mut bytes = [0; 16];
            for byte in &mut bytes {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                *byte = (seed >> 56) as u8;
            }
            bytes
        })
    }

    #[test]
    fn surprises_are_always_valid_and_never_flicker() {
        let mut motions = HashSet::new();
        let mut hues = HashSet::new();
        for bytes in many_random_bytes().chain([[0; 16], [255; 16]]) {
            let scene = surprise(&bytes);
            assert!((3..=4).contains(&scene.colors.len()), "{scene:?}");
            assert!(scene.colors.iter().all(|&[hue, saturation, brightness, _]|
                hue < 360 && (60..=100).contains(&saturation) && (60..=100).contains(&brightness)), "{scene:?}");
            assert_ne!(scene.motion, SegmentEffectType::Flicker);
            assert!((1..=5).contains(&scene.speed), "{scene:?}");
            assert_eq!(scene, surprise(&bytes));
            motions.insert(format!("{:?}", scene.motion));
            hues.insert(scene.colors[0][0]);
        }
        assert_eq!(motions.len(), 6, "{motions:?}");
        assert!(hues.len() > 300);
    }

    #[test]
    fn calm_motions_come_most_often() {
        let calm = many_random_bytes()
            .filter(|bytes| matches!(surprise(bytes).motion,
                SegmentEffectType::Breathe | SegmentEffectType::Circulating | SegmentEffectType::None))
            .count();
        assert!(calm > 3000, "{calm}");
    }

    fn strip(brightness: u8, segment_count: Value) -> RawSegmentData {
        serde_json::from_value(json!({
            "device": {
                "model": "L930", "firmware": "1.4.3 Build 260430 Rel.163123", "device_on": true,
                "brightness": brightness, "hue": 31, "saturation": 61, "color_temp": 0
            },
            "segment_count": segment_count, "segment_effect_rule": null, "lighting_effect": null
        })).unwrap()
    }

    #[test]
    fn a_design_keeps_the_overall_brightness_and_sends_its_own_id_name_and_speed() {
        let still = design(&[[0, 100, 100, 0], [120, 100, 100, 0]], Layout::Gradient, SegmentEffectType::None);
        let effect = design_effect(&strip(7, json!(50)), &still, "TapoController_Test", "Test").unwrap();
        assert_eq!((effect.brightness, effect.id.as_str(), effect.name.as_str()), (7, "TapoController_Test", "Test"));
        assert_eq!((&effect.r#type, effect.speed, effect.carousel), (&Some(SegmentEffectType::None), Some(0), Some(false)));
        assert_eq!(effect.segments.as_ref().unwrap().last(), Some(&49));

        let moving = SceneDesign { motion: SegmentEffectType::Chasing, speed: 6, ..still };
        assert_eq!(design_effect(&strip(7, json!(50)), &moving, "id", "name").unwrap().speed, Some(6));
        assert!(design_effect(&strip(7, Value::Null), &moving, "id", "name").is_err());
    }
}
