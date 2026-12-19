use std::collections::HashMap;
use std::io::{Cursor, Read, Seek};
use std::path::Path;
use std::sync::Arc;
use rodio::Source;
use serde_json::Value;

use super::light_show::{thin_busy_moments, Action, Moment, Show, StripPart};
use super::map_archive::{Limits, MapArchive};
use super::tempo_map::{TempoMap, TempoRegion};
use crate::segments::SegmentState;

/// Later moments are left out, as no song is this long.
const LONGEST_SHOW_SECONDS: f64 = 3.0 * 60.0 * 60.0;
/// The brightest a light event may make a color, as its float value can be larger than 1.
const STRONGEST: f64 = 1.0 / 0.7;
/// Older maps name this file by convention.
const OLDER_AUDIO_FILE: &str = "BPMInfo.dat";
const WHITE: SegmentState = [0, 0, 100, 0];

/// Tells a map without lights apart from a damaged one, as its song can still get an automatic show.
pub const NO_LIGHT_EVENTS: &str = "This map has no light events that the strip can show";

/// The song of a map.
pub struct MapSong {
    pub song: Arc<[u8]>,
    /// The kind of song file, such as `ogg`.
    pub song_kind: String,
    /// The song's file inside the archive.
    pub file_name: String,
    pub title: String,
}

/// A map, ready to play.
pub struct OpenedMap {
    pub show: Show,
    pub song: Arc<[u8]>,
    /// The kind of song file, such as `ogg`.
    pub song_kind: String,
    /// The characteristic and difficulty that the lights come from.
    pub difficulty: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct MapColors {
    primary: SegmentState,
    secondary: SegmentState,
    primary_boost: SegmentState,
    secondary_boost: SegmentState,
}

const RED_AND_BLUE: MapColors = MapColors {
    primary: [0, 100, 100, 0],
    secondary: [220, 100, 100, 0],
    primary_boost: [0, 100, 100, 0],
    secondary_boost: [220, 100, 100, 0],
};

struct Difficulty {
    name: String,
    lightshow_file: String,
    color_scheme: Option<usize>,
    custom_colors: Option<MapColors>,
}

struct LightEvent {
    beat: f64,
    group: u8,
    value: i64,
    strength: f64,
}

#[derive(Default)]
struct Lightshow {
    lights: Vec<LightEvent>,
    /// The beat of each change and whether the boost colors are on.
    boosts: Vec<(f64, bool)>,
    tempo_changes: Vec<(f64, f64)>,
}

// ============ Reading JSON that may hold anything ============

fn number(value: &Value, key: &str) -> Option<f64> {
    value.get(key)?.as_f64().filter(|number| number.is_finite())
}

fn text<'value>(value: &'value Value, key: &str) -> Option<&'value str> {
    value.get(key)?.as_str()
}

fn list<'value>(value: &'value Value, key: &str) -> &'value [Value] {
    value.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn flag(value: &Value, key: &str) -> Option<bool> {
    match value.get(key)? {
        Value::Bool(flag) => Some(*flag),
        Value::Number(number) => Some(number.as_f64()? != 0.0),
        _ => None,
    }
}

fn index(value: &Value, key: &str) -> Option<usize> {
    number(value, key).filter(|number| *number >= 0.0).map(|number| number as usize)
}

// ============ Colors ============

fn hsv_from_rgb(red: f64, green: f64, blue: f64) -> Option<SegmentState> {
    if ![red, green, blue].iter().all(|channel| channel.is_finite() && *channel >= 0.0) {
        return None;
    }
    // Some maps make colors brighter with channels above 1
    let scale = red.max(green).max(blue).max(1.0);
    let (red, green, blue) = (red / scale, green / scale, blue / scale);
    let (largest, smallest) = (red.max(green).max(blue), red.min(green).min(blue));
    if largest <= 0.0 {
        return Some([0, 0, 0, 0]);
    }
    let range = largest - smallest;
    let hue = if range == 0.0 {
        0.0
    } else if largest == red {
        60.0 * ((green - blue) / range).rem_euclid(6.0)
    } else if largest == green {
        60.0 * ((blue - red) / range + 2.0)
    } else {
        60.0 * ((red - green) / range + 4.0)
    };
    Some([(hue.round() as u16) % 360, (range / largest * 100.0).round() as u16, (largest * 100.0).round() as u16, 0])
}

/// From `{ "r": 1, "g": 0, "b": 0 }` or from `"FF0000FF"`.
fn color(value: &Value) -> Option<SegmentState> {
    match value {
        Value::String(hex) if hex.len() >= 6 && hex.is_ascii() => {
            let channel = |start: usize| u8::from_str_radix(&hex[start..start + 2], 16).ok().map(|channel| f64::from(channel) / 255.0);
            hsv_from_rgb(channel(0)?, channel(2)?, channel(4)?)
        }
        Value::Object(_) => hsv_from_rgb(number(value, "r")?, number(value, "g")?, number(value, "b")?),
        _ => None,
    }
}

fn colors_with_boost(primary: Option<&Value>, secondary: Option<&Value>, primary_boost: Option<&Value>, secondary_boost: Option<&Value>) -> Option<MapColors> {
    let (primary, secondary) = (color(primary?)?, color(secondary?)?);
    Some(MapColors {
        primary,
        secondary,
        primary_boost: primary_boost.and_then(color).unwrap_or(primary),
        secondary_boost: secondary_boost.and_then(color).unwrap_or(secondary),
    })
}

/// A color scheme of Info.dat, if it replaces the environment's colors.
fn scheme_colors(scheme: &Value) -> Option<MapColors> {
    if !flag(scheme, "overrideLights").or_else(|| flag(scheme, "useOverride")).unwrap_or(false) {
        return None;
    }
    let colors = scheme.get("colorScheme").unwrap_or(scheme);
    colors_with_boost(
        colors.get("environmentColor0"), colors.get("environmentColor1"),
        colors.get("environmentColor0Boost"), colors.get("environmentColor1Boost"),
    )
}

/// The colors that older maps set for one difficulty.
fn custom_colors(custom_data: &Value) -> Option<MapColors> {
    colors_with_boost(
        custom_data.get("_envColorLeft"), custom_data.get("_envColorRight"),
        custom_data.get("_envColorLeftBoost"), custom_data.get("_envColorRightBoost"),
    )
}

// ============ Info.dat ============

fn readable_difficulty(characteristic: &str, difficulty: &str) -> String {
    format!("{characteristic} {}", if difficulty == "ExpertPlus" { "Expert+" } else { difficulty })
}

fn difficulties(info: &Value, limit: usize) -> Vec<Difficulty> {
    let older = list(info, "_difficultyBeatmapSets").iter().flat_map(|set| {
        let characteristic = text(set, "_beatmapCharacteristicName").unwrap_or("Standard");
        list(set, "_difficultyBeatmaps").iter().filter_map(move |beatmap| Some(Difficulty {
            name: readable_difficulty(characteristic, text(beatmap, "_difficulty").unwrap_or("")),
            lightshow_file: text(beatmap, "_beatmapFilename")?.to_string(),
            color_scheme: index(beatmap, "_beatmapColorSchemeIdx"),
            custom_colors: beatmap.get("_customData").and_then(custom_colors),
        }))
    });
    let newer = list(info, "difficultyBeatmaps").iter().filter_map(|beatmap| Some(Difficulty {
        name: readable_difficulty(text(beatmap, "characteristic").unwrap_or("Standard"), text(beatmap, "difficulty").unwrap_or("")),
        lightshow_file: text(beatmap, "lightshowDataFilename")?.to_string(),
        color_scheme: index(beatmap, "beatmapColorSchemeIdx"),
        custom_colors: None,
    }));
    older.chain(newer).take(limit).collect()
}

fn map_colors(info: &Value, difficulty: &Difficulty) -> MapColors {
    let schemes = if info.get("colorSchemes").is_some() { list(info, "colorSchemes") } else { list(info, "_colorSchemes") };
    difficulty.custom_colors
        .or_else(|| schemes.get(difficulty.color_scheme?).and_then(scheme_colors))
        .unwrap_or(RED_AND_BLUE)
}

// ============ Light show files of versions 2, 3 and 4 ============

fn read_lightshow(json: &Value, limits: &Limits) -> Result<Lightshow, String> {
    let event_count: usize = ["_events", "basicBeatmapEvents", "colorBoostBeatmapEvents", "bpmEvents", "basicEvents", "colorBoostEvents"]
        .iter().map(|key| list(json, key).len()).sum();
    if event_count > limits.events {
        return Err(format!("The map has more than {} events", limits.events));
    }
    let mut lightshow = Lightshow::default();
    let add_light = |beat: f64, group: f64, value: f64, strength: f64, lightshow: &mut Lightshow| {
        if (0.0..=4.0).contains(&group) {
            lightshow.lights.push(LightEvent { beat, group: group as u8, value: value as i64, strength });
        }
    };

    // Version 2
    for event in list(json, "_events") {
        let (Some(beat), Some(kind)) = (number(event, "_time"), number(event, "_type")) else { continue };
        let value = number(event, "_value").unwrap_or(0.0);
        let float_value = number(event, "_floatValue").unwrap_or(1.0);
        match kind as i64 {
            5 => lightshow.boosts.push((beat, value == 1.0)),
            100 => lightshow.tempo_changes.push((beat, float_value)),
            _ => add_light(beat, kind, value, float_value, &mut lightshow),
        }
    }
    if let Some(custom_data) = json.get("_customData") {
        for change in list(custom_data, "_BPMChanges").iter().chain(list(custom_data, "_bpmChanges")) {
            if let (Some(beat), Some(tempo)) = (number(change, "_time"), number(change, "_BPM").or_else(|| number(change, "_bpm"))) {
                lightshow.tempo_changes.push((beat, tempo));
            }
        }
    }

    // Version 3, which leaves out values of 0
    for event in list(json, "basicBeatmapEvents") {
        let value_of = |key: &str| number(event, key).unwrap_or(0.0);
        add_light(value_of("b"), value_of("et"), value_of("i"), number(event, "f").unwrap_or(1.0), &mut lightshow);
    }
    for boost in list(json, "colorBoostBeatmapEvents") {
        lightshow.boosts.push((number(boost, "b").unwrap_or(0.0), flag(boost, "o").unwrap_or(false)));
    }
    for change in list(json, "bpmEvents") {
        if let Some(tempo) = number(change, "m") {
            lightshow.tempo_changes.push((number(change, "b").unwrap_or(0.0), tempo));
        }
    }

    // Version 4, where events point to shared data
    let event_data = list(json, "basicEventsData");
    for event in list(json, "basicEvents") {
        let Some(data) = event_data.get(index(event, "i").unwrap_or(0)) else { continue };
        let value_of = |key: &str| number(data, key).unwrap_or(0.0);
        add_light(number(event, "b").unwrap_or(0.0), value_of("t"), value_of("i"), number(data, "f").unwrap_or(1.0), &mut lightshow);
    }
    let boost_data = list(json, "colorBoostEventsData");
    for boost in list(json, "colorBoostEvents") {
        let Some(data) = boost_data.get(index(boost, "i").unwrap_or(0)) else { continue };
        lightshow.boosts.push((number(boost, "b").unwrap_or(0.0), flag(data, "b").unwrap_or(false)));
    }
    Ok(lightshow)
}

/// The tempo regions of the audio file, if the map has a readable one.
fn audio_tempo<Reader: Read + Seek>(archive: &mut MapArchive<Reader>, info: &Value) -> Option<TempoMap> {
    let file_name = info.get("audio").and_then(|audio| text(audio, "audioDataFilename"))
        .or_else(|| archive.contains(OLDER_AUDIO_FILE).then_some(OLDER_AUDIO_FILE))?
        .to_string();
    let audio = archive.read_json(&file_name).ok()?;
    let samples_per_second = number(&audio, "songFrequency").or_else(|| number(&audio, "_songFrequency"))?;
    let newer = list(&audio, "bpmData").iter().map(|region| TempoRegion {
        start_sample: number(region, "si").unwrap_or(0.0),
        end_sample: number(region, "ei").unwrap_or(0.0),
        start_beat: number(region, "sb").unwrap_or(0.0),
        end_beat: number(region, "eb").unwrap_or(0.0),
    });
    let older = list(&audio, "_regions").iter().map(|region| TempoRegion {
        start_sample: number(region, "_startSampleIndex").unwrap_or(0.0),
        end_sample: number(region, "_endSampleIndex").unwrap_or(0.0),
        start_beat: number(region, "_startBeat").unwrap_or(0.0),
        end_beat: number(region, "_endBeat").unwrap_or(0.0),
    });
    TempoMap::from_regions(newer.chain(older).collect(), samples_per_second)
}

// ============ Moments ============

/// Left, rings, center, back and right, each on a fifth of the strip.
fn group_part(group: u8) -> Option<StripPart> {
    let fifth = match group {
        2 => 0,
        1 => 1,
        4 => 2,
        0 => 3,
        3 => 4,
        _ => return None,
    };
    Some(StripPart { start: fifth as f32 / 5.0, end: (fifth + 1) as f32 / 5.0 })
}

fn moments(lightshow: &Lightshow, tempo: &TempoMap, colors: &MapColors) -> Vec<Moment> {
    let mut boosts: Vec<(f64, bool)> = lightshow.boosts.iter().map(|&(beat, on)| (tempo.seconds(beat), on)).collect();
    boosts.sort_by(|first, second| first.0.total_cmp(&second.0));
    let is_boosted = |seconds: f64| {
        let reached = boosts.partition_point(|&(boost_seconds, _)| boost_seconds <= seconds);
        reached.checked_sub(1).is_some_and(|number| boosts[number].1)
    };

    lightshow.lights.iter()
        .filter_map(|event| {
            let seconds = tempo.seconds(event.beat);
            if !(0.0..=LONGEST_SHOW_SECONDS).contains(&seconds) || !(0..=12).contains(&event.value) {
                return None;
            }
            let (action, color) = if event.value == 0 {
                (Action::Off, colors.primary)
            } else {
                let action = [Action::On, Action::Flash, Action::Fade, Action::Blend][((event.value - 1) % 4) as usize];
                let boosted = is_boosted(seconds);
                let color = match (event.value - 1) / 4 {
                    0 if boosted => colors.secondary_boost,
                    0 => colors.secondary,
                    1 if boosted => colors.primary_boost,
                    1 => colors.primary,
                    _ => WHITE,
                };
                (action, color)
            };
            let on_a_beat = (event.beat - event.beat.round()).abs() < 1.0 / 64.0;
            let action_priority = match action {
                Action::Off => 0,
                Action::Blend => 1,
                Action::On => 2,
                Action::Flash | Action::Fade => 3,
            };
            Some(Moment {
                seconds,
                part: group_part(event.group)?,
                action,
                color,
                strength: event.strength.clamp(0.0, STRONGEST) as f32,
                priority: action_priority + u8::from(on_a_beat),
            })
        })
        .collect()
}

// ============ The whole map ============

fn song_length(song: &Arc<[u8]>, song_kind: &str) -> Result<Option<f64>, String> {
    let decoder = rodio::Decoder::builder()
        .with_data(Cursor::new(song.clone()))
        .with_byte_len(song.len() as u64)
        .with_hint(song_kind)
        .build()
        .map_err(|error| format!("The song cannot be played: {error}"))?;
    Ok(decoder.total_duration().map(|length| length.as_secs_f64()))
}

fn song_of<Reader: Read + Seek>(archive: &mut MapArchive<Reader>, info: &Value) -> Result<MapSong, String> {
    let audio_info = info.get("audio");
    let file_name = text(info, "_songFilename").or_else(|| audio_info.and_then(|audio| text(audio, "songFilename")))
        .ok_or("The map names no song file")?
        .to_string();
    let song: Arc<[u8]> = archive.read(&file_name, archive.limits.song_bytes)?.into();
    let extension = file_name.rsplit('.').next().unwrap_or("").to_lowercase();
    let song_kind = if extension == "egg" { "ogg".to_string() } else { extension };
    let title = text(info, "_songName")
        .or_else(|| info.get("song").and_then(|song| text(song, "title")))
        .filter(|title| !title.trim().is_empty())
        .unwrap_or("Light show")
        .chars().take(200).collect();
    Ok(MapSong { song, song_kind, file_name, title })
}

/// When each beat is heard, up to the end of the song.
fn beats_until(tempo: &TempoMap, length_seconds: f64) -> Vec<f64> {
    (0..200_000).map(|beat| tempo.seconds(f64::from(beat))).take_while(|&seconds| seconds <= length_seconds).collect()
}

/// Reads only the song of a map, for an automatic show.
pub fn read_map_song<Reader: Read + Seek>(reader: Reader, limits: Limits) -> Result<MapSong, String> {
    let mut archive = MapArchive::open(reader, limits)?;
    let info = archive.read_info()?;
    song_of(&mut archive, &info)
}

/// Reads a map that was downloaded from BeatSaver, treating everything in it as untrusted.
pub fn read_map<Reader: Read + Seek>(reader: Reader, archive_path: &Path, limits: Limits) -> Result<OpenedMap, String> {
    let mut archive = MapArchive::open(reader, limits)?;
    let info = archive.read_info()?;

    let mut lightshows: HashMap<String, Lightshow> = HashMap::new();
    let mut first_error = None;
    let mut chosen: Option<(Difficulty, usize)> = None;
    for difficulty in difficulties(&info, limits.difficulties) {
        let key = difficulty.lightshow_file.to_lowercase();
        if !lightshows.contains_key(&key) {
            match archive.read_json(&difficulty.lightshow_file).and_then(|json| read_lightshow(&json, &limits)) {
                Ok(lightshow) => { lightshows.insert(key.clone(), lightshow); }
                Err(error) => {
                    first_error.get_or_insert(error);
                    continue;
                }
            }
        }
        let light_count = lightshows[&key].lights.len();
        // Of equal ones, the later is usually the harder one
        if chosen.as_ref().is_none_or(|(_, most)| light_count >= *most) {
            chosen = Some((difficulty, light_count));
        }
    }
    let Some((difficulty, light_count)) = chosen else {
        return Err(first_error.unwrap_or_else(|| "The map lists no difficulty".to_string()));
    };
    if light_count == 0 {
        return Err(NO_LIGHT_EVENTS.to_string());
    }
    let lightshow = &lightshows[&difficulty.lightshow_file.to_lowercase()];

    let audio_info = info.get("audio");
    let beats_per_minute = number(&info, "_beatsPerMinute").or_else(|| audio_info.and_then(|audio| number(audio, "bpm")))
        .ok_or("The map has no tempo")?;
    let tempo = if !lightshow.tempo_changes.is_empty() {
        TempoMap::with_changes(beats_per_minute, lightshow.tempo_changes.clone())?
    } else {
        match audio_tempo(&mut archive, &info) {
            Some(tempo) => tempo,
            None => TempoMap::constant(beats_per_minute)?,
        }
    };
    let colors = map_colors(&info, &difficulty);
    let moments = thin_busy_moments(moments(lightshow, &tempo, &colors));
    if moments.is_empty() {
        return Err(NO_LIGHT_EVENTS.to_string());
    }

    let MapSong { song, song_kind, file_name: song_file, title } = song_of(&mut archive, &info)?;
    let last_moment = moments.iter().map(|moment| moment.seconds).fold(0.0, f64::max);
    let length_seconds = song_length(&song, &song_kind)?
        .or_else(|| audio_info.and_then(|audio| number(audio, "songDuration")))
        .unwrap_or(last_moment + 2.0);

    let mut show_colors = vec![colors.primary, colors.secondary, WHITE, colors.primary_boost, colors.secondary_boost];
    show_colors.dedup();
    Ok(OpenedMap {
        show: Show {
            title,
            song_file: archive_path.to_path_buf(),
            song_in_archive: Some(song_file),
            length_seconds,
            colors: show_colors,
            beats: beats_until(&tempo, length_seconds),
            moments,
        },
        song,
        song_kind,
        difficulty: difficulty.name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use serde_json::json;

    /// A WAV file of silence, as small test maps need a song that can be read.
    fn silence(seconds: u32) -> Vec<u8> {
        let samples_per_second: u32 = 8000;
        let data_length = samples_per_second * seconds * 2;
        let mut bytes = Vec::new();
        bytes.extend(b"RIFF");
        bytes.extend((36 + data_length).to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16u32.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(samples_per_second.to_le_bytes());
        bytes.extend((samples_per_second * 2).to_le_bytes());
        bytes.extend(2u16.to_le_bytes());
        bytes.extend(16u16.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend(data_length.to_le_bytes());
        bytes.resize(bytes.len() + data_length as usize, 0);
        bytes
    }

    fn archive(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, content) in files {
            writer.start_file(*name, options).unwrap();
            writer.write_all(content).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn bytes(json: Value) -> Vec<u8> {
        serde_json::to_vec(&json).unwrap()
    }

    fn older_info(beatmaps: Value, extra: Value) -> Value {
        let mut info = json!({
            "_version": "2.1.0", "_songName": "Test Song", "_beatsPerMinute": 120, "_songFilename": "song.egg",
            "_difficultyBeatmapSets": [{ "_beatmapCharacteristicName": "Standard", "_difficultyBeatmaps": beatmaps }]
        });
        for (key, value) in extra.as_object().unwrap() {
            info[key] = value.clone();
        }
        info
    }

    fn beatmap(difficulty: &str, file: &str) -> Value {
        json!({ "_difficulty": difficulty, "_beatmapFilename": file })
    }

    fn read(files: &[(&str, Vec<u8>)]) -> Result<OpenedMap, String> {
        read_with(files, Limits::default())
    }

    fn read_with(files: &[(&str, Vec<u8>)], limits: Limits) -> Result<OpenedMap, String> {
        read_map(Cursor::new(archive(files)), Path::new("Test.zip"), limits)
    }

    /// The moments of one fifth of the strip, from 0 (left) to 4 (right).
    fn moments_on(map: &OpenedMap, fifth: usize) -> Vec<&Moment> {
        map.show.moments.iter().filter(|moment| moment.part.start == fifth as f32 / 5.0).collect()
    }

    fn version_2_map() -> Vec<(&'static str, Vec<u8>)> {
        let events = json!({ "_version": "2.5.0", "_events": [
            { "_time": 0, "_type": 2, "_value": 1, "_floatValue": 1 },
            { "_time": 2, "_type": 3, "_value": 6 },
            { "_time": 4, "_type": 0, "_value": 0 },
            { "_time": 4, "_type": 4, "_value": 11, "_floatValue": 0.5 },
            { "_time": 5, "_type": 8, "_value": 1 },
            { "_time": 5, "_type": 1, "_value": 13 },
        ]});
        vec![
            ("Info.dat", bytes(older_info(json!([beatmap("Expert", "Expert.dat")]), json!({})))),
            ("Expert.dat", bytes(events)),
            ("song.egg", silence(10)),
        ]
    }

    #[test]
    fn version_2_lights_the_right_parts_in_red_and_blue() {
        let map = read(&version_2_map()).unwrap();
        assert_eq!((map.show.title.as_str(), map.difficulty.as_str(), map.song_kind.as_str()), ("Test Song", "Standard Expert", "ogg"));
        assert!((map.show.length_seconds - 10.0).abs() < 0.01);
        assert_eq!(map.show.song_in_archive.as_deref(), Some("song.egg"));

        let left = moments_on(&map, 0);
        assert_eq!((left[0].seconds, left[0].action, left[0].color), (0.0, Action::On, [220, 100, 100, 0]));
        let right = moments_on(&map, 4);
        assert_eq!((right[0].seconds, right[0].action, right[0].color), (1.0, Action::Flash, [0, 100, 100, 0]));
        assert_eq!(moments_on(&map, 3)[0].action, Action::Off);
        let center = moments_on(&map, 2);
        assert_eq!((center[0].seconds, center[0].action, center[0].color, center[0].strength), (2.0, Action::Fade, WHITE, 0.5));
        // Ring rotation and unknown values are left out
        assert!(moments_on(&map, 1).is_empty());
        assert_eq!(map.show.moments.len(), 4);
        assert_eq!(map.show.beats.len(), 21);
        assert_eq!((map.show.beats[1], map.show.beats[20]), (0.5, 10.0));
    }

    #[test]
    fn version_2_follows_tempo_changes_and_its_own_colors() {
        let events = json!({ "_version": "2.5.0", "_events": [
            { "_time": 4, "_type": 100, "_value": 0, "_floatValue": 60 },
            { "_time": 6, "_type": 0, "_value": 1 },
        ]});
        let mut expert = beatmap("ExpertPlus", "ExpertPlus.dat");
        expert["_customData"] = json!({ "_envColorLeft": { "r": 0, "g": 1, "b": 0 }, "_envColorRight": { "r": 1, "g": 1, "b": 0 } });
        let map = read(&[
            ("Info.dat", bytes(older_info(json!([expert]), json!({})))),
            ("ExpertPlus.dat", bytes(events)),
            ("song.egg", silence(1)),
        ]).unwrap();
        assert_eq!(map.difficulty, "Standard Expert+");
        let back = moments_on(&map, 3);
        assert_eq!((back[0].seconds, back[0].color), (4.0, [60, 100, 100, 0]));
        assert!(map.show.colors.contains(&[120, 100, 100, 0]));
    }

    #[test]
    fn version_3_follows_tempo_changes_and_boosts_its_scheme() {
        let events = json!({
            "version": "3.2.0",
            "bpmEvents": [{ "b": 4, "m": 60 }],
            "colorBoostBeatmapEvents": [{ "b": 5, "o": true }],
            "basicBeatmapEvents": [{ "b": 1, "et": 4, "i": 5, "f": 1 }, { "b": 6, "et": 4, "i": 5, "f": 1 }]
        });
        let scheme = json!({ "_colorSchemes": [{ "useOverride": true, "colorScheme": {
            "environmentColor0": { "r": 1, "g": 0.5, "b": 0, "a": 1 },
            "environmentColor1": { "r": 0, "g": 0, "b": 1, "a": 1 },
            "environmentColor0Boost": { "r": 1, "g": 0, "b": 1, "a": 1 },
            "environmentColor1Boost": { "r": 0, "g": 1, "b": 1, "a": 1 }
        }}]});
        let mut expert = beatmap("Expert", "Expert.dat");
        expert["_beatmapColorSchemeIdx"] = json!(0);
        let map = read(&[
            ("Info.dat", bytes(older_info(json!([expert]), scheme))),
            ("Expert.dat", bytes(events)),
            ("song.egg", silence(1)),
        ]).unwrap();
        let center = moments_on(&map, 2);
        assert_eq!((center[0].seconds, center[0].color), (0.5, [30, 100, 100, 0]));
        assert_eq!((center[1].seconds, center[1].color), (4.0, [300, 100, 100, 0]));
    }

    #[test]
    fn version_4_reads_its_light_show_tempo_regions_and_hex_colors() {
        let info = json!({
            "version": "4.0.1",
            "song": { "title": "Newer Song" },
            "audio": { "songFilename": "song.ogg", "bpm": 120, "audioDataFilename": "BPMInfo.dat" },
            "colorSchemes": [{ "colorSchemeName": "Mine", "overrideLights": true, "environmentColor0": "00FF00FF", "environmentColor1": "FF00FFFF" }],
            "difficultyBeatmaps": [{
                "characteristic": "Standard", "difficulty": "Hard", "beatmapColorSchemeIdx": 0,
                "beatmapDataFilename": "Hard.dat", "lightshowDataFilename": "Lightshow.dat"
            }]
        });
        let lightshow = json!({
            "version": "4.0.0",
            "basicEvents": [{ "b": 2, "i": 0 }, { "b": 6, "i": 1 }, { "b": 7, "i": 9 }],
            "basicEventsData": [{ "t": 1, "i": 7, "f": 1 }, { "t": 1, "i": 3, "f": 1 }]
        });
        // 120 BPM for 4 beats, then 60 BPM
        let audio = json!({ "version": "4.0.0", "songFrequency": 44100, "bpmData": [
            { "si": 0, "ei": 88200, "sb": 0, "eb": 4 }, { "si": 88200, "ei": 264600, "sb": 4, "eb": 8 }
        ]});
        let map = read(&[
            ("Info.dat", bytes(info)),
            ("Lightshow.dat", bytes(lightshow)),
            ("BPMInfo.dat", bytes(audio)),
            ("song.ogg", silence(1)),
        ]).unwrap();
        assert_eq!(map.show.title, "Newer Song");
        let rings = moments_on(&map, 1);
        assert_eq!((rings[0].seconds, rings[0].action, rings[0].color), (1.0, Action::Fade, [120, 100, 100, 0]));
        assert_eq!((rings[1].seconds, rings[1].action, rings[1].color), (4.0, Action::Fade, [300, 100, 100, 0]));
        assert_eq!(rings.len(), 2);
    }

    #[test]
    fn the_difficulty_with_the_most_light_events_is_chosen_in_any_folder() {
        let events = |count: usize| bytes(json!({ "_events": (0..count).map(|beat| json!({ "_time": beat, "_type": 0, "_value": 1 })).collect::<Vec<_>>() }));
        let map = read(&[
            ("Map/info.dat", bytes(older_info(json!([beatmap("Easy", "Easy.dat"), beatmap("Expert", "Expert.dat"), beatmap("Hard", "Hard.dat")]), json!({})))),
            ("Map/Easy.dat", events(1)),
            ("Map/Expert.dat", events(5)),
            ("Map/hard.DAT", events(3)),
            ("Map/song.egg", silence(1)),
        ]).unwrap();
        assert_eq!((map.difficulty.as_str(), map.show.moments.len()), ("Standard Expert", 5));
    }

    #[test]
    fn a_map_without_light_events_says_so() {
        let mut files = version_2_map();
        files[1].1 = bytes(json!({ "_events": [{ "_time": 1, "_type": 8, "_value": 0 }], "_notes": [] }));
        assert_eq!(read(&files).err().unwrap(), NO_LIGHT_EVENTS);
        let song = read_map_song(Cursor::new(archive(&files)), Limits::default()).unwrap();
        assert_eq!((song.title.as_str(), song.song_kind.as_str(), song.file_name.as_str()), ("Test Song", "ogg", "song.egg"));
        assert_eq!(song.song.len(), silence(10).len());
    }

    #[test]
    fn damaged_maps_are_refused_with_a_reason() {
        let with = |name: &str, content: Vec<u8>| {
            let mut files = version_2_map();
            files.retain(|(file_name, _)| *file_name != name);
            files.push((Box::leak(name.to_string().into_boxed_str()), content));
            read(&files).err().unwrap()
        };
        assert!(read_map(Cursor::new(b"not a zip".to_vec()), Path::new("x.zip"), Limits::default()).err().unwrap().starts_with("This is not a map"));
        assert_eq!(read(&[("song.egg", silence(1))]).err().unwrap(), "The map has no Info.dat");
        assert!(with("Info.dat", b"{ broken".to_vec()).starts_with("Info.dat is damaged"));
        assert!(with("Expert.dat", b"[1, 2".to_vec()).starts_with("Expert.dat is damaged"));
        assert_eq!(with("Info.dat", bytes(older_info(json!([beatmap("Expert", "Expert.dat")]), json!({ "_beatsPerMinute": "fast" })))), "The map has no tempo");
        assert_eq!(with("Info.dat", bytes(older_info(json!([beatmap("Expert", "Expert.dat")]), json!({ "_beatsPerMinute": -3 })))), "The map has no valid tempo");
        assert_eq!(with("Info.dat", bytes(json!({ "_difficultyBeatmapSets": "nothing" }))), "The map lists no difficulty");
        assert!(with("song.egg", b"not music".to_vec()).starts_with("The song cannot be played"));
        let mut files = version_2_map();
        files.retain(|(name, _)| *name != "song.egg");
        assert_eq!(read(&files).err().unwrap(), "The map has no file song.egg");
    }

    #[test]
    fn oversized_maps_are_refused() {
        let files = version_2_map();
        assert_eq!(read_with(&files, Limits { entries: 2, ..Limits::default() }).err().unwrap(), "The map has more than 2 files");
        assert_eq!(read_with(&files, Limits { text_bytes: 100, ..Limits::default() }).err().unwrap(), "Info.dat is too large");
        assert_eq!(read_with(&files, Limits { song_bytes: 1000, ..Limits::default() }).err().unwrap(), "song.egg is too large");
        assert_eq!(read_with(&files, Limits { events: 3, ..Limits::default() }).err().unwrap(), "The map has more than 3 events");
        assert!(read_with(&files, Limits { total_bytes: 2000, ..Limits::default() }).is_err());
    }

    #[test]
    fn strange_values_are_skipped_without_failing() {
        let mut files = version_2_map();
        files[1].1 = bytes(json!({ "_events": [
            { "_time": "soon", "_type": 0, "_value": 1 },
            { "_time": -5, "_type": 0, "_value": 1 },
            { "_time": 1e300, "_type": 0, "_value": 1 },
            { "_time": 1, "_type": 1e20, "_value": 1 },
            { "_time": 1, "_type": 0, "_value": -7 },
            { "_time": 1, "_type": 0, "_value": 1, "_floatValue": 1e9 },
            [], 7, null
        ]}));
        let map = read(&files).unwrap();
        assert_eq!(map.show.moments.len(), 1);
        assert!((map.show.moments[0].strength - STRONGEST as f32).abs() < 1e-6);
    }

    #[test]
    fn damaged_bytes_anywhere_never_crash() {
        let original = archive(&version_2_map());
        for position in (0..original.len()).step_by(original.len() / 300 + 1) {
            let mut damaged = original.clone();
            damaged[position] ^= 0x5A;
            let _ = read_map(Cursor::new(damaged), Path::new("x.zip"), Limits::default());
            let _ = read_map(Cursor::new(original[..position].to_vec()), Path::new("x.zip"), Limits::default());
        }
    }
}
