//! Finds the kick, snare and hi-hat by where in the spectrum the sound suddenly grows.
use super::beat_detection::{GraphStep, HitDetector};
use super::detect_settings::DetectSettings;

/// The deep thump of a kick, in Hz.
const KICK: (f32, f32) = (30.0, 125.0);
/// The skin and the rattle of a snare. Both have to sound.
const SNARE_BODY: (f32, f32) = (150.0, 450.0);
const SNARE_RATTLE: (f32, f32) = (1500.0, 6000.0);
const HI_HAT: (f32, f32) = (7000.0, 15000.0);
/// The beater of a kick clicks a little, unlike a bass guitar. Shares of the thump.
const LEAST_CLICK: f32 = 0.02;
/// Below this share of the thump, the rattle is only that click.
const LEAST_RATTLE: f32 = 0.5;
/// The skin of a snare and the thump of a kick are neighbors, so the stronger one decides.
const LEAST_THUMP: f32 = 0.8;
/// A hi-hat has no skin. The share of the rattle that a snare needs.
const LEAST_BODY: f32 = 0.15;
/// A snare also hisses. A hi-hat hisses at least this much more than it rattles.
const LEAST_HISS: f32 = 2.0;
/// Long notes and noise seem to grow and shrink a little. Real hits grow by more of their level.
const LEAST_THUMP_GROWTH: f32 = 0.35;
const LEAST_DRUM_GROWTH: f32 = 0.5;
/// Less than this share of the whole sound is not a hit in it.
const LEAST_SHARE_OF_SOUND: f32 = 0.002;
/// Hits below these shares of the loudest recent kick, snare and hi-hat are not hits, as each
/// drum leaves a little sound where the others are.
const SMALLEST_HIT_SHARES: [f32; 3] = [0.35, 0.3, 0.08];

/// How suddenly each part of the drums grew in one step.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DrumGrowth {
    pub thump: f32,
    pub body: f32,
    pub rattle: f32,
    pub hiss: f32,
}

impl DrumGrowth {
    /// `drums` holds only the short, hard sounds. The thump of a kick is a low tone, which that
    /// split counts partly as melody, so it is measured in the whole sound.
    pub fn between(last: &[f32], now: &[f32], last_drums: &[f32], drums: &[f32], bin_width: f32) -> Self {
        let least = LEAST_SHARE_OF_SOUND * now.iter().sum::<f32>();
        let growth = |last: &[f32], now: &[f32], (lowest, highest): (f32, f32), least_growth: f32| {
            let first = (lowest / bin_width).ceil().max(1.0) as usize;
            let end = ((highest / bin_width).ceil() as usize).min(now.len());
            let growth: f32 = (first..end).map(|bin| (now[bin] - last[bin]).max(0.0)).sum();
            if growth < least || growth < least_growth * now[first..end].iter().sum::<f32>() { 0.0 } else { growth }
        };
        Self {
            thump: growth(last, now, KICK, LEAST_THUMP_GROWTH),
            body: growth(last_drums, drums, SNARE_BODY, LEAST_DRUM_GROWTH),
            rattle: growth(last_drums, drums, SNARE_RATTLE, LEAST_DRUM_GROWTH),
            hiss: growth(last_drums, drums, HI_HAT, LEAST_DRUM_GROWTH),
        }
    }

    /// How much this looks like a kick, a snare and a hi-hat.
    fn onsets(self) -> [f32; 3] {
        let is_kick = self.rattle + self.hiss >= LEAST_CLICK * self.thump && self.thump >= LEAST_THUMP * self.body;
        let is_snare = self.rattle >= LEAST_RATTLE * self.thump && self.body >= LEAST_BODY * self.rattle;
        let is_hi_hat = self.hiss >= LEAST_HISS * self.rattle;
        [
            if is_kick { self.thump } else { 0.0 },
            if is_snare { (self.body * self.rattle).sqrt() } else { 0.0 },
            if is_hi_hat { self.hiss } else { 0.0 },
        ]
    }
}

pub struct DrumDetector {
    hits: HitDetector,
    graph: [GraphStep; 3],
}

impl DrumDetector {
    pub fn new(step_seconds: f64) -> Self {
        Self { hits: HitDetector::new(step_seconds), graph: Default::default() }
    }

    /// The times of a new kick, snare and hi-hat. `seconds` is the end of this step.
    pub fn add(&mut self, growth: DrumGrowth, seconds: f64, settings: &DetectSettings) -> [Option<f64>; 3] {
        let drums = [settings.kick, settings.snare, settings.hi_hat];
        let gap_seconds = f64::from(settings.hit_gap_milliseconds) / 1000.0;
        let mut hits = self.hits.add_drums(growth.onsets(), seconds, drums.map(|drum| drum.threshold), gap_seconds, SMALLEST_HIT_SHARES);
        self.graph = self.hits.graph();
        for ((hit, step), drum) in hits.iter_mut().zip(&mut self.graph).zip(drums) {
            if !drum.enabled {
                *hit = None;
                step.is_beat = false;
            }
        }
        hits
    }

    /// How the graph shows the kick, snare and hi-hat of the step before.
    pub fn graph(&self) -> [GraphStep; 3] {
        self.graph
    }
}
