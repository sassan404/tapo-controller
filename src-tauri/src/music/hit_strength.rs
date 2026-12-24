//! Tells how strong a hit is, compared with the strongest recent one of its kind.
use std::collections::VecDeque;

/// How far back the sound before the hit is looked for.
const BEFORE_SECONDS: f32 = 0.09;
/// A hit is found before it is at its loudest, so it can still grow for this long.
const GROWS_SECONDS: f32 = 0.05;
/// How fast a strong hit is forgotten, so that a quieter song gets its full range again.
const FORGETTING_SECONDS: f32 = 15.0;

pub struct HitStrength {
    step_seconds: f32,
    /// The levels of the last steps, the newest last.
    recent: VecDeque<f32>,
    strongest: f32,
    /// The level before the hit that may still grow, how far it rose, and for how long it may.
    growing: Option<(f32, f32, f32)>,
}

impl HitStrength {
    pub fn new(step_seconds: f32) -> Self {
        Self { step_seconds, recent: VecDeque::new(), strongest: 0.0, growing: None }
    }

    /// Adds the level of one step. Returns the strength of the last hit from 0 to 1, while it is
    /// new or grows.
    pub fn add(&mut self, level: f32, is_hit: bool) -> Option<f32> {
        self.strongest *= 0.5f32.powf(self.step_seconds / FORGETTING_SECONDS);
        self.recent.push_back(level);
        if self.recent.len() as f32 * self.step_seconds > BEFORE_SECONDS {
            self.recent.pop_front();
        }
        if is_hit {
            let before = self.recent.iter().copied().fold(f32::MAX, f32::min);
            self.growing = Some((before, 0.0, GROWS_SECONDS));
        }
        let (before, rise, left) = self.growing.as_mut()?;
        *rise = rise.max(level - *before);
        *left -= self.step_seconds;
        let (rise, is_over) = (*rise, *left <= 0.0);
        if is_over {
            self.growing = None;
        }
        self.strongest = self.strongest.max(rise);
        Some(if self.strongest > 0.0 { (rise / self.strongest).clamp(0.0, 1.0) } else { 0.0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: f32 = 0.0107;

    /// Hits over a steady sound, each found one step after it began.
    fn strengths(hits: &[f32], under: f32) -> Vec<f32> {
        let mut strength = HitStrength::new(STEP);
        hits.iter().map(|hit| {
            (0..40).filter_map(|step| {
                let level = under + if step < 20 { 0.0 } else { hit * (-(step as f32 - 21.0).abs() * 0.1).exp() };
                strength.add(level, step == 21)
            }).last().unwrap()
        }).collect()
    }

    #[test]
    fn a_hit_is_as_strong_as_it_rises_above_the_sound_before_it() {
        for under in [0.0, 0.3] {
            let found = strengths(&[0.8, 0.2, 0.4, 0.6], under);
            for (found, expected) in found.iter().zip([1.0, 0.25, 0.5, 0.75]) {
                assert!((found - expected).abs() < 0.07, "{found} instead of {expected} over {under}");
            }
        }
    }

    #[test]
    fn after_a_quieter_song_the_soft_hits_count_as_strong() {
        let mut hits = vec![0.8];
        hits.extend([0.1; 120]);
        let found = strengths(&hits, 0.0);
        assert!(found[1] < 0.2 && *found.last().unwrap() > 0.95, "{found:?}");
        assert_eq!(HitStrength::new(STEP).add(0.0, true), Some(0.0), "silence has no strength");
    }
}
