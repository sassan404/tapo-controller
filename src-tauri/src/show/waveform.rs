use std::io::Cursor;
use std::sync::Arc;
use rodio::{Decoder, Source};

/// How many loudness values the timeline gets per second of the song.
pub const WAVEFORM_POINTS_PER_SECOND: usize = 100;

/// The loudest sample in each hundredth of a second, from 0 to 1 compared with the loudest one.
pub fn waveform(song: Arc<[u8]>, song_kind: &str) -> Result<Vec<f32>, String> {
    let byte_length = song.len() as u64;
    let decoder = Decoder::builder()
        .with_data(Cursor::new(song))
        .with_byte_len(byte_length)
        .with_hint(song_kind)
        .build()
        .map_err(|error| format!("The song cannot be played: {error}"))?;
    let samples_per_point = (usize::from(decoder.channels().get()) * decoder.sample_rate().get() as usize / WAVEFORM_POINTS_PER_SECOND).max(1);
    Ok(peaks(decoder, samples_per_point))
}

fn peaks(samples: impl Iterator<Item = f32>, samples_per_point: usize) -> Vec<f32> {
    let mut points = Vec::new();
    let (mut loudest, mut count) = (0.0f32, 0);
    for sample in samples {
        loudest = loudest.max(if sample.is_finite() { sample.abs() } else { 0.0 });
        count += 1;
        if count == samples_per_point {
            points.push(loudest);
            (loudest, count) = (0.0, 0);
        }
    }
    if count > 0 {
        points.push(loudest);
    }
    let overall = points.iter().copied().fold(0.0, f32::max);
    if overall > 0.0 {
        points.iter_mut().for_each(|point| *point /= overall);
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peaks_are_scaled_to_the_loudest_one() {
        let samples = [0.1, -0.2, 0.05, 0.0, -0.4, f32::NAN, 0.3];
        assert_eq!(peaks(samples.into_iter(), 2), [0.5, 0.125, 1.0, 0.75]);
        assert_eq!(peaks([0.0; 4].into_iter(), 2), [0.0, 0.0]);
    }
}
