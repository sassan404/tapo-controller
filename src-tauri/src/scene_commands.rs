//! Starting and saving scenes of every kind.
use std::collections::HashMap;
use std::sync::Mutex;
use serde::Deserialize;
use tauri::State;
use uuid::Uuid;

use crate::commands::SceneLibraryState;
use crate::device::DeviceManager;
use crate::look_history::LookHistory;
use crate::evolving_scenes::evolution::EvolvingSettings;
use crate::evolving_scenes::evolving_scene_list::{EvolvingScene, EVOLVING_SCENE_KEY_PREFIX};
use crate::live_scenes::live_scene_list::{LiveScene, LIVE_SCENE_KEY_PREFIX};
use crate::music::color_sets::color_state;
use crate::saved_scenes::SAVED_SCENE_KEY_PREFIX;
use crate::scene_designs::{SURPRISE_ID, SURPRISE_NAME};
use crate::scene_settings::{SceneOptions, SceneSettings};
use crate::scene_start::{start_scene_settings, SceneStart};
use crate::scenes::{live_scene_colors, saved_scene, Scene, SceneChoice, SURPRISE_KEY};
use crate::segments::{read_look, running_segment_effect_rule};
use crate::segments::SegmentColor;
use crate::scene_descriptions::colors_of;
use crate::surprise_generator::{surprise_colors, surprise_scene_of_kind, SurpriseKind, SurpriseOptions};

/// The last surprise of each strip, by its IP, so that saving keeps how it was made.
#[derive(Default)]
pub struct LastSurprises(Mutex<HashMap<String, SceneSettings>>);

impl LastSurprises {
    pub fn get(&self, ip: &str) -> Option<SceneSettings> {
        self.0.lock().unwrap().get(ip).cloned()
    }
}

#[derive(Deserialize)]
pub struct StartSceneRequest {
    /// The key of a listed or saved scene, or `surprise`.
    key: String,
    /// The colors of a live scene, or the length of Sunrise and Sunset.
    #[serde(default)]
    options: SceneOptions,
    #[serde(default)]
    surprise: SurpriseOptions,
    /// For a surprise, the kind that the Gallery filter asks for.
    #[serde(default)]
    kind: SurpriseKind,
    ip: Option<String>,
}

#[derive(Deserialize)]
pub struct GoBackRequest {
    ip: Option<String>,
}

#[derive(Deserialize)]
pub struct SaveSceneRequest {
    name: String,
    ip: Option<String>,
}

async fn requested_ip(devices: &DeviceManager, ip: Option<String>) -> Result<String, String> {
    match ip {
        Some(ip) => Ok(ip),
        None => devices.read().await.keys().next().cloned().ok_or_else(|| "Not connected to device".to_string()),
    }
}

/// A live scene in the colors of one of its choices, the first one for an unknown choice.
fn live_scene_start(scene: LiveScene, options: &SceneOptions) -> SceneStart {
    let color_keys = scene.color_scene_keys();
    let colors_key = options.colors.as_deref().filter(|colors| color_keys.contains(colors)).unwrap_or(color_keys[0]);
    SceneStart {
        key: scene.key(),
        id: scene.strip_id(),
        name: scene.name().to_string(),
        options: SceneOptions { colors: Some(colors_key.to_string()), ..SceneOptions::default() },
        settings: SceneSettings::Live { scene: scene.key(), colors: live_scene_colors(colors_key).iter().map(color_state).collect() },
    }
}

fn evolving_scene_start(scene: EvolvingScene, options: &SceneOptions) -> SceneStart {
    let settings = scene.settings(options);
    // What was taken from the choices
    let options = match settings {
        EvolvingSettings::Sunrise { minutes } => SceneOptions { minutes: Some(minutes), ..SceneOptions::default() },
        EvolvingSettings::Sunset { minutes, turn_off_at_end } =>
            SceneOptions { minutes: Some(minutes), turn_off_at_end: Some(turn_off_at_end), ..SceneOptions::default() },
        EvolvingSettings::Drift { .. } => SceneOptions::default(),
    };
    SceneStart { key: scene.key(), id: scene.strip_id(), name: scene.name().to_string(), options, settings: SceneSettings::Evolving(settings) }
}

#[tauri::command]
pub async fn start_scene(
    req: StartSceneRequest,
    app: tauri::AppHandle,
    devices: State<'_, DeviceManager>,
    library: State<'_, SceneLibraryState>,
    last_surprises: State<'_, LastSurprises>,
    history: State<'_, LookHistory>,
) -> Result<(), String> {
    let ip = requested_ip(&devices, req.ip).await?;
    let before = crate::look_history::read_look_of(&devices, &ip).await;
    let result = if req.key == SURPRISE_KEY {
        let settings = surprise_scene_of_kind(Uuid::new_v4().as_bytes(), &req.surprise, req.kind);
        last_surprises.0.lock().unwrap().insert(ip.clone(), settings.clone());
        let start = SceneStart {
            key: req.key, id: SURPRISE_ID.to_string(), name: SURPRISE_NAME.to_string(),
            options: SceneOptions::default(), settings,
        };
        start_scene_settings(&app, &ip, start).await
    } else if let Some(id) = req.key.strip_prefix(SAVED_SCENE_KEY_PREFIX) {
        let saved = library.0.load(id)?;
        let start = SceneStart {
            key: req.key.clone(), id: saved.strip_id(), name: saved.name,
            options: SceneOptions::default(), settings: saved.settings,
        };
        start_scene_settings(&app, &ip, start).await
    } else if req.key.starts_with(LIVE_SCENE_KEY_PREFIX) {
        let scene = LiveScene::from_key(&req.key).ok_or_else(|| format!("Unknown scene: {}", req.key))?;
        start_scene_settings(&app, &ip, live_scene_start(scene, &req.options)).await
    } else if req.key.starts_with(EVOLVING_SCENE_KEY_PREFIX) {
        let scene = EvolvingScene::from_key(&req.key).ok_or_else(|| format!("Unknown scene: {}", req.key))?;
        start_scene_settings(&app, &ip, evolving_scene_start(scene, &req.options)).await
    } else {
        let connected_devices = devices.read().await;
        let device = connected_devices.get(&ip).ok_or("Not connected to device")?;
        device.start_scene(&SceneChoice::Listed(req.key)).await
    };
    if result.is_ok() {
        if let Some(look) = before {
            history.remember(&ip, look);
        }
    }
    result
}

/// Brings back the look before the last scene, surprise, music look, show, color or white. Returns
/// what the user should know about it, if anything.
#[tauri::command]
pub async fn go_back(
    req: GoBackRequest,
    devices: State<'_, DeviceManager>,
    history: State<'_, LookHistory>,
) -> Result<Option<String>, String> {
    let ip = requested_ip(&devices, req.ip).await?;
    let connected_devices = devices.read().await;
    let device = connected_devices.get(&ip).ok_or("Not connected to device")?;
    device.go_back(&history, &ip).await
}

/// Invents one color for each segment, which the interface paints like a stroke. Changes nothing itself.
#[tauri::command]
pub fn surprise_design(segment_count: u8, surprise: SurpriseOptions) -> Vec<SegmentColor> {
    colors_of(&surprise_colors(Uuid::new_v4().as_bytes(), &surprise, usize::from(segment_count)))
}

/// Saves the scene of the app that runs, or the surprise that the strip still shows as it was
/// started, or otherwise what the strip shows.
#[tauri::command]
pub async fn save_scene(
    req: SaveSceneRequest,
    devices: State<'_, DeviceManager>,
    library: State<'_, SceneLibraryState>,
    last_surprises: State<'_, LastSurprises>,
) -> Result<Scene, String> {
    let ip = requested_ip(&devices, req.ip).await?;
    let connected_devices = devices.read().await;
    let device = connected_devices.get(&ip).ok_or("Not connected to device")?;
    let settings = if device.live_output.status().running {
        device.live_output.running_settings().ok_or("Stop the music to save this look")?
    } else {
        let raw = device.get_raw_segment_data().await?;
        let shows_surprise = running_segment_effect_rule(&raw).is_some_and(|rule| rule.id == SURPRISE_ID);
        let surprise = last_surprises.get(&ip)
            .filter(|settings| shows_surprise && matches!(settings, SceneSettings::Design(_)));
        match surprise {
            Some(surprise) => surprise,
            None => SceneSettings::Look(read_look(&raw)?),
        }
    };
    Ok(saved_scene(&library.0.save(&req.name, settings)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_live_scene_starts_in_its_chosen_colors_or_its_first_ones() {
        let chosen = live_scene_start(LiveScene::Candle, &SceneOptions { colors: Some("ember".to_string()), ..SceneOptions::default() });
        assert_eq!(chosen.options.colors.as_deref(), Some("ember"));
        let SceneSettings::Live { scene, colors } = &chosen.settings else { panic!() };
        assert_eq!((scene.as_str(), colors.len()), ("live:candle", live_scene_colors("ember").len()));
        assert_eq!(chosen.id, "TapoController_LiveCandle");

        let unknown = live_scene_start(LiveScene::Candle, &SceneOptions { colors: Some("disco".to_string()), ..SceneOptions::default() });
        assert_eq!(unknown.options.colors.as_deref(), Some("fireplace"));
    }

    #[test]
    fn an_evolving_scene_starts_with_the_choices_it_offers() {
        let options = SceneOptions { minutes: Some(30), turn_off_at_end: Some(true), colors: None };
        let sunset = evolving_scene_start(EvolvingScene::Sunset, &options);
        assert_eq!(sunset.settings, SceneSettings::Evolving(EvolvingSettings::Sunset { minutes: 30, turn_off_at_end: true }));
        assert_eq!(sunset.options, options);
        let sunrise = evolving_scene_start(EvolvingScene::Sunrise, &options);
        assert_eq!(sunrise.options, SceneOptions { minutes: Some(30), ..SceneOptions::default() });
        let drift = evolving_scene_start(EvolvingScene::Drift, &options);
        assert_eq!(drift.options, SceneOptions::default());
        assert_eq!(drift.key, "evolving:drift");
    }
}
