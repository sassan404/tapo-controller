//! Each live scene as a pure function of the time and a seed. The strip jumps from one frame to the
//! next instead of fading, so every scene moves slowly and changes each segment a little at a time.
use std::f32::consts::TAU;

use super::color_mixing::{mix, palette_at, random, scaled};
use super::live_scene_list::LiveScene;
use crate::segments::SegmentState;

/// The colors of every segment at this moment, in seconds since the scene started.
pub fn live_frame(scene: LiveScene, colors: &[SegmentState], seed: u64, seconds: f32, segment_count: usize) -> Vec<SegmentState> {
    if colors.is_empty() || segment_count == 0 {
        return vec![[0, 0, 0, 0]; segment_count];
    }
    let draw = match scene {
        LiveScene::Waves => waves,
        LiveScene::Twinkle => twinkle,
        LiveScene::Candle => candle,
        LiveScene::LavaLamp => lava_lamp,
        LiveScene::Aurora => aurora,
        LiveScene::Rain => rain,
    };
    (0..segment_count).map(|position| draw(colors, seed, seconds, position, segment_count)).collect()
}

/// From 0 at the first segment to almost 1 at the last.
fn along(position: usize, segment_count: usize) -> f32 {
    position as f32 / segment_count as f32
}

fn waves(colors: &[SegmentState], seed: u64, seconds: f32, position: usize, segment_count: usize) -> SegmentState {
    const COLORS_PER_SECOND: f32 = 0.15;
    const SWELLS_PER_SECOND: f32 = 0.05;
    let along = along(position, segment_count);
    let place = along * colors.len() as f32 - seconds * COLORS_PER_SECOND + random(seed, 0, 0) * colors.len() as f32;
    let swell = 0.8 + 0.2 * (TAU * (2.0 * along - seconds * SWELLS_PER_SECOND)).sin();
    scaled(palette_at(colors, place), swell)
}

fn twinkle(colors: &[SegmentState], seed: u64, seconds: f32, position: usize, _segment_count: usize) -> SegmentState {
    const BACKGROUND: f32 = 0.08;
    const PEAK: f32 = 0.9;
    const RISE_SECONDS: f32 = 1.6;
    const FALL_SECONDS: f32 = 2.4;
    let position = position as u64;
    // Each segment keeps its color, so that only its brightness changes
    let color = colors[(random(seed, 1, position) * colors.len() as f32) as usize % colors.len()];
    let period = 9.0 + 12.0 * random(seed, 2, position);
    let moment = (seconds + random(seed, 3, position) * period).rem_euclid(period);
    let envelope = if moment < RISE_SECONDS {
        moment / RISE_SECONDS
    } else if moment < RISE_SECONDS + FALL_SECONDS {
        1.0 - (moment - RISE_SECONDS) / FALL_SECONDS
    } else {
        0.0
    };
    scaled(color, BACKGROUND + (PEAK - BACKGROUND) * envelope)
}

fn candle(colors: &[SegmentState], seed: u64, seconds: f32, position: usize, segment_count: usize) -> SegmentState {
    let along = along(position, segment_count);
    // Three slow waves over the whole strip, and a small one of the segment's own, never harsh
    let mut glow = 0.72;
    for (wave, amount) in [(0u64, 0.08), (1, 0.06), (2, 0.04)] {
        let cycles_per_second = 0.08 + 0.22 * random(seed, 10, wave);
        let phase = TAU * random(seed, 11, wave);
        glow += amount * (TAU * cycles_per_second * seconds + phase + 1.5 * along * TAU).sin();
    }
    let own_cycles_per_second = 0.1 + 0.2 * random(seed, 12, position as u64);
    glow += 0.05 * (TAU * own_cycles_per_second * seconds + TAU * random(seed, 13, position as u64)).sin();
    let drift = 0.3 * (TAU * 0.02 * seconds).sin();
    let color = palette_at(colors, along * (colors.len() as f32 - 1.0) + drift);
    scaled(color, glow.clamp(0.5, 0.92))
}

fn lava_lamp(colors: &[SegmentState], seed: u64, seconds: f32, position: usize, segment_count: usize) -> SegmentState {
    const BLOB_COUNT: u64 = 4;
    let count = segment_count as f32;
    let background = colors[0];
    let mut parts = vec![(background, 0.25)];
    let mut covered = 0.0;
    for blob in 0..BLOB_COUNT {
        let cycles_per_second = 0.008 + 0.008 * random(seed, 20, blob);
        let center = count * (0.5 + 0.4 * (TAU * cycles_per_second * seconds + TAU * random(seed, 21, blob)).sin());
        let width = count * (0.09 + 0.05 * random(seed, 22, blob));
        let distance = (position as f32 + 0.5 - center) / width;
        let weight = (-distance * distance).exp();
        covered += weight;
        parts.push((colors[(blob as usize + 1) % colors.len()], weight));
    }
    scaled(mix(&parts), 0.3 + 0.65 * covered.min(1.0))
}

fn aurora(colors: &[SegmentState], seed: u64, seconds: f32, position: usize, segment_count: usize) -> SegmentState {
    let along = along(position, segment_count);
    let sway = 0.5 * (TAU * 0.03 * seconds + TAU * random(seed, 30, 0)).sin()
        + 0.3 * (TAU * 0.017 * seconds + TAU * random(seed, 31, 0)).sin();
    let color = palette_at(colors, along * (colors.len() as f32 - 1.0) + sway);
    let ripple = 0.2 * (TAU * 0.02 * seconds).sin();
    let curtain = 0.5 + 0.5 * (TAU * (3.0 * along + ripple - 0.04 * seconds)).sin();
    scaled(color, 0.3 + 0.65 * curtain.powf(1.5))
}

fn rain(colors: &[SegmentState], seed: u64, seconds: f32, position: usize, segment_count: usize) -> SegmentState {
    const SECONDS_BETWEEN_DROPS: f32 = 2.5;
    const SEGMENTS_PER_SECOND: f32 = 2.5;
    /// Segments over which a drop brightens in front, and fades behind.
    const FRONT: f32 = 3.0;
    const TAIL: f32 = 6.0;
    const BACKGROUND: f32 = 0.07;
    const PEAK: f32 = 0.9;
    let travel_seconds = (segment_count as f32 + FRONT + TAIL) / SEGMENTS_PER_SECOND;
    let background = palette_at(colors, along(position, segment_count) * (colors.len() as f32 - 1.0));
    let mut parts = vec![(background, 0.2)];
    let mut wetness = 0.0;
    let first_slot = ((seconds - travel_seconds) / SECONDS_BETWEEN_DROPS).floor() as i64 - 1;
    let last_slot = (seconds / SECONDS_BETWEEN_DROPS).floor() as i64;
    for slot in first_slot..=last_slot {
        let slot_number = slot as u64;
        if random(seed, 40, slot_number) >= 0.75 {
            continue;
        }
        let start = slot as f32 * SECONDS_BETWEEN_DROPS + 0.8 * SECONDS_BETWEEN_DROPS * random(seed, 41, slot_number);
        let age = seconds - start;
        if !(0.0..travel_seconds).contains(&age) {
            continue;
        }
        let head = age * SEGMENTS_PER_SECOND - FRONT;
        let behind_head = head - position as f32;
        let intensity = if behind_head < 0.0 { 1.0 + behind_head / FRONT } else { 1.0 - behind_head / TAIL };
        if intensity > 0.0 {
            // The strongest drop counts, as the fronts of two close drops would add up to a jump
            wetness = f32::max(wetness, intensity);
            let color = colors[(random(seed, 42, slot_number) * colors.len() as f32) as usize % colors.len()];
            // The drop's color takes over while it is still dim, where a change of hue hardly shows
            parts.push((color, 4.0 * intensity));
        }
    }
    scaled(mix(&parts), BACKGROUND + (PEAK - BACKGROUND) * wetness.min(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::color_mixing::to_rgb;
    use crate::color_names::color_name;
    use crate::music::flash_limit::FlashLimiter;
    use tokio::time::Instant;

    const NORTHERN_LIGHTS: [SegmentState; 4] = [[140, 90, 90, 0], [165, 100, 100, 0], [265, 80, 80, 0], [290, 70, 70, 0]];
    const SEGMENT_COUNT: usize = 50;
    const FRAME_SECONDS: f32 = 0.25;

    fn frames(scene: LiveScene, colors: &[SegmentState], seed: u64, seconds: f32) -> Vec<Vec<SegmentState>> {
        (0..(seconds / FRAME_SECONDS) as usize)
            .map(|number| live_frame(scene, colors, seed, number as f32 * FRAME_SECONDS, SEGMENT_COUNT))
            .collect()
    }

    #[test]
    fn the_same_seed_gives_the_same_frames_and_another_seed_others() {
        for scene in LiveScene::ALL {
            assert_eq!(frames(scene, &NORTHERN_LIGHTS, 7, 20.0), frames(scene, &NORTHERN_LIGHTS, 7, 20.0), "{scene:?}");
            assert_ne!(frames(scene, &NORTHERN_LIGHTS, 7, 20.0), frames(scene, &NORTHERN_LIGHTS, 8, 20.0), "{scene:?}");
        }
    }

    #[test]
    fn frames_stay_valid_for_any_colors_and_strip() {
        let palettes: [&[SegmentState]; 4] = [
            &NORTHERN_LIGHTS,
            &[[0, 100, 100, 0]],
            &[[359, 0, 0, 0], [0, 100, 100, 0]],
            &[[30, 60, 40, 0], [200, 100, 100, 0], [100, 50, 100, 0], [300, 100, 70, 0], [10, 20, 100, 0]],
        ];
        for scene in LiveScene::ALL {
            for colors in palettes {
                for segment_count in [1, 7, 50, 150] {
                    for seconds in [0.0, 0.25, 13.7, 600.0, 86_400.0] {
                        let frame = live_frame(scene, colors, 3, seconds, segment_count);
                        assert_eq!(frame.len(), segment_count);
                        assert!(frame.iter().all(|&[hue, saturation, brightness, last]|
                            hue < 360 && saturation <= 100 && brightness <= 100 && last == 0), "{scene:?}: {frame:?}");
                    }
                }
            }
            assert_eq!(live_frame(scene, &[], 3, 1.0, 5), vec![[0, 0, 0, 0]; 5]);
        }
    }

    #[test]
    fn every_scene_changes_over_time_and_lights_the_strip() {
        for scene in LiveScene::ALL {
            let frames = frames(scene, &NORTHERN_LIGHTS, 5, 30.0);
            assert_ne!(frames[0], frames[40], "{scene:?} stands still");
            let average_brightness = frames.iter().flatten().map(|state| f32::from(state[2])).sum::<f32>()
                / (frames.len() * SEGMENT_COUNT) as f32;
            assert!(average_brightness > 5.0, "{scene:?} is dark: {average_brightness}");
        }
    }

    /// The strip jumps between frames, so each segment changes only a little from one to the next.
    #[test]
    fn changes_between_frames_are_gentle() {
        for scene in LiveScene::ALL {
            for colors in [&NORTHERN_LIGHTS[..], &[[0, 100, 100, 0], [120, 100, 100, 0], [240, 100, 100, 0]]] {
                let frames = frames(scene, colors, 11, 120.0);
                let largest_brightness_step = frames.windows(2)
                    .flat_map(|pair| pair[0].iter().zip(&pair[1]).map(|(before, after)| before[2].abs_diff(after[2])))
                    .max().unwrap();
                // How much the red, green or blue light of a segment changes, from 0 to 1
                let largest_light_step = frames.windows(2)
                    .flat_map(|pair| pair[0].iter().zip(&pair[1]).map(|(&before, &after)| {
                        to_rgb(before).iter().zip(to_rgb(after)).map(|(first, second)| (first - second).abs()).fold(0.0, f32::max)
                    }))
                    .fold(0.0, f32::max);
                // A drop has to move, so its soft front brightens a segment by about a quarter per frame
                let (brightness_limit, light_limit) = if scene == LiveScene::Rain { (25, 0.3) } else { (15, 0.2) };
                assert!(largest_brightness_step <= brightness_limit, "{scene:?}: brightness step {largest_brightness_step}");
                assert!(largest_light_step <= light_limit, "{scene:?}: light step {largest_light_step}");
            }
        }
    }

    /// The flash limit never has to hold anything back, so the scene is shown as it is drawn.
    /// Twinkle, Candle and Rain change most, and the others are checked as well.
    #[test]
    fn every_scene_stays_within_the_flash_limit() {
        for scene in [LiveScene::Twinkle, LiveScene::Candle, LiveScene::Rain, LiveScene::Waves, LiveScene::LavaLamp, LiveScene::Aurora] {
            for seed in [1, 2, 3] {
                let start = Instant::now();
                let mut limiter = FlashLimiter::default();
                for (number, frame) in frames(scene, &[[45, 10, 100, 0], [0, 0, 100, 0]], seed, 120.0).into_iter().enumerate() {
                    let mut limited = frame.clone();
                    limiter.limit(&mut limited, start + std::time::Duration::from_secs_f32(number as f32 * FRAME_SECONDS));
                    assert_eq!(limited, frame, "{scene:?}, seed {seed}, frame {number}");
                }
            }
        }
    }

    #[test]
    fn twinkle_lights_single_segments_on_a_dim_background() {
        for frame in frames(LiveScene::Twinkle, &NORTHERN_LIGHTS, 9, 60.0) {
            let dim = frame.iter().filter(|state| state[2] <= 10).count();
            assert!(dim >= SEGMENT_COUNT / 3, "{dim} dim segments");
        }
    }

    #[test]
    fn candle_stays_warm_and_never_harsh() {
        let fireplace = [[18, 100, 100, 0], [30, 100, 100, 0], [10, 100, 80, 0]];
        for state in frames(LiveScene::Candle, &fireplace, 4, 120.0).into_iter().flatten() {
            assert!((40..=92).contains(&state[2]), "{state:?}");
            assert!(["red", "orange", "dark red", "dark orange"].contains(&color_name(state[0], state[1], state[2]).as_str()), "{state:?}");
        }
    }

    #[test]
    fn rain_drops_fall_along_the_strip() {
        // A drop's brightest segment moves further along from frame to frame
        let frames = frames(LiveScene::Rain, &[[200, 80, 100, 0]], 2, 60.0);
        let moving_forward = frames.windows(2)
            .filter(|pair| {
                let brightest = |frame: &Vec<SegmentState>| frame.iter().enumerate().max_by_key(|(_, state)| state[2]).map(|(position, _)| position);
                brightest(&pair[1]) > brightest(&pair[0])
            })
            .count();
        assert!(moving_forward > frames.len() / 3, "{moving_forward} of {}", frames.len());
    }
}
