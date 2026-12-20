use serde::{Deserialize, Serialize};

use super::TapoResponseExt;
use crate::utils::{bool_from_int_or_bool, option_bool_from_int_or_bool};

/// The number of segments of an L920 or L930.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceSegmentResult {
    /// Number of individually addressable segments.
    pub segment: u16,
}
impl TapoResponseExt for DeviceSegmentResult {}

/// The active segment effect rule, with the field names that the device uses.
/// An empty `id` marks a placeholder: no rule has been applied.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(missing_docs)]
pub struct SegmentEffectRuleResult {
    pub id: String,
    pub name: String,
    #[serde(deserialize_with = "bool_from_int_or_bool")]
    pub enable: bool,
    #[serde(default, deserialize_with = "option_bool_from_int_or_bool")]
    pub custom: Option<bool>,
    pub brightness: Option<u8>,
    #[serde(default)]
    pub display_colors: Vec<[u16; 4]>,
    /// Missing for built-in presets, as are `segments` and `states`.
    pub r#type: Option<String>,
    pub segments: Option<Vec<u16>>,
    /// Hue, saturation, brightness and 0 for each state.
    pub states: Option<Vec<[u16; 4]>>,
    /// Whether the strip takes the states in turn, as opposed to showing them side by side.
    #[serde(default, deserialize_with = "option_bool_from_int_or_bool")]
    pub carousel: Option<bool>,
    /// Animation speed from 1 to 10, and 0 without an animation.
    pub speed: Option<u8>,
}
impl TapoResponseExt for SegmentEffectRuleResult {}

/// The active lighting effect, with the field names that the device uses.
/// An empty `id` marks a placeholder: no effect has been applied.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(missing_docs)]
pub struct LightingEffectResult {
    pub id: String,
    pub name: String,
    #[serde(deserialize_with = "bool_from_int_or_bool")]
    pub enable: bool,
    #[serde(default, deserialize_with = "option_bool_from_int_or_bool")]
    pub custom: Option<bool>,
    pub brightness: Option<u8>,
    #[serde(default)]
    pub display_colors: Vec<[u16; 3]>,
    pub r#type: Option<String>,
    pub segments: Option<Vec<u16>>,
    /// Hue, saturation and brightness for each color.
    pub sequence: Option<Vec<[u16; 3]>>,
}
impl TapoResponseExt for LightingEffectResult {}

/// Whether a reported lighting effect is unused, so that its other fields mean nothing: it is
/// switched off, or its `id` is empty or contains control characters.
///
/// On an L930 with firmware 1.4.3, after a segment effect rule with many bands, the unused
/// lighting effect holds bytes of that rule: a `brightness` such as 1683521568, a `name` taken
/// from the rule, and sometimes an `id` such as "\u0004\b2".
pub(crate) fn is_unused_lighting_effect(reply: &serde_json::Value) -> bool {
    let is_switched_off = match reply.get("enable") {
        Some(serde_json::Value::Bool(enable)) => !enable,
        Some(serde_json::Value::Number(enable)) => enable.as_i64() == Some(0),
        _ => false,
    };
    let has_real_id = reply
        .get("id")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|id| !id.is_empty() && !id.chars().any(char::is_control));
    is_switched_off || !has_real_id
}

/// Reads the reply of `get_lighting_effect`. An unused effect is `None` and is not parsed further.
pub(crate) fn lighting_effect_from_reply(
    reply: serde_json::Value,
) -> Result<Option<LightingEffectResult>, serde_json::Error> {
    if is_unused_lighting_effect(&reply) {
        return Ok(None);
    }
    serde_json::from_value(reply).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Recorded from an L930 on firmware 1.4.3 while a still gradient of 41 bands ran,
    /// shortened to its first three display colors.
    const PLACEHOLDER_WITH_LEFTOVER_BYTES: &str = r#"{"custom":40,"id":"","brightness":1683521568,"name":"Golden Hour","enable":0,"segment_length":43,"expansion_strategy":42,"display_colors":[[25689,29,128],[25689,29,128],[25690,28,128]]}"#;

    #[test]
    fn test_lighting_effect_placeholder_with_leftover_bytes_is_none() {
        let reply = serde_json::from_str(PLACEHOLDER_WITH_LEFTOVER_BYTES).unwrap();
        assert!(lighting_effect_from_reply(reply).unwrap().is_none());
    }

    /// Recorded in the same way while a surprise with a chasing motion ran, again shortened.
    const PLACEHOLDER_WITH_LEFTOVER_ID: &str = r#"{"enable":0,"id":"\u0004\b2","name":"Surprise","custom":31,"brightness":1431273696,"display_colors":[[42405,165,165],[42405,165,165]]}"#;

    #[test]
    fn test_lighting_effect_placeholder_with_leftover_id_is_none() {
        let reply = serde_json::from_str(PLACEHOLDER_WITH_LEFTOVER_ID).unwrap();
        assert!(lighting_effect_from_reply(reply).unwrap().is_none());
        // Also when it claims to be switched on
        let mut switched_on: serde_json::Value = serde_json::from_str(PLACEHOLDER_WITH_LEFTOVER_ID).unwrap();
        switched_on["enable"] = serde_json::json!(1);
        assert!(lighting_effect_from_reply(switched_on).unwrap().is_none());
    }

    #[test]
    fn test_switched_off_lighting_effect_is_none() {
        for enable in [serde_json::json!(0), serde_json::json!(false)] {
            let reply = serde_json::json!({"id": "TapoStrip_1MClvV18i15Jq3bvJVf0eP", "name": "Aurora", "enable": enable, "brightness": 35});
            assert!(lighting_effect_from_reply(reply).unwrap().is_none());
        }
    }

    #[test]
    fn test_lighting_effect_placeholder_without_id_is_none() {
        let reply = serde_json::json!({"enable": 0, "name": "Painted segments", "display_colors": []});
        assert!(lighting_effect_from_reply(reply).unwrap().is_none());
    }

    #[test]
    fn test_lighting_effect_is_parsed() {
        let reply = serde_json::json!({
            "id": "TapoStrip_1MClvV18i15Jq3bvJVf0eP", "name": "Aurora", "enable": 1, "custom": 0,
            "brightness": 35, "display_colors": [[120, 100, 100]], "type": "sequence", "segments": [0],
            "sequence": [[120, 100, 100], [240, 100, 100]]
        });
        let effect = lighting_effect_from_reply(reply).unwrap().unwrap();
        assert_eq!((effect.name.as_str(), effect.enable, effect.brightness), ("Aurora", true, Some(35)));
    }

    #[test]
    fn test_lighting_effect_that_cannot_be_read_is_an_error() {
        let reply = serde_json::json!({"id": "TapoStrip_custom", "name": "Mine", "enable": 1, "brightness": 1683521568});
        assert!(lighting_effect_from_reply(reply).is_err());
    }
}
