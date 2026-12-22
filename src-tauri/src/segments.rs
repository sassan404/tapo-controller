use serde::{Deserialize, Serialize};
use tapo::requests::{SegmentEffect, SegmentEffectType};
use tapo::responses::{LightingEffectResult, SegmentEffectRuleResult};

use crate::device::RawSegmentData;
use crate::scenes::scene_name;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SegmentColor {
    Color { hue: u16, saturation: u16, brightness: u16 },
    White { color_temp: u16, brightness: u16 },
}

const DARK: SegmentColor = SegmentColor::Color { hue: 0, saturation: 0, brightness: 0 };

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SegmentSource {
    Off,
    SegmentEffectRule,
    LightingEffect,
    Solid,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SegmentAnimation {
    /// The strip's name for the motion, such as `flicker` or `circulating`.
    pub motion: String,
    /// 1 (slow) to 10 (fast).
    pub speed: u8,
    /// Colors that the whole strip takes in turn. Empty for a painted design.
    pub carousel_colors: Vec<SegmentColor>,
}

const DEFAULT_SPEED: u8 = 5;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SegmentView {
    /// 1 when the strip has no segment support.
    pub segment_count: usize,
    pub segments: Vec<SegmentColor>,
    pub source: SegmentSource,
    /// The running effect's brightness, or the strip's own without an effect.
    pub brightness: u8,
    /// Identifies the running effect, as the strip's name for it can differ.
    pub effect_id: Option<String>,
    pub effect_name: Option<String>,
    pub animated: bool,
    /// Known only for custom segment effects.
    pub animation: Option<SegmentAnimation>,
    /// The unscaled color of each segment that `paint_segments` starts from,
    /// or `None` when the strip cannot be painted.
    pub design: Option<Vec<SegmentColor>>,
    /// Whether `change_motion` accepts the strip's current state.
    pub can_change_motion: bool,
    /// Why `read_look` rejects the strip's current state, or `None` when it can be saved.
    pub save_problem: Option<String>,
}

/// What a saved scene keeps: one unscaled color per segment, the motion and its speed, 0 when still.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Look {
    pub colors: Vec<SegmentState>,
    pub motion: SegmentEffectType,
    pub speed: u8,
}

/// A new color for one segment.
#[derive(Debug, Clone, Deserialize)]
pub struct PaintedSegment {
    /// Counting from 0.
    pub position: usize,
    pub hue: u16,
    pub saturation: u16,
    /// 0 to 100, for this segment only. 0 turns it off.
    pub brightness: u16,
}

// The same id every time, as a new one makes the strip blink
pub const PAINTED_DESIGN_ID: &str = "TapoController_PaintedSegments";
const PAINTED_DESIGN_NAME: &str = "Painted segments";
/// The strip rejects more.
const MAXIMUM_DISPLAY_COLORS: usize = 4;

/// Hue, saturation, brightness and 0, as the strip stores them. All 0 is off.
pub type SegmentState = [u16; 4];

pub const OFF: SegmentState = [0, 0, 0, 0];

/// Builds the design that gives the painted segments their new colors and keeps the other
/// segments, the overall brightness and a running motion with its speed.
/// The last color wins for a position listed twice.
pub fn paint_segments(raw: &RawSegmentData, painted_segments: &[PaintedSegment]) -> Result<SegmentEffect, String> {
    let (mut segment_states, overall_brightness) = read_paintable_states(raw)?;
    if painted_segments.is_empty() {
        return Err("No segment chosen".to_string());
    }
    for &PaintedSegment { position, hue, saturation, brightness } in painted_segments {
        if hue > 360 || saturation > 100 || brightness > 100 {
            return Err(format!("Invalid color: hue {}, saturation {}, brightness {}", hue, saturation, brightness));
        }
        let segment_state = segment_states.get_mut(position)
            .ok_or_else(|| format!("The strip has no segment {}", position.saturating_add(1)))?;
        *segment_state = [hue, saturation, brightness, 0];
    }
    match running_motion(raw) {
        Some((motion, speed)) =>
            Ok(build_design(segment_states, overall_brightness, motion)?.with_speed(speed).with_carousel(false)),
        None => build_design(segment_states, overall_brightness, SegmentEffectType::None),
    }
}

/// Builds the design that moves the current colors, or stills them for the type `None`.
/// Keeps the color of every segment and the overall brightness.
pub fn change_motion(raw: &RawSegmentData, motion: SegmentEffectType, speed: u8) -> Result<SegmentEffect, String> {
    if !(1..=10).contains(&speed) {
        return Err(format!("Invalid speed: {}", speed));
    }
    let (segment_states, overall_brightness) = read_movable_states(raw)?;
    let speed = if motion == SegmentEffectType::None { 0 } else { speed };
    Ok(build_design(segment_states, overall_brightness, motion)?.with_speed(speed).with_carousel(false))
}

/// The same lights at full brightness, where the view shows the unscaled colors.
pub fn at_full_brightness(raw: &RawSegmentData) -> RawSegmentData {
    let mut full_brightness = raw.clone();
    full_brightness.device.brightness = 100;
    if let Some(rule) = &mut full_brightness.segment_effect_rule {
        rule.brightness = Some(100);
    }
    if let Some(effect) = &mut full_brightness.lighting_effect {
        effect.brightness = Some(100);
    }
    full_brightness
}

/// Builds the design that replaces whatever is running, so that the strip can be painted.
/// Keeps the overall brightness and the colors that `build_segment_view` shows, but unscaled.
/// Also keeps a known motion with its speed, which built-in scenes do not report.
pub fn start_painting(raw: &RawSegmentData) -> Result<SegmentEffect, String> {
    lit_segment_count(raw)?;
    let overall_brightness = running_segment_effect_rule(raw).and_then(|rule| rule.brightness)
        .or_else(|| running_lighting_effect(raw).and_then(|effect| effect.brightness))
        .unwrap_or(raw.device.brightness);

    let segment_states = build_segment_view(&at_full_brightness(raw)).segments.into_iter()
        .map(|color| match color {
            SegmentColor::Color { hue, saturation, brightness } => [hue, saturation, brightness, 0],
            SegmentColor::White { color_temp, brightness } => {
                let (hue, saturation) = white_as_hue_saturation(color_temp);
                [hue, saturation, brightness, 0]
            }
        })
        .collect();
    let (motion, speed) = running_motion(raw).unwrap_or((SegmentEffectType::None, 0));
    Ok(build_design(segment_states, overall_brightness, motion)?.with_speed(speed).with_carousel(false))
}

/// Merges neighboring segments with the same state into bands.
pub fn build_design(
    mut segment_states: Vec<SegmentState>,
    overall_brightness: u8,
    motion: SegmentEffectType,
) -> Result<SegmentEffect, String> {
    // One state for off, so that neighboring off segments merge into one band
    for state in segment_states.iter_mut().filter(|state| state[2] == 0) {
        *state = OFF;
    }

    let mut band_ends = Vec::new();
    let mut band_states = Vec::new();
    let mut display_colors = Vec::new();
    for (position, state) in segment_states.iter().enumerate() {
        if segment_states.get(position + 1) == Some(state) {
            continue;
        }
        band_ends.push(u8::try_from(position).map_err(|_| "The strip has too many segments".to_string())?);
        band_states.push(*state);
        if state[2] > 0 && display_colors.len() < MAXIMUM_DISPLAY_COLORS && !display_colors.contains(state) {
            display_colors.push(*state);
        }
    }

    Ok(SegmentEffect::new(PAINTED_DESIGN_NAME, motion, true, true, overall_brightness, display_colors)
        .with_id(PAINTED_DESIGN_ID)
        .with_segments(band_ends)
        .with_states(band_states))
}

/// Returns the number of segments, or the reason why none of them can change.
fn lit_segment_count(raw: &RawSegmentData) -> Result<usize, String> {
    match raw.segment_count {
        Some(segment_count) if segment_count > 0 && raw.device.device_on => Ok(usize::from(segment_count)),
        Some(segment_count) if segment_count > 0 => Err("The strip is off".to_string()),
        _ => Err("This strip has no segment support".to_string()),
    }
}

/// Like `read_paintable_states`, but also rejects a color cycle that stands still.
fn read_movable_states(raw: &RawSegmentData) -> Result<(Vec<SegmentState>, u8), String> {
    let paintable_states = read_paintable_states(raw)?;
    match running_segment_effect_rule(raw) {
        Some(rule) if rule.carousel == Some(true) => Err("A color cycle is running".to_string()),
        _ => Ok(paintable_states),
    }
}

/// Returns one unscaled state per segment and the overall brightness,
/// or the reason why the strip cannot be painted.
fn read_paintable_states(raw: &RawSegmentData) -> Result<(Vec<SegmentState>, u8), String> {
    let segment_count = lit_segment_count(raw)?;

    if let Some(rule) = running_segment_effect_rule(raw) {
        let states = rule.states.as_deref().unwrap_or_default();
        let segments = rule.segments.as_deref().unwrap_or_default();
        let overall_brightness = rule.brightness.unwrap_or(raw.device.brightness);
        return match rule.r#type.as_deref().filter(|_| rule.custom == Some(true)) {
            Some("none") if !states.is_empty() =>
                Ok((arrange_colors(states, Some(segments), segment_count, false, &OFF), overall_brightness)),
            None | Some("none") => Err("A scene is running".to_string()),
            Some(_) if rule.carousel == Some(true) => Err("A color cycle is running".to_string()),
            Some(_) if known_motion(rule).is_some() && are_band_ends(segments, states.len(), segment_count, true) =>
                Ok((fill_bands(states, segments, segment_count, &OFF), overall_brightness)),
            Some(_) => Err("The colors of the running motion are unclear".to_string()),
        };
    }
    if running_lighting_effect(raw).is_some() {
        return Err("A scene is running".to_string());
    }

    let (hue, saturation) = if raw.device.color_temp > 0 {
        white_as_hue_saturation(raw.device.color_temp)
    } else {
        (raw.device.hue.unwrap_or(0), raw.device.saturation.unwrap_or(0))
    };
    Ok((vec![[hue, saturation, 100, 0]; segment_count], raw.device.brightness))
}

/// Reads what the strip shows so that it can be saved: a design with or without its motion, or a
/// plain color or white. Rejects what `change_motion` rejects, such as scenes and color cycles.
pub fn read_look(raw: &RawSegmentData) -> Result<Look, String> {
    let (colors, _) = read_movable_states(raw)?;
    let (motion, speed) = running_motion(raw).unwrap_or((SegmentEffectType::None, 0));
    Ok(Look { colors, motion, speed })
}

/// Approximates a white from 2500 K (warm) to 6500 K (neutral), as states have no color temperature.
pub fn white_as_hue_saturation(color_temp: u16) -> (u16, u16) {
    (28, (6500 - color_temp.clamp(2500, 6500)) * 7 / 400)
}

/// Returns `None` when the rule stands still or its motion is unknown.
fn known_motion(rule: &SegmentEffectRuleResult) -> Option<SegmentEffectType> {
    match rule.r#type.as_deref()? {
        "flicker" => Some(SegmentEffectType::Flicker),
        "breathe" => Some(SegmentEffectType::Breathe),
        "circulating" => Some(SegmentEffectType::Circulating),
        "chasing" => Some(SegmentEffectType::Chasing),
        "bloom" => Some(SegmentEffectType::Bloom),
        "stacking" => Some(SegmentEffectType::Stacking),
        _ => None,
    }
}

/// Returns the running motion, if it is known, and its speed from 1 to 10.
pub fn running_motion(raw: &RawSegmentData) -> Option<(SegmentEffectType, u8)> {
    let rule = running_segment_effect_rule(raw)?;
    Some((known_motion(rule)?, rule.speed.unwrap_or(DEFAULT_SPEED).clamp(1, 10)))
}

/// An effect with an empty id is a placeholder.
pub fn running_segment_effect_rule(raw: &RawSegmentData) -> Option<&SegmentEffectRuleResult> {
    raw.segment_effect_rule.as_ref().filter(|rule| rule.enable && !rule.id.is_empty())
}

pub fn running_lighting_effect(raw: &RawSegmentData) -> Option<&LightingEffectResult> {
    raw.lighting_effect.as_ref().filter(|effect| effect.enable && !effect.id.is_empty())
}

/// Converts the strip's raw data into one color per segment.
pub fn build_segment_view(raw: &RawSegmentData) -> SegmentView {
    let segment_count = usize::from(raw.segment_count.unwrap_or(1).max(1));
    let design = read_paintable_states(raw).ok().map(|(segment_states, _)| {
        segment_states.into_iter()
            .map(|[hue, saturation, brightness, _]| SegmentColor::Color { hue, saturation, brightness })
            .collect()
    });
    let can_change_motion = read_movable_states(raw).is_ok();
    let save_problem = read_look(raw).err();

    if !raw.device.device_on {
        return SegmentView {
            segment_count,
            segments: vec![DARK; segment_count],
            source: SegmentSource::Off,
            brightness: raw.device.brightness,
            effect_id: None,
            effect_name: None,
            animated: false,
            animation: None,
            design,
            can_change_motion,
            save_problem,
        };
    }

    if let Some(rule) = running_segment_effect_rule(raw) {
        // Built-in presets report neither states nor a type, only their display colors
        let states = rule.states.as_ref().unwrap_or(&rule.display_colors);
        if !states.is_empty() {
            let colors: Vec<SegmentColor> = states.iter()
                .map(|&[hue, saturation, brightness, _]| scaled_color(hue, saturation, brightness, rule.brightness))
                .collect();
            let animated = match rule.r#type.as_deref() {
                Some(effect_type) => effect_type != "none",
                None => colors.len() > 1,
            };
            let segments = arrange_colors(&colors, rule.segments.as_deref(), segment_count, animated, &DARK);
            let animation = rule.r#type.as_ref().filter(|_| animated).map(|motion| SegmentAnimation {
                motion: motion.clone(),
                speed: rule.speed.unwrap_or(DEFAULT_SPEED),
                carousel_colors: if rule.carousel == Some(true) { colors } else { Vec::new() },
            });
            return SegmentView {
                segment_count,
                segments,
                source: SegmentSource::SegmentEffectRule,
                brightness: rule.brightness.unwrap_or(raw.device.brightness),
                effect_id: Some(rule.id.clone()),
                effect_name: Some(scene_name(&rule.id).unwrap_or_else(|| rule.name.clone())),
                animated,
                animation,
                design,
                can_change_motion,
                save_problem,
            };
        }
    }

    if let Some(effect) = running_lighting_effect(raw) {
        let sequence = effect.sequence.as_ref().unwrap_or(&effect.display_colors);
        if !sequence.is_empty() {
            let colors: Vec<SegmentColor> = sequence.iter()
                .map(|&[hue, saturation, brightness]| scaled_color(hue, saturation, brightness, effect.brightness))
                .collect();
            return SegmentView {
                segment_count,
                segments: spread_evenly(&colors, segment_count),
                source: SegmentSource::LightingEffect,
                brightness: effect.brightness.unwrap_or(raw.device.brightness),
                effect_id: Some(effect.id.clone()),
                effect_name: Some(scene_name(&effect.id).unwrap_or_else(|| effect.name.clone())),
                animated: effect.r#type.as_deref() != Some("static"),
                animation: None,
                design,
                can_change_motion,
                save_problem,
            };
        }
    }

    let brightness = u16::from(raw.device.brightness);
    let color = if raw.device.color_temp > 0 {
        SegmentColor::White { color_temp: raw.device.color_temp, brightness }
    } else {
        SegmentColor::Color {
            hue: raw.device.hue.unwrap_or(0),
            saturation: raw.device.saturation.unwrap_or(0),
            brightness,
        }
    };
    SegmentView {
        segment_count,
        segments: vec![color; segment_count],
        source: SegmentSource::Solid,
        brightness: raw.device.brightness,
        effect_id: None,
        effect_name: None,
        animated: false,
        animation: None,
        design,
        can_change_motion,
        save_problem,
    }
}

/// The effect's brightness scales each color. A lit color stays at 1 or more, as 0 means off.
pub fn scaled_color(hue: u16, saturation: u16, brightness: u16, effect_brightness: Option<u8>) -> SegmentColor {
    if brightness == 0 {
        return DARK;
    }
    let scaled = u32::from(brightness) * u32::from(effect_brightness.unwrap_or(100)) / 100;
    SegmentColor::Color { hue, saturation, brightness: scaled.clamp(1, 100) as u16 }
}

/// `segments` normally lists the last position of each color band, counting from 0.
/// Some animations use it for group sizes instead, which do not end at the last position.
fn are_band_ends(segments: &[u16], color_count: usize, segment_count: usize, animated: bool) -> bool {
    segments.len() == color_count
        && segments.windows(2).all(|pair| pair[0] < pair[1])
        && (!animated || segments.last().is_some_and(|&last| usize::from(last) + 1 == segment_count))
}

/// Gives each segment its color, from the bands if `segments` describes them.
fn arrange_colors<Color: Clone>(
    colors: &[Color],
    segments: Option<&[u16]>,
    segment_count: usize,
    animated: bool,
    off: &Color,
) -> Vec<Color> {
    match segments.filter(|segments| are_band_ends(segments, colors.len(), segment_count, animated)) {
        Some(band_ends) => fill_bands(colors, band_ends, segment_count, off),
        None => spread_evenly(colors, segment_count),
    }
}

fn fill_bands<Color: Clone>(colors: &[Color], band_ends: &[u16], segment_count: usize, off: &Color) -> Vec<Color> {
    (0..segment_count)
        .map(|position| {
            band_ends.iter()
                .position(|&band_end| position <= usize::from(band_end))
                .map_or_else(|| off.clone(), |band| colors[band].clone())
        })
        .collect()
}

pub fn spread_evenly<Color: Clone>(colors: &[Color], segment_count: usize) -> Vec<Color> {
    (0..segment_count)
        .map(|position| colors[position * colors.len() / segment_count].clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    // Based on replies recorded from an L930 on firmware 1.4.3 Build 260430 Rel.163123

    fn device(device_on: bool, color_temp: u16) -> Value {
        json!({
            "model": "L930", "firmware": "1.4.3 Build 260430 Rel.163123", "device_on": device_on,
            "brightness": 1, "hue": 31, "saturation": 61, "color_temp": color_temp
        })
    }

    fn painted_rule(enable: bool, effect_type: &str, segments: Value, states: Value) -> Value {
        json!({
            "id": "TapoStrip_6YfOyx13ew8pUwo4QoWBOY", "name": "Effect 454", "enable": enable, "custom": true,
            "brightness": 1, "display_colors": [[0, 100, 100, 0]],
            "type": effect_type, "segments": segments, "states": states
        })
    }

    fn preset_rule(name: &str, enable: bool, display_colors: Value) -> Value {
        json!({
            "id": "TapoStrip_preset", "name": name, "enable": enable, "custom": false, "brightness": 50,
            "display_colors": display_colors, "type": null, "segments": null, "states": null
        })
    }

    fn haunted_mansion(enable: bool) -> Value {
        json!({
            "id": "TapoStrip_4rJ6JwC7I9st3tQ8j4lwlI", "name": "Haunted Mansion", "enable": enable, "custom": false,
            "brightness": 1, "display_colors": [[45, 10, 100]], "type": "random", "segments": [80], "sequence": null
        })
    }

    fn raw_data(device: Value, segment_count: Value, rule: Value, effect: Value) -> RawSegmentData {
        serde_json::from_value(json!({
            "device": device, "segment_count": segment_count,
            "segment_effect_rule": rule, "lighting_effect": effect
        })).unwrap()
    }

    fn view(device: Value, segment_count: Value, rule: Value, effect: Value) -> SegmentView {
        build_segment_view(&raw_data(device, segment_count, rule, effect))
    }

    fn color(hue: u16, saturation: u16, brightness: u16) -> SegmentColor {
        SegmentColor::Color { hue, saturation, brightness }
    }

    #[test]
    fn strip_off_is_dark() {
        let rule = painted_rule(false, "none", json!([49]), json!([[175, 9, 100, 0]]));
        let view = view(device(false, 0), json!(50), rule, haunted_mansion(false));
        assert_eq!(view.source, SegmentSource::Off);
        assert_eq!(view.segments, vec![DARK; 50]);
    }

    #[test]
    fn static_paint_fills_bands_up_to_their_last_position() {
        let rule = painted_rule(true, "none", json!([0, 4, 5, 48, 49]),
            json!([[0, 100, 100, 0], [120, 100, 100, 0], [240, 100, 100, 0], [0, 0, 0, 0], [60, 100, 100, 0]]));
        let view = view(device(true, 0), json!(50), rule, haunted_mansion(false));

        let mut expected = vec![color(0, 100, 1)];
        expected.extend(vec![color(120, 100, 1); 4]);
        expected.push(color(240, 100, 1));
        expected.extend(vec![DARK; 43]);
        expected.push(color(60, 100, 1));
        assert_eq!(view.segments, expected);
        assert_eq!(view.source, SegmentSource::SegmentEffectRule);
        assert_eq!(view.effect_name.as_deref(), Some("Effect 454"));
        assert!(!view.animated);
    }

    #[test]
    fn animated_paint_keeps_its_bands() {
        let rule = painted_rule(true, "flicker", json!([0, 4, 5, 49]),
            json!([[0, 100, 100, 0], [120, 100, 100, 0], [240, 100, 100, 0], [40, 100, 100, 0]]));
        let view = view(device(true, 0), json!(50), rule, haunted_mansion(false));
        assert!(view.animated);
        assert_eq!(view.segments[4], color(120, 100, 1));
        assert_eq!(view.segments[6..], vec![color(40, 100, 1); 44]);
    }

    #[test]
    fn animated_group_sizes_spread_the_colors() {
        let rule = painted_rule(true, "circulating", json!([50]), json!([[0, 100, 100, 0], [120, 100, 100, 0]]));
        let view = view(device(true, 0), json!(50), rule, haunted_mansion(false));
        assert_eq!(view.segments[24], color(0, 100, 1));
        assert_eq!(view.segments[25], color(120, 100, 1));
    }

    #[test]
    fn multi_color_design_reports_its_animation() {
        let multi_color_rule = |effect_type: &str, speed: u8| {
            let mut rule = painted_rule(true, effect_type, json!([49]),
                json!([[128, 100, 100, 0], [247, 89, 100, 0], [0, 100, 100, 0], [0, 9, 100, 0]]));
            rule["carousel"] = json!(1);
            rule["speed"] = json!(speed);
            rule
        };
        let moving = view(device(true, 0), json!(50), multi_color_rule("circulating", 10), haunted_mansion(false));
        assert!(moving.animated);
        assert_eq!(moving.animation, Some(SegmentAnimation {
            motion: "circulating".to_string(),
            speed: 10,
            carousel_colors: vec![color(128, 100, 1), color(247, 89, 1), color(0, 100, 1), color(0, 9, 1)],
        }));

        let still = view(device(true, 0), json!(50), multi_color_rule("none", 0), haunted_mansion(false));
        assert!(!still.animated);
        assert_eq!(still.animation, None);
    }

    #[test]
    fn presets_use_their_display_colors() {
        let cyan = view(device(true, 0), json!(50),
            preset_rule("cyan", true, json!([[186, 50, 100, 0]])), haunted_mansion(false));
        assert_eq!(cyan.segments, vec![color(186, 50, 50); 50]);
        assert!(!cyan.animated);

        let new_year = view(device(true, 0), json!(50),
            preset_rule("new_year", true, json!([[0, 87, 100, 0], [298, 58, 100, 0], [182, 94, 100, 0], [135, 80, 100, 0]])),
            haunted_mansion(false));
        assert_eq!(new_year.segments[0], color(0, 87, 50));
        assert_eq!(new_year.segments[49], color(135, 80, 50));
        assert!(new_year.animated);
        assert_eq!(new_year.animation, None);
    }

    #[test]
    fn lighting_effect_without_a_sequence_uses_its_display_colors() {
        let view = view(device(true, 0), json!(50),
            preset_rule("light_green", false, json!([[92, 49, 100, 0]])), haunted_mansion(true));
        assert_eq!(view.source, SegmentSource::LightingEffect);
        assert_eq!(view.effect_name.as_deref(), Some("Haunted Mansion"));
        assert_eq!(view.segments, vec![color(45, 10, 1); 50]);
        assert!(view.animated);
    }

    #[test]
    fn lighting_effect_spreads_its_sequence() {
        let mut effect = haunted_mansion(true);
        effect["type"] = json!("sequence");
        effect["brightness"] = json!(100);
        effect["sequence"] = json!([[198, 84, 30], [198, 10, 30]]);
        let view = view(device(true, 0), json!(50), Value::Null, effect);
        assert_eq!(view.segments[24], color(198, 84, 30));
        assert_eq!(view.segments[25], color(198, 10, 30));
    }

    #[test]
    fn solid_color_and_white_fill_the_strip() {
        let rule = || preset_rule("light_green", false, json!([[92, 49, 100, 0]]));
        let solid = view(device(true, 0), json!(50), rule(), haunted_mansion(false));
        assert_eq!(solid.source, SegmentSource::Solid);
        assert_eq!(solid.segments, vec![color(31, 61, 1); 50]);

        let white = view(device(true, 2500), json!(50), rule(), haunted_mansion(false));
        assert_eq!(white.segments, vec![SegmentColor::White { color_temp: 2500, brightness: 1 }; 50]);
    }

    #[test]
    fn running_effect_brightness_replaces_the_strip_brightness() {
        let mut strip = device(true, 0);
        strip["brightness"] = json!(7);
        let rule = |enable| painted_rule(enable, "none", json!([49]), json!([[175, 9, 100, 0]]));
        assert_eq!(view(strip.clone(), json!(50), rule(true), haunted_mansion(false)).brightness, 1);
        assert_eq!(view(strip.clone(), json!(50), rule(false), haunted_mansion(true)).brightness, 1);
        assert_eq!(view(strip, json!(50), rule(false), haunted_mansion(false)).brightness, 7);
    }

    #[test]
    fn view_reports_the_running_effects_id_and_readable_name() {
        let effect = |view: SegmentView| (view.effect_id, view.effect_name);
        let known = |id: &str, name: &str| (Some(id.to_string()), Some(name.to_string()));
        let new_year = |enable| {
            let mut rule = preset_rule("new_year", enable, json!([[0, 87, 100, 0]]));
            rule["id"] = json!("TapoStrip_0SPC7sLfhBFFpjPin9EjWi");
            rule
        };
        assert_eq!(effect(view(device(true, 0), json!(50), new_year(true), haunted_mansion(false))),
            known("TapoStrip_0SPC7sLfhBFFpjPin9EjWi", "New Year"));
        assert_eq!(effect(view(device(true, 0), json!(50), new_year(false), haunted_mansion(true))),
            known("TapoStrip_4rJ6JwC7I9st3tQ8j4lwlI", "Haunted Mansion"));
        assert_eq!(effect(view(device(true, 0), json!(50), new_year(false), haunted_mansion(false))), (None, None));
        assert_eq!(effect(view(device(false, 0), json!(50), new_year(true), haunted_mansion(false))), (None, None));
    }

    #[test]
    fn placeholder_effect_is_ignored() {
        let mut placeholder = haunted_mansion(true);
        placeholder["id"] = json!("");
        let view = view(device(true, 0), json!(50), Value::Null, placeholder);
        assert_eq!(view.source, SegmentSource::Solid);
    }

    #[test]
    fn strip_without_segments_is_one_color() {
        let view = view(device(true, 0), Value::Null, Value::Null, Value::Null);
        assert_eq!(view.segment_count, 1);
        assert_eq!(view.segments, vec![color(31, 61, 1)]);
    }

    const RED: SegmentState = [0, 100, 100, 0];
    const GREEN: SegmentState = [120, 100, 100, 0];
    const BLUE: SegmentState = [240, 100, 100, 0];

    fn still_design(segments: Value, states: Value) -> RawSegmentData {
        raw_data(device(true, 0), json!(50), painted_rule(true, "none", segments, states), haunted_mansion(false))
    }

    fn painted(positions: &[usize], hue: u16, saturation: u16, brightness: u16) -> Vec<PaintedSegment> {
        positions.iter().map(|&position| PaintedSegment { position, hue, saturation, brightness }).collect()
    }

    fn paint_blue(raw: &RawSegmentData, positions: &[usize]) -> SegmentEffect {
        assert!(build_segment_view(raw).design.is_some());
        paint_segments(raw, &painted(positions, 240, 100, 100)).unwrap()
    }

    fn assert_bands(design: &SegmentEffect, band_ends: &[u8], states: &[SegmentState]) {
        assert_eq!(design.segments.as_deref(), Some(band_ends));
        assert_eq!(design.states.as_deref(), Some(states));
    }

    fn assert_not_paintable(raw: &RawSegmentData, reason: &str) {
        assert_eq!(paint_segments(raw, &painted(&[0], 240, 100, 100)), Err(reason.to_string()));
        assert_eq!(build_segment_view(raw).design, None);
    }

    #[test]
    fn paints_the_first_middle_and_last_segment() {
        let red = still_design(json!([49]), json!([RED]));
        assert_bands(&paint_blue(&red, &[0]), &[0, 49], &[BLUE, RED]);
        assert_bands(&paint_blue(&red, &[24]), &[23, 24, 49], &[RED, BLUE, RED]);
        assert_bands(&paint_blue(&red, &[49]), &[48, 49], &[RED, BLUE]);
        assert_bands(&paint_blue(&red, &[0, 24, 49]), &[0, 23, 24, 48, 49], &[BLUE, RED, BLUE, RED, BLUE]);
    }

    #[test]
    fn painting_splits_a_band_and_merges_equal_neighbors() {
        let design = still_design(json!([9, 19, 49]), json!([RED, GREEN, BLUE]));
        assert_bands(&paint_blue(&design, &[15]), &[9, 14, 15, 19, 49], &[RED, GREEN, BLUE, GREEN, BLUE]);
        assert_bands(&paint_blue(&design, &[19]), &[9, 18, 49], &[RED, GREEN, BLUE]);

        let gap = still_design(json!([23, 24, 49]), json!([BLUE, RED, BLUE]));
        assert_bands(&paint_blue(&gap, &[24]), &[49], &[BLUE]);
    }

    #[test]
    fn painting_keeps_off_segments_off() {
        let design = still_design(json!([9, 39]), json!([RED, OFF]));
        let painted = paint_blue(&design, &[24]);
        assert_bands(&painted, &[9, 23, 24, 49], &[RED, OFF, BLUE, OFF]);
        assert_eq!(painted.display_colors, vec![RED, BLUE]);
    }

    #[test]
    fn painting_fills_the_strip_with_its_solid_color_or_white_first() {
        let paint_solid = |color_temp| {
            let solid = raw_data(device(true, color_temp), json!(50), Value::Null, haunted_mansion(false));
            let design = paint_blue(&solid, &[24]);
            assert_eq!(design.brightness, 1);
            design
        };
        assert_bands(&paint_solid(0), &[23, 24, 49], &[[31, 61, 100, 0], BLUE, [31, 61, 100, 0]]);
        assert_bands(&paint_solid(2500), &[23, 24, 49], &[[28, 70, 100, 0], BLUE, [28, 70, 100, 0]]);
        assert_bands(&paint_solid(6500), &[23, 24, 49], &[[28, 0, 100, 0], BLUE, [28, 0, 100, 0]]);
    }

    #[test]
    fn painted_design_is_custom_enabled_and_always_the_same_one() {
        let design = still_design(json!([0, 1, 2, 3, 49]),
            json!([RED, GREEN, [60, 100, 100, 0], [180, 100, 100, 0], [300, 100, 100, 0]]));
        let painted = paint_blue(&design, &[49]);
        assert_eq!(painted.r#type, Some(SegmentEffectType::None));
        assert!(painted.is_custom && painted.enabled);
        assert_eq!(painted.display_colors.len(), 4);
        assert_eq!(painted.id, PAINTED_DESIGN_ID);
        assert_eq!(painted.name, PAINTED_DESIGN_NAME);
        assert_eq!(painted, paint_blue(&design, &[49]));
    }

    #[test]
    fn repeated_paints_keep_the_brightness_of_every_segment() {
        let mut strip = device(true, 0);
        strip["brightness"] = json!(7);
        let mut rule = painted_rule(true, "none", json!([49]), json!([[0, 100, 60, 0]]));
        for position in 0..10 {
            let raw = raw_data(strip.clone(), json!(50), rule, haunted_mansion(false));
            let painted = paint_blue(&raw, &[position]);
            assert_eq!(painted.brightness, 1);
            assert_bands(&painted, &[position as u8, 49], &[BLUE, [0, 100, 60, 0]]);
            // The strip reports back what it was sent
            rule = serde_json::to_value(&painted).unwrap();
        }
    }

    #[test]
    fn painting_a_darker_shade_keeps_the_overall_brightness() {
        let mut rule = painted_rule(true, "none", json!([49]), json!([RED]));
        rule["brightness"] = json!(50);
        let red = raw_data(device(true, 0), json!(50), rule, haunted_mansion(false));
        let design = paint_segments(&red, &painted(&[0], 240, 100, 30)).unwrap();
        assert_bands(&design, &[0, 49], &[[240, 100, 30, 0], RED]);
        assert_eq!(design.brightness, 50);
    }

    #[test]
    fn segments_turned_off_merge_with_off_neighbors() {
        let design = still_design(json!([9, 19, 29, 49]), json!([RED, OFF, [200, 50, 0, 0], BLUE]));
        for (hue, saturation) in [(0, 0), (240, 100), (360, 1)] {
            let darkened = paint_segments(&design, &painted(&[9, 30], hue, saturation, 0)).unwrap();
            assert_bands(&darkened, &[8, 30, 49], &[RED, OFF, BLUE]);
            assert_eq!(darkened.display_colors, vec![RED, BLUE]);
        }
    }

    #[test]
    fn painting_every_segment_gives_one_band() {
        let design = still_design(json!([9, 19, 49]), json!([RED, GREEN, OFF]));
        let every_position: Vec<usize> = (0..50).collect();
        assert_bands(&paint_blue(&design, &every_position), &[49], &[BLUE]);
    }

    #[test]
    fn every_segment_can_be_off_and_painted_again() {
        let every_position: Vec<usize> = (0..50).collect();
        let all_off = paint_segments(&still_design(json!([49]), json!([RED])), &painted(&every_position, 240, 100, 0)).unwrap();
        assert_bands(&all_off, &[49], &[OFF]);
        assert!(all_off.display_colors.is_empty());

        let rule = serde_json::to_value(&all_off).unwrap();
        let raw = raw_data(device(true, 0), json!(50), rule, haunted_mansion(false));
        assert_eq!(build_segment_view(&raw).segments, vec![DARK; 50]);
        assert_bands(&paint_blue(&raw, &[24]), &[23, 24, 49], &[OFF, BLUE, OFF]);
    }

    #[test]
    fn painting_needs_a_lit_strip_without_a_scene() {
        let running = |rule, effect| raw_data(device(true, 0), json!(50), rule, effect);
        assert_not_paintable(&raw_data(device(false, 0), json!(50), Value::Null, Value::Null), "The strip is off");
        assert_not_paintable(&running(preset_rule("cyan", true, json!([[186, 50, 100, 0]])), Value::Null),
            "A scene is running");
        assert_not_paintable(&running(Value::Null, haunted_mansion(true)), "A scene is running");
        assert_not_paintable(&raw_data(device(true, 0), Value::Null, Value::Null, Value::Null),
            "This strip has no segment support");
    }

    #[test]
    fn painting_rejects_invalid_positions_and_colors() {
        let red = still_design(json!([49]), json!([RED]));
        assert!(paint_segments(&red, &[]).is_err());
        assert!(paint_segments(&red, &painted(&[50], 240, 100, 100)).is_err());
        assert!(paint_segments(&red, &painted(&[0, 50], 240, 100, 100)).is_err());
        assert!(paint_segments(&red, &painted(&[0], 361, 100, 100)).is_err());
        assert!(paint_segments(&red, &painted(&[0], 240, 101, 100)).is_err());
        assert!(paint_segments(&red, &painted(&[0], 240, 100, 101)).is_err());
        assert!(paint_segments(&red, &painted(&[0], 360, 100, 100)).is_ok());
    }

    #[test]
    fn one_invalid_entry_rejects_the_whole_request() {
        let red = still_design(json!([49]), json!([RED]));
        for invalid in [painted(&[50], 240, 100, 100), painted(&[1], 361, 100, 100)] {
            let request = [painted(&[0], 240, 100, 100), invalid, painted(&[2], 120, 100, 100)].concat();
            assert!(paint_segments(&red, &request).is_err());
        }
    }

    #[test]
    fn one_request_paints_segments_in_different_colors() {
        let red = still_design(json!([49]), json!([RED]));
        let request: Vec<PaintedSegment> = serde_json::from_value(json!([
            { "position": 49, "hue": 120, "saturation": 100, "brightness": 100 },
            { "position": 0, "hue": 240, "saturation": 100, "brightness": 100 },
            { "position": 24, "hue": 60, "saturation": 80, "brightness": 30 },
            { "position": 25, "hue": 60, "saturation": 80, "brightness": 0 },
        ])).unwrap();
        assert_bands(&paint_segments(&red, &request).unwrap(),
            &[0, 23, 24, 25, 48, 49], &[BLUE, RED, [60, 80, 30, 0], OFF, RED, GREEN]);
    }

    #[test]
    fn the_last_color_wins_for_a_position_listed_twice() {
        let red = still_design(json!([49]), json!([RED]));
        let request = [painted(&[0, 1], 240, 100, 100), painted(&[0], 120, 100, 100)].concat();
        assert_bands(&paint_segments(&red, &request).unwrap(), &[0, 1, 49], &[GREEN, BLUE, RED]);
    }

    #[test]
    fn design_reports_the_unscaled_colors() {
        let still = build_segment_view(&still_design(json!([9, 49]), json!([[0, 100, 60, 0], OFF])));
        assert_eq!(still.brightness, 1);
        assert_eq!(still.segments[0], color(0, 100, 1));
        assert_eq!(still.design, Some([vec![color(0, 100, 60); 10], vec![DARK; 40]].concat()));

        let solid = view(device(true, 0), json!(50), Value::Null, haunted_mansion(false));
        assert_eq!(solid.segments, vec![color(31, 61, 1); 50]);
        assert_eq!(solid.design, Some(vec![color(31, 61, 100); 50]));

        let white = view(device(true, 2500), json!(50), Value::Null, haunted_mansion(false));
        assert_eq!(white.design, Some(vec![color(28, 70, 100); 50]));
    }

    const MOTIONS: [SegmentEffectType; 6] = [
        SegmentEffectType::Flicker, SegmentEffectType::Breathe, SegmentEffectType::Circulating,
        SegmentEffectType::Chasing, SegmentEffectType::Bloom, SegmentEffectType::Stacking,
    ];

    /// The strip reports back what it was sent.
    fn strip_running(design: &SegmentEffect) -> RawSegmentData {
        raw_data(device(true, 0), json!(50), serde_json::to_value(design).unwrap(), haunted_mansion(false))
    }

    fn start_motion(raw: &RawSegmentData, motion: SegmentEffectType, speed: u8) -> SegmentEffect {
        assert!(build_segment_view(raw).can_change_motion);
        change_motion(raw, motion, speed).unwrap()
    }

    fn assert_motion_rejected(raw: &RawSegmentData, reason: &str) {
        for motion in [SegmentEffectType::Flicker, SegmentEffectType::None] {
            assert_eq!(change_motion(raw, motion, 5), Err(reason.to_string()));
        }
        assert!(!build_segment_view(raw).can_change_motion);
    }

    #[test]
    fn every_motion_keeps_the_bands_colors_and_brightness() {
        let states = [RED, GREEN, [240, 100, 60, 0], OFF];
        let mut rule = painted_rule(true, "none", json!([9, 24, 39, 49]), json!(states));
        rule["brightness"] = json!(50);
        let still = raw_data(device(true, 0), json!(50), rule, haunted_mansion(false));
        for motion in MOTIONS {
            let moving = start_motion(&still, motion.clone(), 5);
            assert_bands(&moving, &[9, 24, 39, 49], &states);
            assert_eq!(moving.brightness, 50);
            assert_eq!(moving.r#type, Some(motion));
            assert_eq!(moving.id, PAINTED_DESIGN_ID);
        }
    }

    #[test]
    fn a_motion_starts_from_a_solid_color_or_white() {
        for (color_temp, state) in [(0, [31, 61, 100, 0]), (2500, [28, 70, 100, 0])] {
            let solid = raw_data(device(true, color_temp), json!(50), Value::Null, haunted_mansion(false));
            let moving = start_motion(&solid, SegmentEffectType::Breathe, 5);
            assert_bands(&moving, &[49], &[state]);
            assert_eq!(moving.brightness, 1);
        }
    }

    #[test]
    fn a_running_motion_can_change_its_type_and_speed() {
        let still = still_design(json!([9, 49]), json!([RED, [240, 100, 60, 0]]));
        let flickering = strip_running(&start_motion(&still, SegmentEffectType::Flicker, 5));
        for (motion, speed) in [(SegmentEffectType::Flicker, 10), (SegmentEffectType::Chasing, 1)] {
            let changed = start_motion(&flickering, motion.clone(), speed);
            assert_bands(&changed, &[9, 49], &[RED, [240, 100, 60, 0]]);
            assert_eq!((changed.r#type, changed.speed, changed.brightness), (Some(motion), Some(speed), 1));
        }
    }

    #[test]
    fn still_brings_back_the_original_design() {
        let original = paint_blue(&still_design(json!([9, 39]), json!([[0, 100, 60, 0], GREEN])), &[24]);
        let original_view = build_segment_view(&strip_running(&original));
        for motion in MOTIONS {
            let moving = strip_running(&start_motion(&strip_running(&original), motion, 5));
            let still = start_motion(&moving, SegmentEffectType::None, 5);
            assert_eq!(still, original.clone().with_speed(0).with_carousel(false));
            assert_eq!(build_segment_view(&strip_running(&still)), original_view);
        }
    }

    #[test]
    fn a_motion_request_contains_its_type_speed_and_carousel() {
        let red = still_design(json!([49]), json!([RED]));
        let names = ["flicker", "breathe", "circulating", "chasing", "bloom", "stacking"];
        let choices = MOTIONS.into_iter().zip(names).map(|(motion, name)| (motion, name, 7));
        for (motion, name, sent_speed) in choices.chain([(SegmentEffectType::None, "none", 0)]) {
            let request = serde_json::to_value(start_motion(&red, motion, 7)).unwrap();
            assert_eq!(request["type"], json!(name));
            assert_eq!(request["speed"], json!(sent_speed));
            assert_eq!(request["carousel"], json!(0));
        }
    }

    #[test]
    fn painting_without_a_motion_sends_no_speed_or_carousel() {
        let solid = |color_temp| raw_data(device(true, color_temp), json!(50), Value::Null, haunted_mansion(false));
        let mut still_color_cycle = painted_rule(true, "none", json!([49]), json!([RED]));
        still_color_cycle["carousel"] = json!(1);
        still_color_cycle["speed"] = json!(0);
        for (raw, unpainted) in [
            (still_design(json!([49]), json!([RED])), RED),
            (raw_data(device(true, 0), json!(50), still_color_cycle, haunted_mansion(false)), RED),
            (solid(0), [31, 61, 100, 0]),
            (solid(2500), [28, 70, 100, 0]),
        ] {
            assert_eq!(serde_json::to_value(paint_blue(&raw, &[0])).unwrap(), json!({
                "brightness": 1, "custom": 1, "deviceType": "strip", "display_colors": [BLUE, unpainted], "enable": 1,
                "id": PAINTED_DESIGN_ID, "name": PAINTED_DESIGN_NAME, "segments": [0, 49], "states": [BLUE, unpainted],
                "type": "none"
            }));
        }
    }

    #[test]
    fn painting_keeps_the_running_motion_its_speed_and_brightness() {
        for motion in MOTIONS {
            let mut rule = painted_rule(true, "none", json!([9, 49]), json!([RED, [0, 100, 60, 0]]));
            rule["brightness"] = json!(50);
            let still = raw_data(device(true, 0), json!(50), rule, haunted_mansion(false));
            let moving = start_motion(&still, motion.clone(), 7);
            let painted = paint_blue(&strip_running(&moving), &[24]);
            assert_bands(&painted, &[9, 23, 24, 49], &[RED, [0, 100, 60, 0], BLUE, [0, 100, 60, 0]]);
            assert_eq!((&painted.r#type, painted.speed, painted.carousel), (&Some(motion), Some(7), Some(false)));
            assert_eq!(painted.brightness, 50);
            assert_eq!(painted.id, PAINTED_DESIGN_ID);
        }
    }

    #[test]
    fn segments_can_be_turned_off_and_all_painted_during_a_motion() {
        let every_position: Vec<usize> = (0..50).collect();
        let red = still_design(json!([49]), json!([RED]));
        let mut moving = start_motion(&red, SegmentEffectType::Chasing, 3);
        let strokes: [(&[usize], u16, &[u8], &[SegmentState]); 3] = [
            (&[0, 1], 0, &[1, 49], &[OFF, RED]),
            (&every_position, 0, &[49], &[OFF]),
            (&every_position, 100, &[49], &[BLUE]),
        ];
        for (positions, brightness, band_ends, states) in strokes {
            moving = paint_segments(&strip_running(&moving), &painted(positions, 240, 100, brightness)).unwrap();
            assert_bands(&moving, band_ends, states);
            assert_eq!((&moving.r#type, moving.speed), (&Some(SegmentEffectType::Chasing), Some(3)));
        }
    }

    #[test]
    fn painting_during_a_motion_sends_a_speed_from_1_to_10() {
        for (reported_speed, sent_speed) in [(Value::Null, 5), (json!(0), 1), (json!(10), 10), (json!(11), 10)] {
            let mut rule = painted_rule(true, "flicker", json!([49]), json!([RED]));
            rule["speed"] = reported_speed;
            let flickering = raw_data(device(true, 0), json!(50), rule, haunted_mansion(false));
            assert_eq!(paint_blue(&flickering, &[0]).speed, Some(sent_speed));
        }
    }

    #[test]
    fn painting_and_changing_the_motion_work_in_either_order() {
        let still = still_design(json!([9, 39]), json!([RED, GREEN]));
        let flickering = strip_running(&start_motion(&still, SegmentEffectType::Flicker, 5));
        for raw in [&still, &flickering] {
            let painted_first = start_motion(&strip_running(&paint_blue(raw, &[24])), SegmentEffectType::Bloom, 8);
            let painted_last = paint_blue(&strip_running(&start_motion(raw, SegmentEffectType::Bloom, 8)), &[24]);
            assert_eq!(painted_first, painted_last);
            assert_bands(&painted_last, &[9, 23, 24, 39, 49], &[RED, GREEN, BLUE, GREEN, OFF]);
        }
    }

    #[test]
    fn design_reports_the_unscaled_colors_of_a_motion() {
        let still = still_design(json!([9, 39]), json!([[0, 100, 60, 0], GREEN]));
        let expected = [vec![color(0, 100, 60); 10], vec![color(120, 100, 100); 30], vec![DARK; 10]].concat();
        for motion in MOTIONS {
            let view = build_segment_view(&strip_running(&start_motion(&still, motion, 5)));
            assert!(view.animated);
            assert_eq!(view.segments[0], color(0, 100, 1));
            assert_eq!(view.design.as_ref(), Some(&expected));
        }
    }

    #[test]
    fn painting_rejects_running_color_cycles_and_unclear_motions() {
        let running = |rule| raw_data(device(true, 0), json!(50), rule, haunted_mansion(false));
        let mut color_cycle = painted_rule(true, "circulating", json!([49]), json!([RED]));
        color_cycle["carousel"] = json!(1);
        assert_not_paintable(&running(color_cycle), "A color cycle is running");
        for segments in [json!([50]), json!([9, 48]), json!([49, 9]), json!([9, 29, 49]), Value::Null] {
            assert_not_paintable(&running(painted_rule(true, "flicker", segments, json!([RED, GREEN]))),
                "The colors of the running motion are unclear");
        }
        for (effect_type, states) in [("random", json!([RED])), ("flicker", Value::Null)] {
            assert_not_paintable(&running(painted_rule(true, effect_type, json!([49]), states)),
                "The colors of the running motion are unclear");
        }

        let flicker = || painted_rule(true, "flicker", json!([49]), json!([RED]));
        assert_not_paintable(&raw_data(device(false, 0), json!(50), flicker(), Value::Null), "The strip is off");
        assert_not_paintable(&raw_data(device(true, 0), Value::Null, flicker(), Value::Null),
            "This strip has no segment support");
    }

    #[test]
    fn a_motion_needs_a_lit_strip_with_clear_colors() {
        let running = |rule, effect| raw_data(device(true, 0), json!(50), rule, effect);
        for effect_type in ["none", "circulating"] {
            let mut color_cycle = painted_rule(true, effect_type, json!([49]), json!([RED]));
            color_cycle["carousel"] = json!(1);
            assert_motion_rejected(&running(color_cycle, Value::Null), "A color cycle is running");
        }
        for segments in [json!([50]), json!([9, 48]), json!([49, 9]), json!([9, 29, 49]), Value::Null] {
            assert_motion_rejected(&running(painted_rule(true, "flicker", segments, json!([RED, GREEN])), Value::Null),
                "The colors of the running motion are unclear");
        }
        assert_motion_rejected(&running(painted_rule(true, "random", json!([49]), json!([RED])), Value::Null),
            "The colors of the running motion are unclear");
        assert_motion_rejected(&running(preset_rule("cyan", true, json!([[186, 50, 100, 0]])), Value::Null),
            "A scene is running");
        assert_motion_rejected(&running(Value::Null, haunted_mansion(true)), "A scene is running");

        let flicker = || painted_rule(true, "flicker", json!([49]), json!([RED]));
        assert_motion_rejected(&raw_data(device(false, 0), json!(50), flicker(), Value::Null), "The strip is off");
        assert_motion_rejected(&raw_data(device(true, 0), Value::Null, flicker(), Value::Null),
            "This strip has no segment support");
    }

    #[test]
    fn a_motion_rejects_a_speed_outside_1_to_10() {
        let red = still_design(json!([49]), json!([RED]));
        for speed in [0, 11] {
            assert_eq!(change_motion(&red, SegmentEffectType::Flicker, speed), Err(format!("Invalid speed: {}", speed)));
        }
        for speed in [1, 10] {
            assert_eq!(start_motion(&red, SegmentEffectType::Flicker, speed).speed, Some(speed));
        }
    }

    /// Checks that the replacement is still, keeps the brightness and can be painted and moved.
    fn assert_replaced(raw: &RawSegmentData, overall_brightness: u8, band_ends: &[u8], states: &[SegmentState]) {
        assert_eq!(build_segment_view(raw).design, None);
        let design = start_painting(raw).unwrap();
        assert_bands(&design, band_ends, states);
        assert_eq!(design.brightness, overall_brightness);
        assert_eq!((&design.r#type, design.speed, design.carousel), (&Some(SegmentEffectType::None), Some(0), Some(false)));
        assert_eq!(design.id, PAINTED_DESIGN_ID);

        let view = build_segment_view(&strip_running(&design));
        assert!(!view.animated);
        assert!(view.design.is_some() && view.can_change_motion);
    }

    #[test]
    fn start_painting_replaces_a_preset() {
        let fireworks = preset_rule("fireworks", true,
            json!([[20, 87, 100, 0], [192, 78, 100, 0], [298, 58, 60, 0], [216, 46, 100, 0]]));
        assert_replaced(&raw_data(device(true, 0), json!(50), fireworks, haunted_mansion(false)), 50,
            &[12, 24, 37, 49], &[[20, 87, 100, 0], [192, 78, 100, 0], [298, 58, 60, 0], [216, 46, 100, 0]]);
    }

    #[test]
    fn start_painting_replaces_an_older_effect() {
        assert_replaced(&raw_data(device(true, 0), json!(50), Value::Null, haunted_mansion(true)), 1,
            &[49], &[[45, 10, 100, 0]]);

        let mut christmas = haunted_mansion(true);
        christmas["brightness"] = json!(40);
        christmas["sequence"] = json!([[136, 98, 100], [350, 97, 30]]);
        assert_replaced(&raw_data(device(true, 0), json!(50), Value::Null, christmas), 40,
            &[24, 49], &[[136, 98, 100, 0], [350, 97, 30, 0]]);
    }

    #[test]
    fn start_painting_keeps_the_motion_and_speed_of_a_custom_effect() {
        let mut color_cycle = painted_rule(true, "circulating", json!([49]), json!([RED, [120, 100, 60, 0]]));
        color_cycle["brightness"] = json!(30);
        color_cycle["speed"] = json!(7);
        let mut unclear_motion = color_cycle.clone();
        color_cycle["carousel"] = json!(1);
        unclear_motion["segments"] = json!([50]);
        for rule in [color_cycle, unclear_motion] {
            let raw = raw_data(device(true, 0), json!(50), rule, haunted_mansion(false));
            assert_eq!(build_segment_view(&raw).design, None);
            let design = start_painting(&raw).unwrap();
            assert_bands(&design, &[24, 49], &[RED, [120, 100, 60, 0]]);
            assert_eq!(design.brightness, 30);
            for moving in [&design, &paint_blue(&strip_running(&design), &[0])] {
                assert_eq!((&moving.r#type, moving.speed, moving.carousel),
                    (&Some(SegmentEffectType::Circulating), Some(7), Some(false)));
            }
        }
    }

    #[test]
    fn start_painting_stills_an_unknown_motion() {
        let mut rule = painted_rule(true, "random", json!([50]), json!([RED, GREEN]));
        rule["speed"] = json!(7);
        assert_replaced(&raw_data(device(true, 0), json!(50), rule, haunted_mansion(false)), 1,
            &[24, 49], &[RED, GREEN]);
    }

    #[test]
    fn start_painting_without_known_colors_uses_the_strips_own_color_or_white() {
        let mut effect = haunted_mansion(true);
        effect["display_colors"] = json!([]);
        effect["brightness"] = json!(80);
        for (color_temp, state) in [(0, [31, 61, 100, 0]), (2500, [28, 70, 100, 0])] {
            let strip = || device(true, color_temp);
            assert_replaced(&raw_data(strip(), json!(50), preset_rule("unknown", true, json!([])), Value::Null), 50,
                &[49], &[state]);
            assert_replaced(&raw_data(strip(), json!(50), Value::Null, effect.clone()), 80, &[49], &[state]);
        }
    }

    #[test]
    fn start_painting_needs_a_lit_strip_with_segments() {
        let cyan = || preset_rule("cyan", true, json!([[186, 50, 100, 0]]));
        assert_eq!(start_painting(&raw_data(device(false, 0), json!(50), cyan(), Value::Null)),
            Err("The strip is off".to_string()));
        for segment_count in [Value::Null, json!(0)] {
            assert_eq!(start_painting(&raw_data(device(true, 0), segment_count, cyan(), Value::Null)),
                Err("This strip has no segment support".to_string()));
        }
    }

    #[test]
    fn a_look_keeps_the_unscaled_colors_of_a_design_with_or_without_its_motion() {
        // The overall brightness is 1
        let still = still_design(json!([9, 49]), json!([[0, 100, 60, 0], GREEN]));
        let expected_colors = [vec![[0, 100, 60, 0]; 10], vec![GREEN; 40]].concat();
        assert_eq!(read_look(&still), Ok(Look { colors: expected_colors.clone(), motion: SegmentEffectType::None, speed: 0 }));
        assert_eq!(build_segment_view(&still).save_problem, None);
        for motion in MOTIONS {
            let moving = strip_running(&start_motion(&still, motion.clone(), 7));
            assert_eq!(read_look(&moving), Ok(Look { colors: expected_colors.clone(), motion, speed: 7 }));
        }
    }

    #[test]
    fn a_look_keeps_a_plain_color_or_white_at_full_strength() {
        for (color_temp, state) in [(0, [31, 61, 100, 0]), (2500, [28, 70, 100, 0])] {
            let solid = raw_data(device(true, color_temp), json!(50), Value::Null, haunted_mansion(false));
            assert_eq!(read_look(&solid), Ok(Look { colors: vec![state; 50], motion: SegmentEffectType::None, speed: 0 }));
        }
    }

    #[test]
    fn a_look_cannot_be_read_from_a_scene_a_color_cycle_or_a_strip_that_is_off() {
        let running = |rule, effect| raw_data(device(true, 0), json!(50), rule, effect);
        let mut color_cycle = painted_rule(true, "circulating", json!([49]), json!([RED]));
        color_cycle["carousel"] = json!(1);
        let mut still_color_cycle = painted_rule(true, "none", json!([49]), json!([RED]));
        still_color_cycle["carousel"] = json!(1);
        for (raw, reason) in [
            (running(color_cycle, Value::Null), "A color cycle is running"),
            (running(still_color_cycle, Value::Null), "A color cycle is running"),
            (running(preset_rule("cyan", true, json!([[186, 50, 100, 0]])), Value::Null), "A scene is running"),
            (running(Value::Null, haunted_mansion(true)), "A scene is running"),
            (raw_data(device(false, 0), json!(50), painted_rule(true, "none", json!([49]), json!([RED])), Value::Null), "The strip is off"),
        ] {
            assert_eq!(read_look(&raw), Err(reason.to_string()));
            assert_eq!(build_segment_view(&raw).save_problem.as_deref(), Some(reason));
        }
    }
}
