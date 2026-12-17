use serde::Serialize;

use crate::device::RawSegmentData;

#[derive(Debug, Clone, PartialEq, Serialize)]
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
    pub effect_name: Option<String>,
    pub animated: bool,
    /// Known only for custom segment effects.
    pub animation: Option<SegmentAnimation>,
}

/// Converts the strip's raw data into one color per segment.
pub fn build_segment_view(raw: &RawSegmentData) -> SegmentView {
    let segment_count = usize::from(raw.segment_count.unwrap_or(1).max(1));

    if !raw.device.device_on {
        return SegmentView {
            segment_count,
            segments: vec![DARK; segment_count],
            source: SegmentSource::Off,
            brightness: raw.device.brightness,
            effect_name: None,
            animated: false,
            animation: None,
        };
    }

    // An effect with an empty id is a placeholder
    if let Some(rule) = raw.segment_effect_rule.as_ref().filter(|rule| rule.enable && !rule.id.is_empty()) {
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
            let band_ends = rule.segments.as_deref()
                .filter(|band_ends| are_band_ends(band_ends, colors.len(), segment_count, animated));
            let segments = match band_ends {
                Some(band_ends) => paint_bands(&colors, band_ends, segment_count),
                None => spread_evenly(&colors, segment_count),
            };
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
                effect_name: Some(rule.name.clone()),
                animated,
                animation,
            };
        }
    }

    if let Some(effect) = raw.lighting_effect.as_ref().filter(|effect| effect.enable && !effect.id.is_empty()) {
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
                effect_name: Some(effect.name.clone()),
                animated: effect.r#type.as_deref() != Some("static"),
                animation: None,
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
        effect_name: None,
        animated: false,
        animation: None,
    }
}

/// The effect's brightness scales each color. A lit color stays at 1 or more, as 0 means off.
fn scaled_color(hue: u16, saturation: u16, brightness: u16, effect_brightness: Option<u8>) -> SegmentColor {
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

fn paint_bands(colors: &[SegmentColor], band_ends: &[u16], segment_count: usize) -> Vec<SegmentColor> {
    (0..segment_count)
        .map(|position| {
            band_ends.iter()
                .position(|&band_end| position <= usize::from(band_end))
                .map_or(DARK, |band| colors[band].clone())
        })
        .collect()
}

fn spread_evenly(colors: &[SegmentColor], segment_count: usize) -> Vec<SegmentColor> {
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

    fn view(device: Value, segment_count: Value, rule: Value, effect: Value) -> SegmentView {
        let raw: RawSegmentData = serde_json::from_value(json!({
            "device": device, "segment_count": segment_count,
            "segment_effect_rule": rule, "lighting_effect": effect
        })).unwrap();
        build_segment_view(&raw)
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
}
