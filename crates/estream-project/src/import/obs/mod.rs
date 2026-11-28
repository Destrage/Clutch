//! OBS Studio scene collections (JSON) and profiles (INI), read as data. No OBS code is used.

mod collection;
mod filters;
mod profile;

pub use collection::{Device, Devices, import_collection};
pub use profile::{Codec, ObsEncoder, ObsProfile, ObsStream, read_profile};

use std::path::{Path, PathBuf};

/// The OBS data found on this PC.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObsData {
    /// The OBS config folder (`…/obs-studio`).
    pub root: PathBuf,
    /// Scene collections: name and file.
    pub collections: Vec<(String, PathBuf)>,
    /// Profiles: name and folder.
    pub profiles: Vec<(String, PathBuf)>,
    /// The obs-websocket server: whether it was on, and its port (never the password).
    pub websocket: Option<(bool, u16)>,
}

/// Where OBS keeps its config on this platform, most likely first.
pub fn config_roots() -> Vec<PathBuf> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let mut out = Vec::new();
    if cfg!(windows) {
        out.extend(env("APPDATA").map(|a| a.join("obs-studio")));
    } else if cfg!(target_os = "macos") {
        out.extend(env("HOME").map(|h| h.join("Library/Application Support/obs-studio")));
    } else {
        let config = env("XDG_CONFIG_HOME").or_else(|| env("HOME").map(|h| h.join(".config")));
        out.extend(config.map(|c| c.join("obs-studio")));
        // The Flatpak keeps its own config.
        out.extend(env("HOME").map(|h| h.join(".var/app/com.obsproject.Studio/config/obs-studio")));
    }
    out
}

/// The first OBS config folder that has scene collections or profiles.
pub fn find() -> Option<ObsData> {
    config_roots().into_iter().find_map(|root| {
        let data = read_root(&root);
        (!data.collections.is_empty() || !data.profiles.is_empty()).then_some(data)
    })
}

/// What an OBS config folder holds.
pub fn read_root(root: &Path) -> ObsData {
    let basic = root.join("basic");
    let mut collections: Vec<(String, PathBuf)> = files(&basic.join("scenes"))
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .map(|p| (collection_name(&p), p))
        .collect();
    collections.sort_by_key(|(n, _)| n.to_lowercase());
    let mut profiles: Vec<(String, PathBuf)> = files(&basic.join("profiles"))
        .into_iter()
        .filter(|p| p.join("basic.ini").is_file())
        .map(|p| (profile_name(&p), p))
        .collect();
    profiles.sort_by_key(|(n, _)| n.to_lowercase());
    ObsData {
        root: root.to_path_buf(),
        collections,
        profiles,
        websocket: websocket(root),
    }
}

fn files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default()
}

/// A collection's name as OBS shows it (its `name`, else the file name).
fn collection_name(path: &Path) -> String {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("name").and_then(|n| n.as_str()).map(str::to_owned))
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| stem(path))
}

fn profile_name(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("basic.ini"))
        .ok()
        .and_then(|t| {
            profile::Ini::parse(&t)
                .get("General", "Name")
                .map(str::to_owned)
        })
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| stem(dir))
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// obs-websocket 5 (built into OBS 28+) keeps its settings in a JSON file.
fn websocket(root: &Path) -> Option<(bool, u16)> {
    let text =
        std::fs::read_to_string(root.join("plugin_config/obs-websocket/config.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let enabled = v.get("server_enabled")?.as_bool()?;
    let port = v
        .get("server_port")
        .and_then(|p| p.as_u64())
        .and_then(|p| u16::try_from(p).ok())
        .unwrap_or(4455);
    Some((enabled, port))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_obs_config_folder() {
        let root = std::env::temp_dir().join(format!("clutch-obs-root-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("basic/scenes")).unwrap();
        std::fs::create_dir_all(root.join("basic/profiles/Streaming")).unwrap();
        std::fs::create_dir_all(root.join("plugin_config/obs-websocket")).unwrap();
        std::fs::write(
            root.join("basic/scenes/apex.json"),
            r#"{"name": "Apex", "sources": []}"#,
        )
        .unwrap();
        std::fs::write(root.join("basic/scenes/apex.json.bak"), "{}").unwrap();
        std::fs::write(
            root.join("basic/profiles/Streaming/basic.ini"),
            "\u{feff}[General]\nName=Main stream\n",
        )
        .unwrap();
        std::fs::write(
            root.join("plugin_config/obs-websocket/config.json"),
            r#"{"server_enabled": true, "server_port": 4460, "server_password": "secret"}"#,
        )
        .unwrap();
        let data = read_root(&root);
        assert_eq!(data.collections.len(), 1);
        assert_eq!(data.collections[0].0, "Apex");
        assert_eq!(data.profiles[0].0, "Main stream");
        assert_eq!(data.websocket, Some((true, 4460)));
        let _ = std::fs::remove_dir_all(&root);
    }
}
