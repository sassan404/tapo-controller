use std::future::Future;
use tapo::requests::SegmentEffect;
use tapo::responses::SegmentEffectRuleResult;

use crate::device::RawSegmentData;
use crate::scenes::{scene_effect, SceneEffect};
use crate::segments::{build_segment_view, running_lighting_effect, running_segment_effect_rule, start_painting};

#[derive(Debug, Clone)]
pub enum StripWrite {
    Effect(SceneEffect),
    /// Sent in one request with the power, so that a strip that was off does not light up.
    Color { hue: u16, saturation: u8, brightness: u8, device_on: bool },
    White { color_temp: u16, brightness: u8, device_on: bool },
    On,
    Off,
}

/// What the music needs from a strip. Neither method waits for other changes.
pub trait StripAccess: Sync {
    fn read(&self) -> impl Future<Output = Result<RawSegmentData, String>> + Send;
    fn write(&self, write: StripWrite) -> impl Future<Output = Result<(), String>> + Send;
}

fn set_brightness(earlier: &mut RawSegmentData, brightness: u8) {
    let rule_runs = running_segment_effect_rule(earlier).is_some();
    let effect_runs = running_lighting_effect(earlier).is_some();
    match (&mut earlier.segment_effect_rule, &mut earlier.lighting_effect) {
        (Some(rule), _) if rule_runs => rule.brightness = Some(brightness),
        (_, Some(effect)) if effect_runs => effect.brightness = Some(brightness),
        _ => earlier.device.brightness = brightness,
    }
}

/// How the lights look when the strip is on.
pub fn lit_view(raw: &RawSegmentData) -> crate::segments::SegmentView {
    let mut lit = raw.clone();
    lit.device.device_on = true;
    build_segment_view(&lit)
}

/// Rebuilds the request for an effect from what the strip reported about it.
fn reported_effect(rule: &SegmentEffectRuleResult, brightness: u8) -> Option<SegmentEffect> {
    let is_custom = rule.custom == Some(true);
    let motion = match &rule.r#type {
        Some(name) => Some(serde_json::from_value(name.as_str().into()).ok()?),
        None => None,
    };
    let segments = match &rule.segments {
        Some(segments) => Some(segments.iter().map(|&segment| u8::try_from(segment)).collect::<Result<_, _>>().ok()?),
        None => None,
    };
    Some(SegmentEffect {
        brightness,
        is_custom,
        device_type: is_custom.then(|| "strip".to_string()),
        display_colors: rule.display_colors.clone(),
        enabled: true,
        id: rule.id.clone(),
        name: rule.name.clone(),
        segments,
        states: rule.states.clone(),
        r#type: motion,
        speed: rule.speed,
        carousel: rule.carousel,
    })
}

/// Returns the writes that bring the earlier lights back, and whether only their colors can return.
fn restoring_writes(earlier: &RawSegmentData) -> Result<(Vec<StripWrite>, bool), String> {
    let device_on = earlier.device.device_on;
    let brightness = earlier.device.brightness.clamp(1, 100);

    let running_effect = if let Some(rule) = running_segment_effect_rule(earlier) {
        let brightness = rule.brightness.unwrap_or(brightness);
        let built_in = if rule.custom == Some(true) { None } else { scene_effect(&rule.id, brightness) };
        Some(built_in.or_else(|| reported_effect(rule, brightness).map(SceneEffect::Segment)))
    } else {
        running_lighting_effect(earlier)
            .map(|effect| scene_effect(&effect.id, effect.brightness.unwrap_or(brightness)))
    };
    let Some(effect) = running_effect else {
        let write = if earlier.device.color_temp > 0 {
            StripWrite::White { color_temp: earlier.device.color_temp, brightness, device_on }
        } else {
            let saturation = earlier.device.saturation.unwrap_or(0).clamp(1, 100) as u8;
            StripWrite::Color { hue: earlier.device.hue.unwrap_or(0), saturation, brightness, device_on }
        };
        return Ok((vec![write], false));
    };

    let only_colors = effect.is_none();
    let effect = match effect {
        Some(effect) => effect,
        None => {
            let mut lit = earlier.clone();
            lit.device.device_on = true;
            SceneEffect::Segment(start_painting(&lit)?)
        }
    };
    let mut writes = vec![StripWrite::Effect(effect)];
    if !device_on {
        writes.push(StripWrite::Off);
    }
    Ok((writes, only_colors))
}

/// Brings the lights back at this overall brightness and checks that the strip took them.
/// The error completes the sentence "Your earlier lights could not be fully restored: ...".
pub async fn restore_lights(
    strip: &impl StripAccess,
    mut earlier: RawSegmentData,
    brightness: u8,
) -> Result<(), String> {
    set_brightness(&mut earlier, brightness);
    let (writes, only_colors) = restoring_writes(&earlier)?;
    for write in writes {
        strip.write(write).await?;
    }
    if only_colors {
        return Err("this effect is unknown to the app, so only its colors are back".to_string());
    }

    let actual_raw = strip.read().await?;
    let (expected, actual) = (lit_view(&earlier), lit_view(&actual_raw));
    let is_scene = expected.effect_id.is_some()
        && running_segment_effect_rule(&earlier).is_none_or(|rule| rule.custom != Some(true));
    let is_restored = earlier.device.device_on == actual_raw.device.device_on
        && expected.source == actual.source
        && expected.effect_id == actual.effect_id
        && expected.brightness == actual.brightness
        // A built-in scene can report its colors differently, depending on which app started it
        && (is_scene || expected.segments == actual.segments && expected.animation == actual.animation);
    if is_restored {
        Ok(())
    } else {
        Err("the strip shows something else now".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use tapo::requests::{LightingEffect, LightingEffectPreset, SegmentEffectPreset, SegmentEffectType};
    use crate::music::fake_strip::{strip_data, FakeStrip};
    use crate::music::frame::Frame;

    fn rule(effect: SegmentEffect) -> Value {
        serde_json::to_value(effect).unwrap()
    }

    fn painted(motion: SegmentEffectType, speed: u8) -> Value {
        let design = build_design_for_test(motion.clone());
        rule(if motion == SegmentEffectType::None { design } else { design.with_speed(speed).with_carousel(false) })
    }

    fn build_design_for_test(motion: SegmentEffectType) -> SegmentEffect {
        let states = [vec![[0, 100, 100, 0]; 10], vec![[120, 100, 60, 0]; 30], vec![[0, 0, 0, 0]; 10]].concat();
        crate::segments::build_design(states, 40, motion).unwrap().with_id("TapoController_PaintedSegments")
    }

    fn classic(preset: LightingEffectPreset) -> Value {
        serde_json::to_value(LightingEffect::from(preset).with_brightness(35)).unwrap()
    }

    /// Every kind of light, on and off.
    fn every_kind_of_light() -> Vec<(&'static str, RawSegmentData)> {
        let kinds = [
            ("still design", painted(SegmentEffectType::None, 0), Value::Null, 0),
            ("design with a motion", painted(SegmentEffectType::Chasing, 7), Value::Null, 0),
            ("scene", rule(SegmentEffect::from(SegmentEffectPreset::NewYear).with_brightness(25)), Value::Null, 0),
            ("classic scene", Value::Null, classic(LightingEffectPreset::Aurora), 0),
            ("color", Value::Null, Value::Null, 0),
            ("white", Value::Null, Value::Null, 2700),
        ];
        kinds.into_iter()
            .flat_map(|(name, rule, effect, color_temp)| [
                (name, strip_data(true, color_temp, rule.clone(), effect.clone())),
                (name, strip_data(false, color_temp, rule, effect)),
            ])
            .collect()
    }

    /// Shows a frame of music, as the music does after it starts.
    async fn play_music(strip: &FakeStrip) {
        let frame = Frame::still(vec![[200, 100, 80, 0]; 50]);
        strip.write(StripWrite::Effect(SceneEffect::Segment(frame.design(60).unwrap()))).await.unwrap();
        strip.write(StripWrite::On).await.unwrap();
    }

    #[tokio::test]
    async fn every_kind_of_light_comes_back() {
        for (name, earlier) in every_kind_of_light() {
            let strip = FakeStrip::new(earlier.clone());
            play_music(&strip).await;
            let brightness = lit_view(&earlier).brightness;
            assert_eq!(restore_lights(&strip, earlier.clone(), brightness).await, Ok(()), "{name}");
            assert_eq!(lit_view(&strip.raw()), lit_view(&earlier), "{name}");
            assert_eq!(strip.raw().device.device_on, earlier.device.device_on, "{name}");
        }
    }

    #[tokio::test]
    async fn lights_come_back_at_the_brightness_chosen_meanwhile() {
        for (name, earlier) in every_kind_of_light() {
            let strip = FakeStrip::new(earlier.clone());
            play_music(&strip).await;
            assert_eq!(restore_lights(&strip, earlier, 17).await, Ok(()), "{name}");
            assert_eq!(lit_view(&strip.raw()).brightness, 17, "{name}");
        }
    }

    #[tokio::test]
    async fn an_unknown_effect_comes_back_as_its_colors_and_says_so() {
        let mut unknown_classic = classic(LightingEffectPreset::Aurora);
        unknown_classic["id"] = json!("custom_effect_from_the_phone");
        let unknown_motion = json!({
            "id": "TapoStrip_custom", "name": "Mine", "enable": 1, "custom": 1, "brightness": 50,
            "display_colors": [[0, 100, 100, 0]], "type": "random", "segments": [49], "states": [[0, 100, 100, 0]]
        });
        for earlier in [strip_data(true, 0, Value::Null, unknown_classic), strip_data(true, 0, unknown_motion, Value::Null)] {
            let strip = FakeStrip::new(earlier.clone());
            play_music(&strip).await;
            let result = restore_lights(&strip, earlier.clone(), lit_view(&earlier).brightness).await;
            assert_eq!(result, Err("this effect is unknown to the app, so only its colors are back".to_string()));
            let restored = build_segment_view(&strip.raw());
            assert_eq!(restored.design.unwrap().len(), 50);
            assert_eq!(restored.brightness, build_segment_view(&earlier).brightness);
        }
    }

    #[tokio::test]
    async fn a_strip_that_was_off_does_not_light_up_in_a_plain_color() {
        let earlier = strip_data(false, 0, Value::Null, Value::Null);
        let strip = FakeStrip::new(earlier.clone());
        restore_lights(&strip, earlier, 60).await.unwrap();
        assert!(matches!(strip.writes.lock().unwrap()[..], [StripWrite::Color { device_on: false, .. }]));
    }
}
