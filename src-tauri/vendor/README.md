# Vendored crates

## tapo

The published [tapo 0.13.0](https://crates.io/crates/tapo/0.13.0) source (MIT, see
`tapo/LICENSE`), used through `[patch.crates-io]` in `src-tauri/Cargo.toml`.

Crate SHA-256: `3dcd6478b74ba060c7aae7b6637ae62cf18dbcf5f102f3045bdc8a7f1ad3382c`

The published version can write segment effect rules but cannot read them, and it cannot
dim a running effect. The patch adds five methods to `RgbicLightStripHandler`, of which
the first three only read:

| Method | Device call |
|--------|-------------|
| `get_device_segment` | `get_device_segment` |
| `get_segment_effect_rule` | `get_segment_effect_rule` |
| `get_lighting_effect` | `get_lighting_effect` |
| `set_segment_effect_rule_brightness` | `get_segment_effect_rule`, then `apply_segment_effect_rule` |
| `set_lighting_effect_brightness` | `set_lighting_effect` |

It also adds the optional `speed` and `carousel` fields to `SegmentEffect`, as a custom effect
does not move without a speed. They are left out of the request when they are not set.

Changed files, all under `tapo/src`:

- `requests/tapo_request.rs`: five request variants
- `requests/set_device_info/segment_effect.rs`: the two fields and their `with_...` methods
- `api/api_client.rs`: five methods that send them
- `api/rgbic_light_strip_handler.rs`: the public methods
- `responses.rs`, `responses/light_strip_segment_result.rs`: the response types
- `responses/device_info_result/rgbic_light_strip.rs`: drops the placeholder of
  `lighting_effect` before parsing it, as the L930 can report it without a `brightness`
  (firmware 1.4.3), which made every device info request fail

Remove this directory and the `[patch.crates-io]` entry once a published version of
`tapo` can do all of this.
