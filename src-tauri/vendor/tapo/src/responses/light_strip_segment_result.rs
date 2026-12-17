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
