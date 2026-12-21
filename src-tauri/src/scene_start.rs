//! Starts a scene of any kind from its settings: the strip runs a design by itself, the app draws a
//! live scene, and it sends the steps of an evolving scene one after another.
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use crate::device::DeviceManager;
use crate::evolving_scenes::evolving_source::EvolvingSource;
use crate::live_scenes::live_scene_list::LiveScene;
use crate::live_scenes::live_scene_source::LiveSceneSource;
use crate::music::live_output::{OutputKind, OutputLabel, RunningScene};
use crate::music::live_session::start_live_session;
use crate::scene_settings::{SceneOptions, SceneSettings};
use crate::scenes::SceneChoice;

/// A scene to start, with the key that the interface knows it by and the id and name that the
/// strip reports.
pub struct SceneStart {
    pub key: String,
    pub id: String,
    pub name: String,
    pub options: SceneOptions,
    pub settings: SceneSettings,
}

impl SceneStart {
    fn label(&self, turns_off_at_end: bool) -> OutputLabel {
        OutputLabel {
            kind: OutputKind::Scene,
            id: self.id.clone(),
            name: self.name.clone(),
            scene: Some(RunningScene { key: self.key.clone(), options: self.options.clone() }),
            settings: Some(self.settings.clone()),
            turns_off_at_end,
        }
    }
}

/// Replaces whatever runs on the strip.
pub async fn start_scene_settings(app: &AppHandle, ip: &str, start: SceneStart) -> Result<(), String> {
    match &start.settings {
        SceneSettings::Look(_) | SceneSettings::Design(_) => {
            let design = start.settings.strip_design().ok_or("The scene has no design")?;
            let devices = app.state::<DeviceManager>().inner().clone();
            let connected_devices = devices.read().await;
            let device = connected_devices.get(ip).ok_or("Not connected to device")?;
            device.start_scene(&SceneChoice::Design { design, id: start.id, name: start.name }).await
        }
        SceneSettings::Live { scene, .. } => {
            let live_scene = LiveScene::from_key(scene).ok_or_else(|| format!("Unknown ever-changing scene: {scene}"))?;
            let palette = start.settings.main_colors();
            if palette.is_empty() {
                return Err("The scene has no colors".to_string());
            }
            let random_bytes = Uuid::new_v4().into_bytes();
            let seed = u64::from_le_bytes(random_bytes[..8].try_into().expect("A UUID has 16 bytes"));
            let label = start.label(false);
            start_live_session(app, ip, label, move |started| {
                Ok(LiveSceneSource::new(live_scene, palette, seed, started.segment_count))
            }, |_| {}).await
        }
        SceneSettings::Evolving(evolving) => {
            let evolution = evolving.evolution();
            if evolution.steps.is_empty() {
                return Err("The scene has no steps".to_string());
            }
            let label = start.label(evolution.turns_off_at_end);
            start_live_session(app, ip, label, move |started| Ok(EvolvingSource::new(evolution, started.segment_count)), |_| {}).await
        }
    }
}
