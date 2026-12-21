//! Invents a scene of any kind from 16 random bytes and the user's options. The same bytes and
//! options always give the same scene.
use serde::{Deserialize, Serialize};
use tapo::requests::SegmentEffectType;

use crate::evolving_scenes::evolution::EvolvingSettings;
use crate::live_scenes::color_mixing::random;
use crate::live_scenes::live_scene_list::LiveScene;
use crate::scene_designs::{ColorChoice, Layout, SceneDesign};
use crate::scene_settings::SceneSettings;
use crate::segments::SegmentState;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurpriseKind {
    #[default]
    Any,
    Still,
    Moving,
    Evolving,
    Live,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurpriseMood {
    #[default]
    Any,
    Calm,
    Vivid,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "choice", rename_all = "snake_case")]
pub enum SurpriseColors {
    #[default]
    Any,
    Scheme { scheme: ColorChoice },
    /// From the color picker: the first color has this hue and saturation.
    BaseColor { hue: u16, saturation: u16 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SurpriseOptions {
    pub colors: SurpriseColors,
    /// `None` for any calm motion. Flicker counts as `None`, as a surprise never flickers.
    pub motion: Option<SegmentEffectType>,
    /// For the motions that the strip runs, from 1 to 10.
    pub slowest: u8,
    pub fastest: u8,
    pub mood: SurpriseMood,
}

impl Default for SurpriseOptions {
    fn default() -> Self {
        Self { colors: SurpriseColors::Any, motion: None, slowest: 1, fastest: 5, mood: SurpriseMood::Any }
    }
}

const SCHEMES: [ColorChoice; 4] = [
    ColorChoice::NeighboringHues, ColorChoice::OppositeHues, ColorChoice::EvenlySpacedHues, ColorChoice::ShadesOfOneHue,
];

/// How far each color is from the first, in degrees.
pub fn scheme_hue_offsets(scheme: ColorChoice) -> [u16; 4] {
    match scheme {
        ColorChoice::NeighboringHues => [0, 25, 50, 335],
        ColorChoice::OppositeHues => [0, 180, 20, 200],
        ColorChoice::EvenlySpacedHues => [0, 120, 240, 20],
        ColorChoice::ShadesOfOneHue => [0, 8, 352, 4],
    }
}

/// The lowest and highest saturation and brightness of a mood.
pub fn mood_ranges(mood: SurpriseMood) -> ([u16; 2], [u16; 2]) {
    match mood {
        SurpriseMood::Any => ([60, 100], [60, 100]),
        SurpriseMood::Calm => ([40, 75], [50, 80]),
        SurpriseMood::Vivid => ([85, 100], [85, 100]),
    }
}

/// Numbers from the random bytes, one after another.
struct Draws {
    seed: u64,
    count: u64,
}

impl Draws {
    fn new(random_bytes: &[u8; 16]) -> Self {
        let first = u64::from_le_bytes(random_bytes[..8].try_into().expect("8 bytes"));
        let second = u64::from_le_bytes(random_bytes[8..].try_into().expect("8 bytes"));
        Self { seed: first ^ second.rotate_left(32), count: 0 }
    }

    /// From 0 to 1.
    fn next(&mut self) -> f32 {
        self.count += 1;
        random(self.seed, 1000, self.count)
    }

    /// From `lowest` to `highest`, both included.
    fn between(&mut self, lowest: u16, highest: u16) -> u16 {
        let (lowest, highest) = (lowest.min(highest), lowest.max(highest));
        lowest + ((self.next() * f32::from(highest - lowest + 1)) as u16).min(highest - lowest)
    }

    fn pick<Item: Clone>(&mut self, items: &[Item]) -> Item {
        items[usize::from(self.between(0, items.len() as u16 - 1))].clone()
    }
}

/// 3 or 4 colors that suit each other, around `base_hue`, and how they were chosen.
fn palette(draws: &mut Draws, options: &SurpriseOptions, base_hue: u16, scheme: ColorChoice) -> Vec<SegmentState> {
    let ([lowest_saturation, highest_saturation], [lowest_brightness, highest_brightness]) = mood_ranges(options.mood);
    let color_count = usize::from(draws.between(3, 4));
    let offsets = scheme_hue_offsets(scheme);
    (0..color_count)
        .map(|index| {
            let saturation = match options.colors {
                SurpriseColors::BaseColor { saturation, .. } if index == 0 => saturation.min(100),
                _ => draws.between(lowest_saturation, highest_saturation),
            };
            // Shades differ mostly in brightness, so that they stay apart
            let brightness = if scheme == ColorChoice::ShadesOfOneHue {
                let shade = [40, 5, 25, 0][index];
                lowest_brightness + (highest_brightness - lowest_brightness) * shade / 40
            } else {
                draws.between(lowest_brightness, highest_brightness)
            };
            [(base_hue + offsets[index]) % 360, saturation, brightness, 0]
        })
        .collect()
}

fn base_hue_and_scheme(draws: &mut Draws, options: &SurpriseOptions) -> (u16, ColorChoice) {
    let base_hue = match options.colors {
        SurpriseColors::BaseColor { hue, .. } => hue % 360,
        _ => draws.between(0, 359),
    };
    let scheme = match options.colors {
        SurpriseColors::Scheme { scheme } => scheme,
        _ => draws.pick(&SCHEMES),
    };
    (base_hue, scheme)
}

/// The chosen motion, or mostly calm motions and sometimes a livelier one. Never flicker.
fn motion(draws: &mut Draws, options: &SurpriseOptions) -> SegmentEffectType {
    use SegmentEffectType::*;
    match &options.motion {
        Some(motion) if *motion != Flicker => motion.clone(),
        _ if options.mood == SurpriseMood::Calm => draws.pick(&[Breathe, Circulating, None]),
        _ => draws.pick(&[Breathe, Breathe, Breathe, Circulating, Circulating, Circulating, None, None, None, Bloom, Chasing, Stacking]),
    }
}

fn speed(draws: &mut Draws, options: &SurpriseOptions) -> u8 {
    let (slowest, fastest) = (options.slowest.clamp(1, 10), options.fastest.clamp(1, 10));
    draws.between(u16::from(slowest), u16::from(fastest)) as u8
}

fn design_with_motion(draws: &mut Draws, options: &SurpriseOptions, motion: SegmentEffectType) -> SceneDesign {
    let (base_hue, scheme) = base_hue_and_scheme(draws, options);
    let colors = palette(draws, options, base_hue, scheme);
    SceneDesign { colors, layout: Layout::Gradient, motion, speed: speed(draws, options), color_choice: Some(scheme) }
}

#[cfg(test)]
fn design(draws: &mut Draws, options: &SurpriseOptions) -> SceneDesign {
    let motion = motion(draws, options);
    design_with_motion(draws, options, motion)
}

/// A motion that moves the colors, as chosen or from the calm ones and sometimes a livelier one.
fn moving_motion(draws: &mut Draws, options: &SurpriseOptions) -> SegmentEffectType {
    use SegmentEffectType::*;
    match &options.motion {
        Some(motion) if *motion != Flicker && *motion != None => motion.clone(),
        _ if options.mood == SurpriseMood::Calm => draws.pick(&[Breathe, Circulating]),
        _ => draws.pick(&[Breathe, Breathe, Circulating, Circulating, Chasing, Bloom, Stacking]),
    }
}

/// One color for each segment, blended or in blocks, to paint on. Only the options for colors count.
pub fn surprise_colors(random_bytes: &[u8; 16], options: &SurpriseOptions, segment_count: usize) -> Vec<SegmentState> {
    let mut draws = Draws::new(random_bytes);
    let (base_hue, scheme) = base_hue_and_scheme(&mut draws, options);
    let colors = palette(&mut draws, options, base_hue, scheme);
    let layout = draws.pick(&[Layout::Gradient, Layout::Blocks]);
    SceneDesign { colors, layout, motion: SegmentEffectType::None, speed: 0, color_choice: Some(scheme) }.segment_colors(segment_count)
}

/// A strip surprise, with the default options.
#[cfg(test)]
pub fn surprise(random_bytes: &[u8; 16]) -> SceneDesign {
    design(&mut Draws::new(random_bytes), &SurpriseOptions::default())
}

/// A scene of the chosen kind, or of any kind that can follow the options: a live scene has no
/// motion of the strip, so a chosen motion leaves it out.
pub fn surprise_scene_of_kind(random_bytes: &[u8; 16], options: &SurpriseOptions, requested: SurpriseKind) -> SceneSettings {
    let mut draws = Draws::new(random_bytes);
    let kind = match requested {
        SurpriseKind::Any => match &options.motion {
            Some(motion) if *motion == SegmentEffectType::Flicker =>
                draws.pick(&[SurpriseKind::Still, SurpriseKind::Moving, SurpriseKind::Evolving, SurpriseKind::Live]),
            Some(motion) if *motion == SegmentEffectType::None =>
                draws.pick(&[SurpriseKind::Still, SurpriseKind::Evolving]),
            Some(_) => draws.pick(&[SurpriseKind::Moving, SurpriseKind::Evolving]),
            None => draws.pick(&[SurpriseKind::Still, SurpriseKind::Moving, SurpriseKind::Evolving, SurpriseKind::Live]),
        },
        kind => kind,
    };
    match kind {
        SurpriseKind::Still => SceneSettings::Design(design_with_motion(&mut draws, options, SegmentEffectType::None)),
        SurpriseKind::Moving => {
            let motion = moving_motion(&mut draws, options);
            SceneSettings::Design(design_with_motion(&mut draws, options, motion))
        }
        SurpriseKind::Live => {
            let scene = draws.pick(&LiveScene::ALL);
            let (base_hue, scheme) = base_hue_and_scheme(&mut draws, options);
            SceneSettings::Live { scene: scene.key(), colors: palette(&mut draws, options, base_hue, scheme) }
        }
        SurpriseKind::Evolving | SurpriseKind::Any => {
            // A drift through neighboring palettes, each a little further around the color wheel
            let (base_hue, scheme) = base_hue_and_scheme(&mut draws, options);
            let palette_count = draws.between(4, 6);
            let step = draws.between(20, 40);
            // Forwards or backwards around the color wheel
            let hue_step = if draws.next() < 0.5 { step } else { 360 - step };
            let palettes = (0..palette_count)
                .map(|number| palette(&mut draws, options, (base_hue + number * hue_step) % 360, scheme))
                .collect();
            EvolvingSettings::Drift {
                palettes,
                layout: Layout::Gradient,
                motion: motion(&mut draws, options),
                speed: speed(&mut draws, options),
                seconds_per_step: u32::from(draws.between(2, 6)) * 30,
            }.into()
        }
    }
}

/// Like `surprise_scene_of_kind`, with any kind that follows the options.
#[cfg(test)]
pub fn surprise_scene(random_bytes: &[u8; 16], options: &SurpriseOptions) -> SceneSettings {
    surprise_scene_of_kind(random_bytes, options, SurpriseKind::Any)
}

impl From<EvolvingSettings> for SceneSettings {
    fn from(settings: EvolvingSettings) -> Self {
        SceneSettings::Evolving(settings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn surprise_colors_fill_every_segment_and_follow_the_color_options() {
        let options = SurpriseOptions {
            colors: SurpriseColors::BaseColor { hue: 200, saturation: 90 }, mood: SurpriseMood::Vivid, ..SurpriseOptions::default()
        };
        let mut different = HashSet::new();
        for bytes in many_random_bytes(50) {
            let colors = surprise_colors(&bytes, &options, 50);
            assert_eq!(colors.len(), 50);
            assert_eq!(colors[0][..2], [200, 90]);
            assert!(colors.iter().all(|color| color[0] < 360 && (85..=100).contains(&color[1]) && (85..=100).contains(&color[2])), "{colors:?}");
            assert!(colors.iter().collect::<HashSet<_>>().len() > 1);
            different.insert(colors);
        }
        assert!(different.len() > 40);
        assert_eq!(surprise_colors(&[3; 16], &options, 1).len(), 1);
    }

    fn many_random_bytes(count: usize) -> impl Iterator<Item = [u8; 16]> {
        let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
        (0..count).map(move |_| {
            let mut bytes = [0; 16];
            for byte in &mut bytes {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                *byte = (seed >> 56) as u8;
            }
            bytes
        }).chain([[0; 16], [255; 16]])
    }

    fn hue_distance(first: u16, second: u16) -> u16 {
        let difference = first.abs_diff(second) % 360;
        difference.min(360 - difference)
    }

    /// The palettes and the designs that a scene shows, and its motion and speed if the strip runs one.
    fn parts(scene: &SceneSettings) -> (Vec<Vec<SegmentState>>, Option<(SegmentEffectType, u8)>) {
        match scene {
            SceneSettings::Design(design) => (vec![design.colors.clone()], Some((design.motion.clone(), design.speed))),
            SceneSettings::Live { colors, .. } => (vec![colors.clone()], None),
            SceneSettings::Evolving(EvolvingSettings::Drift { palettes, motion, speed, .. }) => (palettes.clone(), Some((motion.clone(), *speed))),
            other => panic!("A surprise is never {other:?}"),
        }
    }

    fn kind_of(scene: &SceneSettings) -> SurpriseKind {
        match scene {
            SceneSettings::Design(design) if design.motion == SegmentEffectType::None => SurpriseKind::Still,
            SceneSettings::Design(_) => SurpriseKind::Moving,
            SceneSettings::Live { .. } => SurpriseKind::Live,
            _ => SurpriseKind::Evolving,
        }
    }

    /// Whether the colors are around one hue in the way of the scheme.
    fn follows_scheme(colors: &[SegmentState], scheme: ColorChoice) -> bool {
        let offsets = scheme_hue_offsets(scheme);
        colors.iter().enumerate().all(|(index, color)| (color[0] + 360 - colors[0][0]) % 360 == offsets[index])
    }

    fn assert_valid(scene: &SceneSettings, options: &SurpriseOptions) {
        let (palettes, motion) = parts(scene);
        let ([lowest_saturation, highest_saturation], [lowest_brightness, highest_brightness]) = mood_ranges(options.mood);
        assert!(!palettes.is_empty(), "{scene:?}");
        for colors in &palettes {
            assert!((3..=4).contains(&colors.len()), "{scene:?}");
            for (index, &[hue, saturation, brightness, last]) in colors.iter().enumerate() {
                assert!(hue < 360 && last == 0, "{scene:?}");
                assert!((lowest_brightness..=highest_brightness).contains(&brightness), "{scene:?}");
                let is_picked = index == 0 && matches!(options.colors, SurpriseColors::BaseColor { .. });
                assert!(is_picked || (lowest_saturation..=highest_saturation).contains(&saturation), "{scene:?}");
            }
        }
        if let Some((motion, speed)) = motion {
            assert_ne!(motion, SegmentEffectType::Flicker, "{scene:?}");
            assert!((options.slowest.min(options.fastest)..=options.fastest.max(options.slowest)).contains(&speed), "{scene:?}");
        }
        if let SceneSettings::Evolving(EvolvingSettings::Drift { seconds_per_step, .. }) = scene {
            assert!((60..=180).contains(seconds_per_step), "{scene:?}");
        }
        if let SceneSettings::Live { scene: key, .. } = scene {
            assert!(LiveScene::from_key(key).is_some(), "{scene:?}");
        }
    }

    #[test]
    fn surprises_are_always_valid_the_same_for_the_same_bytes_and_never_flicker() {
        let mut kinds = HashSet::new();
        let mut motions = HashSet::new();
        let mut hues = HashSet::new();
        let options = SurpriseOptions::default();
        for bytes in many_random_bytes(3000) {
            let scene = surprise_scene(&bytes, &options);
            assert_valid(&scene, &options);
            assert_eq!(scene, surprise_scene(&bytes, &options));
            kinds.insert(format!("{:?}", kind_of(&scene)));
            if let Some((motion, _)) = parts(&scene).1 {
                motions.insert(format!("{motion:?}"));
            }
            hues.insert(parts(&scene).0[0][0][0]);
        }
        assert_eq!(kinds.len(), 4, "{kinds:?}");
        assert_eq!(motions.len(), 6, "{motions:?}");
        assert!(hues.len() > 300);
    }

    #[test]
    fn every_option_is_respected() {
        let motions = [
            SegmentEffectType::None, SegmentEffectType::Breathe, SegmentEffectType::Circulating,
            SegmentEffectType::Chasing, SegmentEffectType::Bloom, SegmentEffectType::Stacking,
        ];
        let mut option_sets = Vec::new();
        for kind in [SurpriseKind::Any, SurpriseKind::Still, SurpriseKind::Moving, SurpriseKind::Evolving, SurpriseKind::Live] {
            for mood in [SurpriseMood::Any, SurpriseMood::Calm, SurpriseMood::Vivid] {
                for colors in SCHEMES.map(|scheme| SurpriseColors::Scheme { scheme })
                    .into_iter()
                    .chain([SurpriseColors::Any, SurpriseColors::BaseColor { hue: 200, saturation: 30 }])
                {
                    for motion in motions.iter().cloned().map(Some).chain([None]) {
                        for (slowest, fastest) in [(1, 1), (3, 7), (10, 10), (8, 2)] {
                            option_sets.push((kind, SurpriseOptions { colors, motion: motion.clone(), slowest, fastest, mood }));
                        }
                    }
                }
            }
        }
        for (requested, options) in &option_sets {
            for bytes in many_random_bytes(20) {
                let scene = surprise_scene_of_kind(&bytes, options, *requested);
                assert_valid(&scene, options);
                let kind = kind_of(&scene);
                match requested {
                    SurpriseKind::Any => {
                        if options.motion.as_ref().is_some_and(|motion| motion != &SegmentEffectType::Flicker) {
                            assert_ne!(kind, SurpriseKind::Live, "{options:?}");
                        }
                    }
                    SurpriseKind::Still => assert!(matches!(kind, SurpriseKind::Still | SurpriseKind::Evolving), "{options:?}"),
                    chosen => assert_eq!(kind, *chosen, "{options:?}"),
                }
                let (palettes, motion) = parts(&scene);
                if let (Some(chosen), Some((motion, _))) = (&options.motion, &motion) {
                    match (requested, chosen) {
                        (SurpriseKind::Moving, SegmentEffectType::None | SegmentEffectType::Flicker) | (_, SegmentEffectType::Flicker) => {}
                        (SurpriseKind::Still, _) => {}
                        _ => assert_eq!(motion, chosen, "{requested:?} {options:?}"),
                    }
                }
                for colors in &palettes {
                    match options.colors {
                        SurpriseColors::Scheme { scheme } => assert!(follows_scheme(colors, scheme), "{options:?}: {colors:?}"),
                        _ => assert!(SCHEMES.iter().any(|&scheme| follows_scheme(colors, scheme)), "{colors:?}"),
                    }
                }
                if let SurpriseColors::BaseColor { hue, saturation } = options.colors {
                    assert_eq!((palettes[0][0][0], palettes[0][0][1]), (hue, saturation), "{options:?}");
                }
                if let SceneSettings::Design(design) = &scene {
                    if let SurpriseColors::Scheme { scheme } = options.colors {
                        assert_eq!(design.color_choice, Some(scheme));
                    }
                }
            }
        }
    }

    #[test]
    fn a_chosen_flicker_is_never_used() {
        let options = SurpriseOptions { motion: Some(SegmentEffectType::Flicker), ..SurpriseOptions::default() };
        for bytes in many_random_bytes(500) {
            for kind in [SurpriseKind::Any, SurpriseKind::Moving, SurpriseKind::Still, SurpriseKind::Evolving, SurpriseKind::Live] {
                let scene = surprise_scene_of_kind(&bytes, &options, kind);
                assert_ne!(parts(&scene).1.map(|(motion, _)| motion), Some(SegmentEffectType::Flicker));
            }
        }
    }

    #[test]
    fn calm_motions_come_most_often_and_a_calm_mood_has_only_calm_ones() {
        let calm_motions = [SegmentEffectType::Breathe, SegmentEffectType::Circulating, SegmentEffectType::None];
        let calm = many_random_bytes(5000).filter(|bytes| calm_motions.contains(&surprise(bytes).motion)).count();
        assert!(calm > 3000, "{calm}");
        let calm_options = SurpriseOptions { mood: SurpriseMood::Calm, ..SurpriseOptions::default() };
        for bytes in many_random_bytes(500) {
            for kind in [SurpriseKind::Still, SurpriseKind::Moving, SurpriseKind::Evolving] {
                let (_, motion) = parts(&surprise_scene_of_kind(&bytes, &calm_options, kind));
                assert!(calm_motions.contains(&motion.unwrap().0), "{kind:?}");
            }
        }
    }

    #[test]
    fn an_evolving_surprise_drifts_through_neighboring_palettes() {
        let options = SurpriseOptions::default();
        for bytes in many_random_bytes(200) {
            let SceneSettings::Evolving(drift) = surprise_scene_of_kind(&bytes, &options, SurpriseKind::Evolving) else { panic!() };
            let EvolvingSettings::Drift { palettes, .. } = &drift else { panic!() };
            assert!((4..=6).contains(&palettes.len()));
            for pair in palettes.windows(2) {
                assert!((20..=40).contains(&hue_distance(pair[0][0][0], pair[1][0][0])), "{palettes:?}");
            }
            assert!(drift.evolution().repeats);
        }
    }

    #[test]
    fn options_are_read_with_defaults_for_what_is_missing() {
        let options: SurpriseOptions = serde_json::from_value(serde_json::json!({
            "colors": { "choice": "base_color", "hue": 30, "saturation": 80 }
        })).unwrap();
        assert_eq!(options, SurpriseOptions {
            colors: SurpriseColors::BaseColor { hue: 30, saturation: 80 }, ..SurpriseOptions::default()
        });
        let scheme: SurpriseOptions = serde_json::from_value(serde_json::json!({
            "colors": { "choice": "scheme", "scheme": "opposite_hues" }, "motion": "chasing", "slowest": 2, "fastest": 9, "mood": "vivid"
        })).unwrap();
        assert_eq!(scheme.motion, Some(SegmentEffectType::Chasing));
        assert_eq!(serde_json::from_value::<SurpriseOptions>(serde_json::json!({})).unwrap(), SurpriseOptions::default());
    }
}
