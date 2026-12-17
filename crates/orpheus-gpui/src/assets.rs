//! Embedded SVG sprites and agent icons served via GPUI `AssetSource`.

use std::borrow::Cow;

use anyhow::Result;
use gpui::{AssetSource, SharedString};

pub struct Assets;

const FILES: &[(&str, &[u8])] = &[
    ("sprites/logo.svg", include_bytes!("../../../design/sprites/logo.svg")),
    ("sprites/logo-lit.svg", include_bytes!("../../../design/sprites/logo-lit.svg")),
    ("sprites/filo.svg", include_bytes!("../../../design/sprites/filo.svg")),
    ("sprites/filo-sleeping.svg", include_bytes!("../../../design/sprites/filo-sleeping.svg")),
    ("sprites/filo-party.svg", include_bytes!("../../../design/sprites/filo-party.svg")),
    ("sprites/filo-singing.svg", include_bytes!("../../../design/sprites/filo-singing.svg")),
    ("sprites/avatars/agent.svg", include_bytes!("../../../design/sprites/avatars/agent.svg")),
    ("sprites/avatars/aphrodite.svg", include_bytes!("../../../design/sprites/avatars/aphrodite.svg")),
    ("sprites/avatars/apollo.svg", include_bytes!("../../../design/sprites/avatars/apollo.svg")),
    ("sprites/avatars/ares.svg", include_bytes!("../../../design/sprites/avatars/ares.svg")),
    ("sprites/avatars/artemis.svg", include_bytes!("../../../design/sprites/avatars/artemis.svg")),
    ("sprites/avatars/athena.svg", include_bytes!("../../../design/sprites/avatars/athena.svg")),
    ("sprites/avatars/dionysus.svg", include_bytes!("../../../design/sprites/avatars/dionysus.svg")),
    ("sprites/avatars/hades.svg", include_bytes!("../../../design/sprites/avatars/hades.svg")),
    ("sprites/avatars/hephaestus.svg", include_bytes!("../../../design/sprites/avatars/hephaestus.svg")),
    ("sprites/avatars/hera.svg", include_bytes!("../../../design/sprites/avatars/hera.svg")),
    ("sprites/avatars/hermes.svg", include_bytes!("../../../design/sprites/avatars/hermes.svg")),
    ("sprites/avatars/poseidon.svg", include_bytes!("../../../design/sprites/avatars/poseidon.svg")),
    ("sprites/avatars/zeus.svg", include_bytes!("../../../design/sprites/avatars/zeus.svg")),
    ("agents/claude.svg", include_bytes!("../../../app/src/assets/agents/claude.svg")),
    ("agents/codex.svg", include_bytes!("../../../app/src/assets/agents/codex.svg")),
    ("agents/gemini.svg", include_bytes!("../../../app/src/assets/agents/gemini.svg")),
    ("agents/opencode.svg", include_bytes!("../../../app/src/assets/agents/opencode.svg")),
    ("agents/antigravity.svg", include_bytes!("assets/agents/antigravity.svg")),
];

pub const AVATARS: &[&str] = &[
    "aphrodite",
    "apollo",
    "ares",
    "artemis",
    "athena",
    "dionysus",
    "hades",
    "hephaestus",
    "hera",
    "hermes",
    "poseidon",
    "zeus",
];

pub fn avatar_path(avatar: Option<&str>) -> String {
    match avatar {
        Some(name) if AVATARS.contains(&name) => format!("sprites/avatars/{name}.svg"),
        _ => "sprites/avatars/agent.svg".to_string(),
    }
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(FILES
            .iter()
            .find(|(k, _)| *k == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(FILES
            .iter()
            .filter(|(k, _)| k.starts_with(path))
            .map(|(k, _)| SharedString::from(*k))
            .collect())
    }
}
