use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};
use serde::{Deserialize, Serialize};

use super::light_show::{thin_busy_moments, Action, Moment, StripPart};
use crate::segments::SegmentState;

pub const LARGEST_MIDI_BYTES: u64 = 10 * 1024 * 1024;
const MOST_TRACKS: usize = 256;
const MOST_NOTES: usize = 200_000;
const MICROSECONDS_PER_BEAT_AT_START: f64 = 500_000.0;
/// A part of the strip is cut into at most this many places for different notes.
const MOST_PLACES: usize = 10;

#[derive(Debug, Clone, PartialEq)]
struct Note {
    seconds: f64,
    key: u8,
    velocity: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MidiTrack {
    pub number: usize,
    pub name: String,
    pub note_count: usize,
    pub lowest_key: u8,
    pub highest_key: u8,
}

/// The notes of a MIDI file, by track.
#[derive(Debug, Clone, PartialEq)]
pub struct MidiNotes {
    notes_by_track: Vec<Vec<Note>>,
    pub tracks: Vec<MidiTrack>,
}

/// Which part of the strip a track lights, and in which color.
#[derive(Debug, Clone, Deserialize)]
pub struct TrackAssignment {
    pub track: usize,
    pub part: StripPart,
    pub color: SegmentState,
}

/// Turns ticks into seconds, also when the tempo changes.
struct TickClock {
    ticks_per_beat: Option<f64>,
    /// For files timed in frames.
    seconds_per_tick: f64,
    /// The tick of each tempo change and the microseconds per beat from it on, by tick.
    tempo_changes: Vec<(u64, f64)>,
}

impl TickClock {
    fn seconds(&self, tick: u64) -> f64 {
        let Some(ticks_per_beat) = self.ticks_per_beat else { return tick as f64 * self.seconds_per_tick };
        let mut seconds = 0.0;
        let (mut last_tick, mut microseconds_per_beat) = (0, MICROSECONDS_PER_BEAT_AT_START);
        for &(change_tick, new_microseconds_per_beat) in self.tempo_changes.iter().take_while(|(change_tick, _)| *change_tick <= tick) {
            seconds += (change_tick - last_tick) as f64 * microseconds_per_beat / ticks_per_beat / 1_000_000.0;
            (last_tick, microseconds_per_beat) = (change_tick, new_microseconds_per_beat);
        }
        seconds + (tick - last_tick) as f64 * microseconds_per_beat / ticks_per_beat / 1_000_000.0
    }
}

/// Reads the notes of a MIDI file, which is treated as untrusted.
pub fn read_midi(bytes: &[u8]) -> Result<MidiNotes, String> {
    if bytes.len() as u64 > LARGEST_MIDI_BYTES {
        return Err("The notes file is too large".to_string());
    }
    let smf = Smf::parse(bytes).map_err(|error| format!("This is not a notes file that can be read: {error}"))?;
    if smf.tracks.len() > MOST_TRACKS {
        return Err(format!("The notes file has more than {MOST_TRACKS} tracks"));
    }

    let mut tempo_changes = Vec::new();
    for track in &smf.tracks {
        let mut tick: u64 = 0;
        for event in track {
            tick += u64::from(event.delta.as_int());
            if let TrackEventKind::Meta(MetaMessage::Tempo(microseconds_per_beat)) = event.kind {
                if microseconds_per_beat.as_int() > 0 {
                    tempo_changes.push((tick, f64::from(microseconds_per_beat.as_int())));
                }
            }
        }
    }
    tempo_changes.sort_by_key(|&(tick, _)| tick);
    let clock = match smf.header.timing {
        Timing::Metrical(ticks_per_beat) if ticks_per_beat.as_int() > 0 =>
            TickClock { ticks_per_beat: Some(f64::from(ticks_per_beat.as_int())), seconds_per_tick: 0.0, tempo_changes },
        Timing::Timecode(frames_per_second, ticks_per_frame) if ticks_per_frame > 0 =>
            TickClock { ticks_per_beat: None, seconds_per_tick: 1.0 / (f64::from(frames_per_second.as_f32()) * f64::from(ticks_per_frame)), tempo_changes },
        _ => return Err("The notes file has no valid timing".to_string()),
    };

    let mut note_count = 0;
    let mut notes_by_track = Vec::new();
    let mut tracks = Vec::new();
    for (number, track) in smf.tracks.iter().enumerate() {
        let mut tick: u64 = 0;
        let mut name = String::new();
        let mut notes = Vec::new();
        for event in track {
            tick += u64::from(event.delta.as_int());
            match event.kind {
                TrackEventKind::Meta(MetaMessage::TrackName(bytes)) if name.is_empty() => {
                    name = String::from_utf8_lossy(bytes).chars().filter(|character| !character.is_control()).take(60).collect();
                }
                TrackEventKind::Midi { message: MidiMessage::NoteOn { key, vel }, .. } if vel.as_int() > 0 => {
                    note_count += 1;
                    if note_count > MOST_NOTES {
                        return Err(format!("The notes file has more than {MOST_NOTES} notes"));
                    }
                    notes.push(Note { seconds: clock.seconds(tick), key: key.as_int(), velocity: vel.as_int() });
                }
                _ => {}
            }
        }
        if !notes.is_empty() {
            tracks.push(MidiTrack {
                number,
                name: if name.trim().is_empty() { format!("Track {}", number + 1) } else { name },
                note_count: notes.len(),
                lowest_key: notes.iter().map(|note| note.key).min().unwrap_or(0),
                highest_key: notes.iter().map(|note| note.key).max().unwrap_or(0),
            });
        }
        notes_by_track.push(notes);
    }
    if tracks.is_empty() {
        return Err("The notes file has no notes".to_string());
    }
    Ok(MidiNotes { notes_by_track, tracks })
}

/// Turns the notes of the chosen tracks into moments, with higher notes further along their part
/// of the strip, moved by `shift_seconds` to match the recording.
pub fn moments_from_notes(notes: &MidiNotes, assignments: &[TrackAssignment], shift_seconds: f64, length_seconds: f64) -> Vec<Moment> {
    let mut moments = Vec::new();
    for assignment in assignments {
        let (Some(track_notes), Some(track)) = (notes.notes_by_track.get(assignment.track), notes.tracks.iter().find(|track| track.number == assignment.track)) else {
            continue;
        };
        let StripPart { start, end } = assignment.part;
        if !(start.is_finite() && end.is_finite() && 0.0 <= start && start < end && end <= 1.0) {
            continue;
        }
        let key_range = usize::from(track.highest_key - track.lowest_key) + 1;
        let place_count = key_range.min(MOST_PLACES);
        let place_width = (end - start) / place_count as f32;
        for note in track_notes {
            let seconds = note.seconds + shift_seconds;
            if !(0.0..=length_seconds).contains(&seconds) {
                continue;
            }
            let place = usize::from(note.key - track.lowest_key) * place_count / key_range;
            moments.push(Moment {
                seconds,
                part: StripPart { start: start + place as f32 * place_width, end: start + (place + 1) as f32 * place_width },
                action: Action::Fade,
                color: assignment.color,
                strength: 0.4 + 0.8 * f32::from(note.velocity) / 127.0,
                priority: 3,
            });
        }
    }
    let mut moments = thin_busy_moments(moments);
    moments.sort_by(|first, second| first.seconds.total_cmp(&second.seconds));
    moments
}

#[cfg(test)]
mod tests {
    use super::*;
    use midly::num::{u15, u24, u28, u4, u7};
    use midly::{Format, Header, TrackEvent};

    fn note(delta: u32, key: u8, velocity: u8) -> TrackEvent<'static> {
        TrackEvent {
            delta: u28::new(delta),
            kind: TrackEventKind::Midi { channel: u4::new(0), message: MidiMessage::NoteOn { key: u7::new(key), vel: u7::new(velocity) } },
        }
    }

    fn meta(delta: u32, message: MetaMessage<'static>) -> TrackEvent<'static> {
        TrackEvent { delta: u28::new(delta), kind: TrackEventKind::Meta(message) }
    }

    /// 480 ticks per beat at 120 BPM, which slows to 60 BPM after 4 beats.
    fn test_file() -> Vec<u8> {
        let mut smf = Smf::new(Header::new(Format::Parallel, Timing::Metrical(u15::new(480))));
        smf.tracks.push(vec![meta(0, MetaMessage::Tempo(u24::new(500_000))), meta(1920, MetaMessage::Tempo(u24::new(1_000_000))), meta(0, MetaMessage::EndOfTrack)]);
        smf.tracks.push(vec![
            meta(0, MetaMessage::TrackName(b"Drums")),
            note(0, 36, 127), note(480, 36, 0), note(0, 38, 64), note(1440, 40, 100), note(480, 40, 0), note(0, 36, 127),
            meta(0, MetaMessage::EndOfTrack),
        ]);
        smf.tracks.push(vec![note(960, 72, 90), meta(0, MetaMessage::EndOfTrack)]);
        let mut bytes = Vec::new();
        smf.write_std(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn reads_tracks_and_times_notes_through_tempo_changes() {
        let notes = read_midi(&test_file()).unwrap();
        assert_eq!(notes.tracks, [
            MidiTrack { number: 1, name: "Drums".to_string(), note_count: 4, lowest_key: 36, highest_key: 40 },
            MidiTrack { number: 2, name: "Track 3".to_string(), note_count: 1, lowest_key: 72, highest_key: 72 },
        ]);
        let seconds: Vec<f64> = notes.notes_by_track[1].iter().map(|note| note.seconds).collect();
        // Beats 0, 1 and 4 at 120 BPM, and beat 5 at 60 BPM after it
        assert_eq!(seconds, [0.0, 0.5, 2.0, 3.0]);
    }

    #[test]
    fn higher_notes_light_further_along_and_the_shift_moves_them() {
        let notes = read_midi(&test_file()).unwrap();
        let drums = TrackAssignment { track: 1, part: StripPart { start: 0.0, end: 0.5 }, color: [0, 100, 100, 0] };
        let moments = moments_from_notes(&notes, &[drums], 0.25, 600.0);
        let summary: Vec<(f64, f32, f32)> = moments.iter().map(|moment| (moment.seconds, moment.part.start, moment.part.end)).collect();
        // Keys 36 to 40 are five places of a tenth each
        assert_eq!(summary, [(0.25, 0.0, 0.1), (0.75, 0.2, 0.3), (2.25, 0.4, 0.5), (3.25, 0.0, 0.1)]);
        assert!(moments[0].strength > moments[1].strength);

        let early = TrackAssignment { track: 1, part: StripPart { start: 0.0, end: 1.0 }, color: [0, 100, 100, 0] };
        assert_eq!(moments_from_notes(&notes, &[early], -1.0, 600.0).len(), 2);
        let unknown = TrackAssignment { track: 7, part: StripPart { start: 0.0, end: 1.0 }, color: [0, 100, 100, 0] };
        assert!(moments_from_notes(&notes, &[unknown], 0.0, 600.0).is_empty());
    }

    #[test]
    fn damaged_or_oversized_files_are_refused() {
        assert!(read_midi(b"not a notes file").unwrap_err().starts_with("This is not a notes file"));
        let original = test_file();
        for position in 0..original.len() {
            let mut damaged = original.clone();
            damaged[position] ^= 0xA5;
            let _ = read_midi(&damaged);
            let _ = read_midi(&original[..position]);
        }
        assert_eq!(read_midi(&vec![0; LARGEST_MIDI_BYTES as usize + 1]).unwrap_err(), "The notes file is too large");
        let mut silent = Smf::new(Header::new(Format::SingleTrack, Timing::Metrical(u15::new(480))));
        silent.tracks.push(vec![meta(0, MetaMessage::EndOfTrack)]);
        let mut bytes = Vec::new();
        silent.write_std(&mut bytes).unwrap();
        assert_eq!(read_midi(&bytes).unwrap_err(), "The notes file has no notes");
    }
}
