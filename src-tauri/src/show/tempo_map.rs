/// The fastest tempo that is believed, in beats per minute.
const FASTEST_TEMPO: f64 = 10_000.0;

/// A part of the song where the samples from `start_sample` to `end_sample` hold the beats from
/// `start_beat` to `end_beat`.
#[derive(Debug, Clone, Copy)]
pub struct TempoRegion {
    pub start_sample: f64,
    pub end_sample: f64,
    pub start_beat: f64,
    pub end_beat: f64,
}

/// Turns beats into seconds, also when the tempo changes.
#[derive(Debug, Clone, PartialEq)]
pub struct TempoMap {
    /// The beat where a section starts, its time in seconds and its seconds per beat, by beat.
    sections: Vec<(f64, f64, f64)>,
}

fn is_valid_tempo(beats_per_minute: f64) -> bool {
    beats_per_minute.is_finite() && beats_per_minute > 0.0 && beats_per_minute <= FASTEST_TEMPO
}

impl TempoMap {
    pub fn constant(beats_per_minute: f64) -> Result<Self, String> {
        Self::with_changes(beats_per_minute, Vec::new())
    }

    /// `changes` holds the beat of each change and the new tempo. Invalid ones are left out.
    pub fn with_changes(beats_per_minute: f64, mut changes: Vec<(f64, f64)>) -> Result<Self, String> {
        if !is_valid_tempo(beats_per_minute) {
            return Err("The map has no valid tempo".to_string());
        }
        changes.retain(|&(beat, tempo)| beat.is_finite() && beat >= 0.0 && is_valid_tempo(tempo));
        changes.sort_by(|first, second| first.0.total_cmp(&second.0));
        let mut sections = vec![(0.0, 0.0, 60.0 / beats_per_minute)];
        for (beat, tempo) in changes {
            let &(section_beat, section_seconds, seconds_per_beat) = sections.last().expect("there is a first section");
            if beat == section_beat {
                sections.last_mut().expect("there is a first section").2 = 60.0 / tempo;
            } else {
                sections.push((beat, section_seconds + (beat - section_beat) * seconds_per_beat, 60.0 / tempo));
            }
        }
        Ok(Self { sections })
    }

    /// From regions of samples, as newer maps describe the tempo. Before and after them the
    /// nearest region's tempo continues. Invalid regions are left out.
    pub fn from_regions(mut regions: Vec<TempoRegion>, samples_per_second: f64) -> Option<Self> {
        if !(samples_per_second.is_finite() && samples_per_second > 0.0) {
            return None;
        }
        regions.retain(|region| {
            [region.start_sample, region.end_sample, region.start_beat, region.end_beat].iter().all(|value| value.is_finite())
                && region.end_sample > region.start_sample && region.end_beat > region.start_beat
                && is_valid_tempo(60.0 * (region.end_beat - region.start_beat) * samples_per_second / (region.end_sample - region.start_sample))
        });
        regions.sort_by(|first, second| first.start_beat.total_cmp(&second.start_beat));
        let sections: Vec<_> = regions.iter()
            .map(|region| (
                region.start_beat,
                region.start_sample / samples_per_second,
                (region.end_sample - region.start_sample) / samples_per_second / (region.end_beat - region.start_beat),
            ))
            .collect();
        (!sections.is_empty()).then_some(Self { sections })
    }

    pub fn seconds(&self, beat: f64) -> f64 {
        let index = self.sections.partition_point(|section| section.0 <= beat).saturating_sub(1);
        let (section_beat, section_seconds, seconds_per_beat) = self.sections[index];
        section_seconds + (beat - section_beat) * seconds_per_beat
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_constant_tempo_and_changes() {
        let constant = TempoMap::constant(120.0).unwrap();
        assert_eq!([0.0, 1.0, 1000.0].map(|beat| constant.seconds(beat)), [0.0, 0.5, 500.0]);

        let changing = TempoMap::with_changes(120.0, vec![(8.0, 60.0), (4.0, 240.0), (0.0, 120.0), (2.0, f64::NAN), (3.0, -5.0)]).unwrap();
        assert_eq!([2.0, 4.0, 6.0, 8.0, 10.0].map(|beat| changing.seconds(beat)), [1.0, 2.0, 2.5, 3.0, 5.0]);
        assert!(TempoMap::constant(0.0).is_err());
        assert!(TempoMap::constant(f64::INFINITY).is_err());
    }

    #[test]
    fn regions_of_samples() {
        let region = |start_sample, end_sample, start_beat, end_beat| TempoRegion { start_sample, end_sample, start_beat, end_beat };
        // 120 BPM for 4 beats from 1 second on, then 60 BPM
        let tempo = TempoMap::from_regions(vec![region(132300.0, 220500.0, 4.0, 8.0), region(44100.0, 132300.0, 0.0, 4.0)], 44100.0).unwrap();
        assert_eq!([0.0, 2.0, 4.0, 6.0, 10.0].map(|beat| tempo.seconds(beat)), [1.0, 2.0, 3.0, 4.0, 6.0]);
        assert!(TempoMap::from_regions(vec![region(10.0, 5.0, 0.0, 4.0)], 44100.0).is_none());
        assert!(TempoMap::from_regions(vec![region(0.0, 44100.0, 0.0, 4.0)], 0.0).is_none());
    }
}
