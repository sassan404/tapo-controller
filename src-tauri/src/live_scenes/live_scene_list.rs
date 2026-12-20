//! The live scenes: their names, what they do, their color choices and how often they change.

pub const LIVE_SCENE_KEY_PREFIX: &str = "live:";
/// Calm scenes need no more, and it keeps the traffic low.
pub const DEFAULT_FRAMES_PER_SECOND: u32 = 4;
/// The L930 takes about 7 to 8 changes per second.
pub const MOST_FRAMES_PER_SECOND: u32 = 7;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LiveScene {
    Waves,
    Twinkle,
    Candle,
    LavaLamp,
    Aurora,
    Rain,
}

impl LiveScene {
    pub const ALL: [LiveScene; 6] = [
        LiveScene::Waves, LiveScene::Twinkle, LiveScene::Candle, LiveScene::LavaLamp, LiveScene::Aurora, LiveScene::Rain,
    ];

    pub fn name(self) -> &'static str {
        match self {
            LiveScene::Waves => "Waves",
            LiveScene::Twinkle => "Twinkle",
            LiveScene::Candle => "Candle",
            LiveScene::LavaLamp => "Lava Lamp",
            LiveScene::Aurora => "Aurora",
            LiveScene::Rain => "Rain",
        }
    }

    pub fn key(self) -> String {
        format!("{LIVE_SCENE_KEY_PREFIX}{}", self.name().to_lowercase().replace(' ', "_"))
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|scene| scene.key() == key)
    }

    /// The strip reports this id while the scene runs, and after it stops.
    pub fn strip_id(self) -> String {
        format!("TapoController_Live{}", self.name().replace(' ', ""))
    }

    /// One plain sentence.
    pub fn motion(self) -> &'static str {
        match self {
            LiveScene::Waves => "Waves: bands of color travel slowly along the strip",
            LiveScene::Twinkle => "Twinkle: single segments light up and fade out at random on a dim background",
            LiveScene::Candle => "Candle: a warm, gentle and uneven glow",
            LiveScene::LavaLamp => "Lava Lamp: soft blobs drift, merge and split",
            LiveScene::Aurora => "Aurora: slow curtains of color that sway",
            LiveScene::Rain => "Rain: drops fall along the strip and fade",
        }
    }

    /// The keys of the scenes whose colors it can use. The first is the default.
    pub fn color_scene_keys(self) -> &'static [&'static str] {
        match self {
            LiveScene::Waves => &["deep_ocean", "northern_lights", "neon_city", "lava"],
            LiveScene::Twinkle => &["star", "firefly", "confetti", "christmas"],
            LiveScene::Candle => &["fireplace", "ember", "golden_hour"],
            LiveScene::LavaLamp => &["lava", "retro_wave", "cotton_candy", "citrus"],
            LiveScene::Aurora => &["northern_lights", "aurora", "ice_cave"],
            LiveScene::Rain => &["deep_ocean", "ice_cave", "midnight", "raindrop"],
        }
    }

    /// At most `MOST_FRAMES_PER_SECOND`.
    pub fn frames_per_second(self) -> u32 {
        DEFAULT_FRAMES_PER_SECOND.min(MOST_FRAMES_PER_SECOND)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_scenes_with_their_own_keys_and_ids() {
        let keys: Vec<String> = LiveScene::ALL.iter().map(|scene| scene.key()).collect();
        assert_eq!(keys, ["live:waves", "live:twinkle", "live:candle", "live:lava_lamp", "live:aurora", "live:rain"]);
        for scene in LiveScene::ALL {
            assert_eq!(LiveScene::from_key(&scene.key()), Some(scene));
            assert!(scene.strip_id().starts_with("TapoController_Live"));
            assert!(scene.motion().starts_with(&format!("{}: ", scene.name())));
            assert!(scene.color_scene_keys().len() >= 3);
            assert!((1..=MOST_FRAMES_PER_SECOND).contains(&scene.frames_per_second()));
        }
        assert_eq!(LiveScene::from_key("live:unknown"), None);
    }
}
