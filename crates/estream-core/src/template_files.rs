//! Files of the templates Clutch ships, named as `template:neon/live/index.html` in a setup, so
//! setups keep working on other computers and the files update with Clutch. The app sets where
//! they are once at startup; browser pages and media files (stingers) resolve through here.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const TEMPLATE_PREFIX: &str = "template:";

static TEMPLATE_ROOT: OnceLock<PathBuf> = OnceLock::new();

/// Where the shipped templates are on this computer (set once, by the app).
pub fn set_template_root(root: PathBuf) {
    let _ = TEMPLATE_ROOT.set(root);
}

/// The shipped templates folder, once the app has set it.
pub fn template_root() -> Option<&'static Path> {
    TEMPLATE_ROOT.get().map(PathBuf::as_path)
}

/// The file a `file` setting means: a `template:` reference resolved to the shipped templates
/// folder, else the path as written (trimmed).
pub fn resolve(file: &str) -> PathBuf {
    let file = file.trim();
    match (file.strip_prefix(TEMPLATE_PREFIX), TEMPLATE_ROOT.get()) {
        (Some(rest), Some(root)) => root.join(rest.trim_start_matches(['/', '\\'])),
        _ => PathBuf::from(file),
    }
}
