use serde::{Deserialize, Serialize};

use super::sound_analysis::SoundLevels;
use crate::segments::SegmentState;

/// How bright the calm version of the colors is in silence, as a share of their brightness.
pub const CALM_BRIGHTNESS: f32 = 0.15;

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MusicStyle {
    /// Colors brighten on the beat and fade until the next.
    Pulse,
    /// The strip fills from the center as the music gets louder.
    Level,
    /// Colors drift, faster with livelier music.
    Flow,
    /// Bass at one end, high sounds at the other.
    Spectrum,
}

/// What a style needs for one moment.
pub struct StyleMoment<'moment> {
    pub palette: &'moment [SegmentState],
    pub levels: SoundLevels,
    /// From 1 at a beat to 0 before the next.
    pub pulse: f32,
    /// From 0 in silence to 1 while music plays.
    pub presence: f32,
    /// From 0 (gentle) to 1 (strong).
    pub strength: f32,
    /// How many segments the colors have drifted, for Flow.
    pub drift: f32,
}

/// Returns the color of every segment.
pub fn render(style: MusicStyle, moment: &StyleMoment) -> Vec<SegmentState> {
    let segment_count = moment.palette.len();
    // How bright the quiet parts stay
    let lowest = 1.0 - 0.85 * moment.strength.clamp(0.0, 1.0);
    let between = |share: f32| lowest + (1.0 - lowest) * share.clamp(0.0, 1.0);
    (0..segment_count)
        .map(|position| {
            let (color, share) = match style {
                MusicStyle::Pulse => (moment.palette[position], between(moment.pulse)),
                MusicStyle::Level => {
                    let half = segment_count as f32 / 2.0;
                    let distance = (position as f32 + 0.5 - half).abs() / half;
                    // The segment at the edge of the filled part is partly lit
                    let filled = ((moment.levels.volume - distance) * half).clamp(0.0, 1.0);
                    (moment.palette[position], between(filled))
                }
                MusicStyle::Flow => {
                    let shift = moment.drift.rem_euclid(segment_count as f32) as usize;
                    let color = moment.palette[(position + segment_count - shift) % segment_count];
                    (color, 1.0 - (1.0 - lowest) * 0.5 * (1.0 - moment.levels.volume))
                }
                MusicStyle::Spectrum => {
                    let along = position as f32 / (segment_count.max(2) - 1) as f32;
                    let SoundLevels { bass, middle, high, .. } = moment.levels;
                    let level = if along < 0.5 {
                        bass + (middle - bass) * along * 2.0
                    } else {
                        middle + (high - middle) * (along - 0.5) * 2.0
                    };
                    (moment.palette[position], between(level))
                }
            };
            let share = CALM_BRIGHTNESS + (share - CALM_BRIGHTNESS) * moment.presence.clamp(0.0, 1.0);
            let [hue, saturation, brightness, _] = color;
            // A lit color stays at 1 or more, as 0 means off
            let scaled = (f32::from(brightness) * share).round() as u16;
            [hue, saturation, if brightness == 0 { 0 } else { scaled.max(1) }, 0]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const STYLES: [MusicStyle; 4] = [MusicStyle::Pulse, MusicStyle::Level, MusicStyle::Flow, MusicStyle::Spectrum];

    fn rainbow() -> Vec<SegmentState> {
        (0..50).map(|position| [(position * 7) as u16, 100, 100, 0]).collect()
    }

    fn moment(palette: &[SegmentState], levels: SoundLevels, pulse: f32) -> StyleMoment<'_> {
        StyleMoment { palette, levels, pulse, presence: 1.0, strength: 1.0, drift: 0.0 }
    }

    fn brightness(colors: &[SegmentState]) -> Vec<u16> {
        colors.iter().map(|color| color[2]).collect()
    }

    #[test]
    fn pulse_brightens_on_the_beat_and_fades() {
        let palette = rainbow();
        let levels = SoundLevels::default();
        assert_eq!(render(MusicStyle::Pulse, &moment(&palette, levels, 1.0)), palette);
        assert!(brightness(&render(MusicStyle::Pulse, &moment(&palette, levels, 0.0))).iter().all(|&level| level == 15));
    }

    #[test]
    fn level_fills_from_the_center() {
        let palette = rainbow();
        let lit_count = |volume| brightness(&render(MusicStyle::Level, &moment(&palette, SoundLevels { volume, ..Default::default() }, 0.0)))
            .iter().filter(|&&level| level > 50).count();
        assert_eq!([0.0, 0.2, 0.6, 1.0].map(lit_count), [0, 10, 30, 50]);
        let half_full = brightness(&render(MusicStyle::Level, &moment(&palette, SoundLevels { volume: 0.5, ..Default::default() }, 0.0)));
        assert!(half_full[24] == 100 && half_full[25] == 100 && half_full[0] == 15 && half_full[49] == 15);
    }

    #[test]
    fn spectrum_puts_the_bass_at_the_start() {
        let palette = rainbow();
        let only_bass = SoundLevels { bass: 1.0, ..Default::default() };
        let levels = brightness(&render(MusicStyle::Spectrum, &moment(&palette, only_bass, 0.0)));
        assert!(levels[0] == 100 && levels[49] == 15 && levels[10] > levels[20], "{levels:?}");
    }

    #[test]
    fn flow_moves_the_colors_along() {
        let palette = rainbow();
        let mut drifted = moment(&palette, SoundLevels { volume: 1.0, ..Default::default() }, 0.0);
        drifted.drift = 3.7;
        let colors = render(MusicStyle::Flow, &drifted);
        assert_eq!((colors[3], colors[0]), (palette[0], palette[47]));
    }

    #[test]
    fn every_style_is_calm_and_dim_in_silence_and_keeps_dark_segments_dark() {
        let mut palette = rainbow();
        palette[7] = [0, 0, 0, 0];
        let loud = SoundLevels { volume: 1.0, bass: 1.0, middle: 1.0, high: 1.0 };
        for style in STYLES {
            for strength in [0.0, 1.0] {
                let silent = StyleMoment { presence: 0.0, strength, ..moment(&palette, loud, 1.0) };
                let levels = brightness(&render(style, &silent));
                assert_eq!(levels[7], 0, "{style:?}");
                assert!(levels.iter().enumerate().all(|(position, &level)| position == 7 || level == 15), "{style:?}");
            }
        }
    }

    #[test]
    fn no_strength_keeps_the_colors_full() {
        let palette = rainbow();
        for style in STYLES {
            let gentle = StyleMoment { strength: 0.0, ..moment(&palette, SoundLevels::default(), 0.0) };
            assert!(brightness(&render(style, &gentle)).iter().all(|&level| level == 100), "{style:?}");
        }
    }
}
