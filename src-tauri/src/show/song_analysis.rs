use std::io::Cursor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use rodio::{Decoder, Source};

use crate::music::beat_detection::{strongest_beat_length, BeatLength};
use crate::music::note_analysis::{key_and_mood, strongest_note, ChromaAnalyzer};
use crate::music::sound_analysis::{SoundAnalyzer, STEP_LENGTH};

/// Songs are analyzed at no more than this rate, which is plenty for beats and saves half the work.
const HIGHEST_ANALYZED_RATE: u32 = 32_000;
/// When a song has no clear beat, its lights change at this pace.
const BEAT_SECONDS_WITHOUT_TEMPO: f64 = 0.5;
const BEATS_PER_BAR: usize = 4;
/// Sections are made of blocks of this many bars, as music usually changes after 4 or 8 bars.
const BARS_PER_BLOCK: usize = 4;
const SHORTEST_SECTION_BLOCKS: usize = 2;
/// How different two sections may be and still count as alike, from 0 to about 1.
const ALIKE_DIFFERENCE: f32 = 0.15;
/// How far a beat may move from the steady grid towards the onset it lies near, as a share of a beat.
const BEAT_SEARCH_SHARE: f64 = 0.1;
/// A strong moment is at least this much stronger than a typical beat.
const STRONG_ONSET: f32 = 1.6;
const BEATS_BETWEEN_STRONG_MOMENTS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Intensity {
    Quiet,
    Medium,
    Loud,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// The first beat, and the beat after the last one.
    pub start_beat: usize,
    pub end_beat: usize,
    pub intensity: Intensity,
    /// Sections that sound alike share a number.
    pub kind: usize,
    /// The tonic pitch class and whether it is minor.
    pub key: Option<(u8, bool)>,
    /// From -1 (cool) to 1 (warm).
    pub mood: f32,
}

/// What an automatic show needs to know about a song.
#[derive(Debug, Clone, PartialEq)]
pub struct SongAnalysis {
    pub length_seconds: f64,
    /// `None` when the song has no clear beat.
    pub beats_per_minute: Option<f64>,
    /// When each beat is heard.
    pub beats: Vec<f64>,
    /// How loud each beat is, from 0 to 1 compared with the loud parts of the song.
    pub beat_loudness: Vec<f32>,
    /// How sharply each beat starts, around 1 for a typical one.
    pub beat_strength: Vec<f32>,
    pub sections: Vec<Section>,
    /// Beats that stand out, such as the first beat of a drop.
    pub strong_beats: Vec<usize>,
    /// The strongest note between each beat and the next.
    pub beat_notes: Vec<Option<u8>>,
    /// Tells songs apart, so that the same song gives the same show.
    pub fingerprint: u64,
}

/// What the analysis measures every 10 milliseconds or so.
struct Step {
    volume: f32,
    bass: f32,
    high: f32,
    onset: f32,
}

/// Something that can be told about progress from 0 to 1, and asked to stop.
pub struct AnalysisControl<'control> {
    pub cancelled: &'control AtomicBool,
    pub progress: &'control mut dyn FnMut(f32),
}

pub const CANCELLED: &str = "Cancelled";

/// Decodes a song file and studies all of it.
pub fn analyze_song(song: Arc<[u8]>, song_kind: &str, control: AnalysisControl) -> Result<SongAnalysis, String> {
    let fingerprint = fingerprint(&song);
    let byte_length = song.len() as u64;
    let decoder = Decoder::builder()
        .with_data(Cursor::new(song))
        .with_byte_len(byte_length)
        .with_hint(song_kind)
        .build()
        .map_err(|error| format!("The song cannot be played: {error}"))?;
    let channel_count = usize::from(decoder.channels().get());
    let sample_rate = decoder.sample_rate().get();
    let total_seconds = decoder.total_duration().map(|length| length.as_secs_f64());
    analyze_samples(decoder, channel_count, sample_rate, total_seconds, fingerprint, control)
}

/// FNV-1a over the whole file.
fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

fn analyze_samples(
    samples: impl Iterator<Item = f32>,
    channel_count: usize,
    sample_rate: u32,
    total_seconds: Option<f64>,
    fingerprint: u64,
    control: AnalysisControl,
) -> Result<SongAnalysis, String> {
    let AnalysisControl { cancelled, progress } = control;
    // Neighboring samples are averaged to stay below the highest analyzed rate
    let merged_count = sample_rate.div_ceil(HIGHEST_ANALYZED_RATE).max(1) as usize;
    let analyzed_rate = sample_rate / merged_count as u32;
    let frame_length = channel_count.max(1) * merged_count;
    let step_seconds = STEP_LENGTH as f64 / f64::from(analyzed_rate);

    let mut analyzer = SoundAnalyzer::new(analyzed_rate);
    let mut chroma_analyzer = ChromaAnalyzer::new(analyzed_rate);
    let mut chroma_steps: Vec<(f64, [f32; 12])> = Vec::new();
    let mut steps = Vec::new();
    let mut mono = Vec::with_capacity(analyzed_rate as usize);
    let mut frame_sum = 0.0;
    let mut frame_position = 0;
    let mut analyzed_count: u64 = 0;
    for sample in samples {
        frame_sum += if sample.is_finite() { sample } else { 0.0 };
        frame_position += 1;
        if frame_position < frame_length {
            continue;
        }
        mono.push(frame_sum / frame_length as f32);
        (frame_sum, frame_position) = (0.0, 0);
        if mono.len() < analyzed_rate as usize {
            continue;
        }
        if cancelled.load(Ordering::Relaxed) {
            return Err(CANCELLED.to_string());
        }
        analyzed_count += mono.len() as u64;
        analyzer.push(&mono, |step| steps.push(Step {
            volume: step.loudness.volume, bass: step.loudness.bass, high: step.loudness.high, onset: step.onset,
        }));
        chroma_analyzer.push(&mono, |step| chroma_steps.push((step.seconds, step.chroma)));
        mono.clear();
        if let Some(total_seconds) = total_seconds.filter(|total| *total > 0.0) {
            progress(((analyzed_count as f64 / f64::from(analyzed_rate)) / total_seconds).min(0.99) as f32);
        }
    }
    analyzer.push(&mono, |step| steps.push(Step {
        volume: step.loudness.volume, bass: step.loudness.bass, high: step.loudness.high, onset: step.onset,
    }));
    chroma_analyzer.push(&mono, |step| chroma_steps.push((step.seconds, step.chroma)));
    analyzed_count += mono.len() as u64;
    let length_seconds = analyzed_count as f64 / f64::from(analyzed_rate.max(1));
    if steps.len() < 8 {
        return Err("The song is too short for a light show".to_string());
    }
    let analysis = study(&steps, step_seconds, length_seconds, fingerprint, &chroma_steps);
    progress(1.0);
    Ok(analysis)
}

fn percentile(values: &[f32], share: f32) -> f32 {
    let mut sorted: Vec<f32> = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    sorted.get(((sorted.len() as f32 - 1.0) * share).round() as usize).copied().unwrap_or(0.0)
}

fn mean(values: impl Iterator<Item = f32>) -> f32 {
    let (sum, count) = values.fold((0.0, 0), |(sum, count), value| (sum + value, count + 1));
    if count == 0 { 0.0 } else { sum / count as f32 }
}

/// Places beats on a steady grid that follows the onsets it passes.
fn find_beats(steps: &[Step], step_seconds: f64) -> (Option<f64>, Vec<f64>) {
    let onsets: Vec<f32> = steps.iter().map(|step| step.onset).collect();
    let (beats_per_minute, beat_steps) = match strongest_beat_length(&onsets, step_seconds) {
        BeatLength::Clear(beat_seconds) => (Some(60.0 / beat_seconds), beat_seconds / step_seconds),
        BeatLength::TooShort | BeatLength::Unclear => (None, BEAT_SECONDS_WITHOUT_TEMPO / step_seconds),
    };

    // The offset at which the grid passes the strongest onsets, up to but not including the next beat
    let whole_beat = (beat_steps.ceil() as usize).saturating_sub(1).max(1);
    let grid_strength = |offset: usize| -> f32 {
        (0..).map(|beat| (offset as f64 + beat as f64 * beat_steps).round() as usize)
            .take_while(|&step| step < onsets.len())
            .map(|step| onsets[step])
            .sum()
    };
    let offset = (0..whole_beat).max_by(|&first, &second| grid_strength(first).total_cmp(&grid_strength(second))).unwrap_or(0);

    let search = if beats_per_minute.is_some() { (beat_steps * BEAT_SEARCH_SHARE).round() as isize } else { 0 };
    let mut beats = Vec::new();
    // A beat at the very start of the song lies one step before the first one
    let mut expected = offset as f64;
    while expected - beat_steps >= -1.0 - 0.25 * beat_steps {
        expected -= beat_steps;
    }
    while expected.round() < onsets.len() as f64 {
        let center = expected.round() as isize;
        let nearest_peak = (center - search..=center + search)
            .filter(|&step| step >= 0 && (step as usize) < onsets.len())
            .max_by(|&first, &second| onsets[first as usize].total_cmp(&onsets[second as usize]))
            .unwrap_or(center);
        // Halfway, so that a single stray onset does not pull the grid away
        let beat = expected + 0.5 * (nearest_peak as f64 - expected);
        // A step's window ends one step after its center, where a new sound counts most
        beats.push(((beat + 1.0) * step_seconds).max(0.0));
        expected = beat + beat_steps;
    }
    (beats_per_minute, beats)
}

/// A bar's sound, to compare bars and sections.
fn sound_of(beat_loudness: &[f32], beat_bass: &[f32], beat_high: &[f32], beats: std::ops::Range<usize>) -> [f32; 3] {
    [
        mean(beat_loudness[beats.clone()].iter().copied()),
        mean(beat_bass[beats.clone()].iter().copied()),
        mean(beat_high[beats].iter().copied()),
    ]
}

fn difference(first: [f32; 3], second: [f32; 3]) -> f32 {
    first.iter().zip(second).map(|(first, second)| (first - second).abs()).fold(0.0, f32::max)
}

/// Cuts the beats into sections where the sound changes, and finds sections that are alike.
fn find_sections(beat_loudness: &[f32], beat_bass: &[f32], beat_high: &[f32]) -> Vec<Section> {
    let block_beats = BEATS_PER_BAR * BARS_PER_BLOCK;
    let beat_count = beat_loudness.len();
    let block_count = beat_count.div_ceil(block_beats);
    let block_sound = |block: usize| sound_of(beat_loudness, beat_bass, beat_high, block * block_beats..((block + 1) * block_beats).min(beat_count));

    let mut starts = vec![0];
    for block in 1..block_count {
        let blocks_since_start = block - starts.last().expect("there is a first start");
        if blocks_since_start >= SHORTEST_SECTION_BLOCKS && difference(block_sound(block - 1), block_sound(block)) > ALIKE_DIFFERENCE {
            starts.push(block);
        }
    }

    let mut kinds: Vec<[f32; 3]> = Vec::new();
    let quiet_below = 0.45;
    let loud_above = 0.75;
    starts.iter().enumerate()
        .map(|(number, &start_block)| {
            let start_beat = start_block * block_beats;
            let end_beat = starts.get(number + 1).map_or(beat_count, |&next| next * block_beats);
            let sound = sound_of(beat_loudness, beat_bass, beat_high, start_beat..end_beat);
            let kind = kinds.iter().position(|&kind_sound| difference(kind_sound, sound) <= ALIKE_DIFFERENCE).unwrap_or_else(|| {
                kinds.push(sound);
                kinds.len() - 1
            });
            let intensity = if sound[0] < quiet_below { Intensity::Quiet } else if sound[0] > loud_above { Intensity::Loud } else { Intensity::Medium };
            Section { start_beat, end_beat, intensity, kind, key: None, mood: 0.0 }
        })
        .collect()
}

fn chroma_between(chroma_steps: &[(f64, [f32; 12])], start: f64, end: f64) -> [f32; 12] {
    let mut sum = [0.0f32; 12];
    for (seconds, chroma) in chroma_steps {
        if *seconds > start && *seconds <= end {
            for (target, value) in sum.iter_mut().zip(chroma) {
                *target += *value;
            }
        }
    }
    sum
}

fn study(
    steps: &[Step],
    step_seconds: f64,
    length_seconds: f64,
    fingerprint: u64,
    chroma_steps: &[(f64, [f32; 12])],
) -> SongAnalysis {
    let (beats_per_minute, mut beats) = find_beats(steps, step_seconds);
    let step_of = |seconds: f64| ((seconds / step_seconds - 1.0).round().max(0.0) as usize).min(steps.len() - 1);
    let beat_steps = |number: usize, beats: &[f64]| {
        let start = step_of(beats[number]);
        let end = beats.get(number + 1).map_or(steps.len(), |&next| step_of(next)).max(start + 1).min(steps.len());
        start..end
    };

    // Leaves out silence at the start and the end
    let loud_volume = percentile(&steps.iter().map(|step| step.volume).collect::<Vec<_>>(), 0.95).max(f32::EPSILON);
    let is_audible = |number: usize, beats: &[f64]| mean(steps[beat_steps(number, beats)].iter().map(|step| step.volume)) > 0.03 * loud_volume;
    let first = (0..beats.len()).find(|&number| is_audible(number, &beats)).unwrap_or(beats.len());
    let last = (0..beats.len()).rev().find(|&number| is_audible(number, &beats)).map_or(first, |number| number + 1);
    beats = beats[first..last.max(first)].to_vec();

    let measure = |measured: fn(&Step) -> f32| -> Vec<f32> {
        (0..beats.len()).map(|number| mean(steps[beat_steps(number, &beats)].iter().map(measured))).collect()
    };
    let volumes = measure(|step| step.volume);
    let loud = percentile(&volumes, 0.9).max(f32::EPSILON);
    let beat_loudness: Vec<f32> = volumes.iter().map(|volume| (volume / loud).min(1.0)).collect();
    // Shares of the volume, so that they describe the sound and not its loudness
    let share = |measured: Vec<f32>| -> Vec<f32> {
        measured.iter().zip(&volumes).map(|(part, volume)| if *volume > 0.0 { (part / volume).min(1.0) } else { 0.0 }).collect()
    };
    let beat_bass = share(measure(|step| step.bass));
    let beat_high = share(measure(|step| step.high));

    // The strongest onset near each beat, compared with a typical beat
    let beat_onsets: Vec<f32> = beats.iter()
        .map(|&seconds| {
            let center = step_of(seconds);
            (center.saturating_sub(2)..=(center + 2).min(steps.len() - 1)).map(|step| steps[step].onset).fold(0.0, f32::max)
        })
        .collect();
    let typical = percentile(&beat_onsets, 0.5).max(f32::EPSILON);
    let beat_strength: Vec<f32> = beat_onsets.iter().map(|onset| onset / typical).collect();

    let mut sections = find_sections(&beat_loudness, &beat_bass, &beat_high);
    for section in &mut sections {
        let start = beats.get(section.start_beat).copied().unwrap_or(0.0);
        let end = beats.get(section.end_beat).copied().unwrap_or(length_seconds);
        let chroma = chroma_between(chroma_steps, start, end);
        let (key, mood) = key_and_mood(&chroma);
        section.key = key.map(|key| (key.tonic, key.minor));
        section.mood = mood;
    }
    let beat_notes: Vec<Option<u8>> = (0..beats.len())
        .map(|number| {
            let start = beats[number];
            let end = beats.get(number + 1).copied().unwrap_or(length_seconds);
            let chroma = chroma_between(chroma_steps, start, end);
            strongest_note(&chroma)
        })
        .collect();
    let mut strong_beats: Vec<usize> = Vec::new();
    let mut candidates: Vec<usize> = (0..beats.len())
        .filter(|&number| number >= BEATS_PER_BAR)
        .filter(|&number| {
            let before = mean(beat_loudness[number.saturating_sub(BEATS_PER_BAR)..number].iter().copied());
            let louder_now = beat_loudness[number] > 1.3 * before + 0.1;
            let starts_louder_section = sections.windows(2).any(|pair| {
                pair[1].start_beat == number && sound_rank(pair[1].intensity) > sound_rank(pair[0].intensity)
            });
            (beat_strength[number] >= STRONG_ONSET && louder_now) || starts_louder_section
        })
        .collect();
    candidates.sort_by(|&first, &second| beat_strength[second].total_cmp(&beat_strength[first]));
    for candidate in candidates {
        if strong_beats.iter().all(|&strong| strong.abs_diff(candidate) >= BEATS_BETWEEN_STRONG_MOMENTS) {
            strong_beats.push(candidate);
        }
    }
    strong_beats.sort();

    SongAnalysis {
        length_seconds, beats_per_minute, beats, beat_loudness, beat_strength,
        sections, strong_beats, beat_notes, fingerprint,
    }
}

fn sound_rank(intensity: Intensity) -> u8 {
    match intensity {
        Intensity::Quiet => 0,
        Intensity::Medium => 1,
        Intensity::Loud => 2,
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::f32::consts::TAU;

    pub const SAMPLE_RATE: u32 = 22050;

    /// Repeatable noise from -1 to 1.
    struct Noise(u32);

    impl Noise {
        fn next(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
            (self.0 >> 8) as f32 / (1 << 23) as f32 - 1.0
        }
    }

    /// A song at 120 BPM: 16 quiet bars of high clicks, 16 loud bars of low drums with a crash on
    /// the first beat, and both again.
    pub fn test_song() -> Vec<f32> {
        let beat_samples = SAMPLE_RATE as usize / 2;
        let bar_count = 64;
        let mut noise = Noise(3);
        (0..bar_count * 4 * beat_samples)
            .map(|position| {
                let beat = position / beat_samples;
                let is_loud = (beat / 64) % 2 == 1;
                let seconds = (position % beat_samples) as f32 / SAMPLE_RATE as f32;
                let decay = (1.0 - seconds / 0.12).max(0.0);
                let beat_sound = if is_loud {
                    0.6 * (seconds * 60.0 * TAU).sin() * decay + 0.2 * noise.next() * decay
                } else {
                    0.15 * (seconds * 3000.0 * TAU).sin() * decay
                };
                let crash = if is_loud && beat % 64 == 0 { 0.5 * noise.next() * (1.0 - seconds / 0.4).max(0.0) } else { 0.0 };
                // A steady pad, so that the music never stops between beats
                let pad = if is_loud { 0.15 } else { 0.03 } * (position as f32 * 220.0 / SAMPLE_RATE as f32 * TAU).sin();
                beat_sound + crash + pad
            })
            .collect()
    }

    /// A steady chord of these frequencies, for key and mood tests.
    pub fn chord_song(frequencies: &[f32], seconds: f32) -> Vec<f32> {
        let sample_count = (seconds * SAMPLE_RATE as f32) as usize;
        (0..sample_count).map(|position| {
            let seconds = position as f32 / SAMPLE_RATE as f32;
            frequencies.iter().map(|&frequency| (seconds * frequency * TAU).sin() * 0.2).sum()
        }).collect()
    }

    pub fn analyze(sound: Vec<f32>, cancelled: &AtomicBool, progress: &mut dyn FnMut(f32)) -> Result<SongAnalysis, String> {
        let seconds = sound.len() as f64 / f64::from(SAMPLE_RATE);
        analyze_samples(sound.into_iter(), 1, SAMPLE_RATE, Some(seconds), 7, AnalysisControl { cancelled, progress })
    }

    #[test]
    fn finds_the_beats_sections_and_strong_moments_of_a_song() {
        let mut reports = Vec::new();
        let analysis = analyze(test_song(), &AtomicBool::new(false), &mut |fraction| reports.push(fraction)).unwrap();
        assert!((analysis.beats_per_minute.unwrap() - 120.0).abs() < 2.4, "{:?}", analysis.beats_per_minute);
        assert!(analysis.beats.len().abs_diff(256) <= 2, "{} beats", analysis.beats.len());
        for &beat in &analysis.beats {
            let distance = (beat / 0.5).fract().min(1.0 - (beat / 0.5).fract()) * 0.5;
            assert!(distance < 0.04, "a beat {distance} s away from the music");
        }
        assert!((analysis.length_seconds - 128.0).abs() < 0.1);

        let summary: Vec<_> = analysis.sections.iter().map(|section| (section.start_beat, section.intensity, section.kind)).collect();
        assert_eq!(summary.len(), 4, "{summary:?}");
        let section_starts: Vec<f64> = analysis.sections.iter().map(|section| analysis.beats[section.start_beat]).collect();
        for (section_start, expected) in section_starts.iter().zip([0.0, 32.0, 64.0, 96.0]) {
            assert!((section_start - expected).abs() < 0.1, "{section_starts:?}");
        }
        assert_eq!(summary.iter().map(|(_, intensity, _)| *intensity).collect::<Vec<_>>(),
            [Intensity::Quiet, Intensity::Loud, Intensity::Quiet, Intensity::Loud]);
        assert_eq!((summary[0].2, summary[1].2), (summary[2].2, summary[3].2));
        assert_ne!(summary[0].2, summary[1].2);

        let strong_seconds: Vec<f64> = analysis.strong_beats.iter().map(|&beat| analysis.beats[beat]).collect();
        for drop in [32.0, 96.0] {
            assert!(strong_seconds.iter().any(|seconds| (seconds - drop).abs() < 0.1), "{strong_seconds:?}");
        }
        assert!(reports.windows(2).all(|pair| pair[0] <= pair[1]) && reports.last() == Some(&1.0), "{reports:?}");
    }

    #[test]
    fn cancelling_stops_the_analysis() {
        let cancelled = AtomicBool::new(true);
        assert_eq!(analyze(test_song(), &cancelled, &mut |_| {}), Err(CANCELLED.to_string()));
    }

    #[test]
    fn a_song_without_a_beat_still_gets_a_pace_and_silence_is_refused() {
        let hum: Vec<f32> = (0..SAMPLE_RATE as usize * 30).map(|position| 0.3 * (position as f32 * 220.0 / SAMPLE_RATE as f32 * TAU).sin()).collect();
        let analysis = analyze(hum, &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert_eq!(analysis.beats_per_minute, None);
        assert!(analysis.beats.len().abs_diff(60) <= 1);
        assert!(analysis.strong_beats.is_empty());
        assert!(analyze(vec![0.0; 100], &AtomicBool::new(false), &mut |_| {}).is_err());
    }

    #[test]
    fn a_song_file_is_decoded_and_the_same_bytes_give_the_same_analysis() {
        let song: Vec<f32> = test_song().into_iter().take(SAMPLE_RATE as usize * 20).collect();
        let mut wav = Vec::new();
        let data_length = (song.len() * 2) as u32;
        for part in [&b"RIFF"[..], &(36 + data_length).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &1u16.to_le_bytes(),
            &1u16.to_le_bytes(), &SAMPLE_RATE.to_le_bytes(), &(SAMPLE_RATE * 2).to_le_bytes(), &2u16.to_le_bytes(),
            &16u16.to_le_bytes(), b"data", &data_length.to_le_bytes()] {
            wav.extend_from_slice(part);
        }
        wav.extend(song.iter().flat_map(|sample| ((sample.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()));
        let wav: Arc<[u8]> = wav.into();
        let cancelled = AtomicBool::new(false);
        let analyze_file = || analyze_song(wav.clone(), "wav", AnalysisControl { cancelled: &cancelled, progress: &mut |_| {} }).unwrap();
        let first = analyze_file();
        assert!((first.beats_per_minute.unwrap() - 120.0).abs() < 2.4);
        assert_eq!(first, analyze_file());
        assert!(analyze_song(Arc::from(&b"not a song"[..]), "mp3", AnalysisControl { cancelled: &cancelled, progress: &mut |_| {} }).is_err());
    }

    #[test]
    fn chord_sections_get_their_key_mood_and_beat_notes() {
        let major = analyze(chord_song(&[261.63, 329.63, 392.0], 3.0), &AtomicBool::new(false), &mut |_| {}).unwrap();
        let section = major.sections.first().expect("a section");
        assert_eq!(section.key, Some((0, false)), "{:?}", major.sections);
        assert!(section.mood > 0.2, "major mood {}", section.mood);
        assert!(major.beat_notes.iter().flatten().any(|&note| matches!(note, 0 | 4 | 7)),
            "{:?}", major.beat_notes);

        let minor = analyze(chord_song(&[261.63, 311.13, 392.0], 3.0), &AtomicBool::new(false), &mut |_| {}).unwrap();
        let section = minor.sections.first().expect("a section");
        assert_eq!(section.key, Some((0, true)), "{:?}", minor.sections);
        assert!(section.mood < -0.2, "minor mood {}", section.mood);
    }
}
