//! The user's own characters: imported models and ones made from parts, in Clutch's data folder.
//!
//! Each has a small JSON file, `<id>.json`. An imported one also has its model next to it.

use crate::{CharacterData, Details, Placement, Recipe, import};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::SystemTime;

/// Ids start with this, which no built-in character does.
const PREFIX: &str = "my-";
const MAX_NAME: usize = 60;

static FOLDER: OnceLock<PathBuf> = OnceLock::new();
/// Goes up with every change, so cameras notice when their character was edited.
static REVISION: AtomicU64 = AtomicU64::new(1);

/// Changes whenever one of the user's characters does.
pub fn revision() -> u64 {
    REVISION.load(Ordering::Acquire)
}

/// Whether an id is meant for one of the user's characters.
pub fn is_own(id: &str) -> bool {
    id.starts_with(PREFIX)
}

/// The user's characters by name, read again only after a change.
pub fn own_characters() -> Arc<Vec<Own>> {
    static KNOWN: Mutex<Option<(u64, Arc<Vec<Own>>)>> = Mutex::new(None);
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let now = revision();
    if let Some((of, list)) = &*known
        && *of == now
    {
        return list.clone();
    }
    let Some(library) = Library::open() else {
        return Arc::default();
    };
    let list = Arc::new(library.list());
    *known = Some((now, list.clone()));
    list
}

/// Tells where the user's characters are. The app does this once when it starts; without it there
/// are none.
pub fn set_folder(folder: PathBuf) {
    let _ = FOLDER.set(folder);
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Content {
    /// A model in the file next to it.
    Model {
        file: String,
        #[serde(default)]
        turn: f32,
        #[serde(default = "one")]
        size: f32,
        #[serde(default)]
        up: f32,
        #[serde(default)]
        author: String,
        #[serde(default)]
        license: Vec<String>,
    },
    Recipe(Recipe),
}

fn one() -> f32 {
    1.0
}

/// One of the user's characters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Own {
    #[serde(skip)]
    pub id: String,
    pub name: String,
    pub content: Content,
}

/// Ids come from projects, which can come from anyone: only ours may lead to a file.
fn is_safe(id: &str) -> bool {
    let rest = id.strip_prefix(PREFIX).unwrap_or_default();
    (1..=32).contains(&rest.len()) && rest.bytes().all(|b| b.is_ascii_hexdigit())
}

fn tidy(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let name: String = name.trim().chars().take(MAX_NAME).collect();
    if name.is_empty() {
        "My character".into()
    } else {
        name
    }
}

/// The characters in one folder.
#[derive(Clone, Debug)]
pub struct Library {
    folder: PathBuf,
}

impl Library {
    /// The user's, if the app has said where it is.
    pub fn open() -> Option<Self> {
        FOLDER.get().map(Self::at)
    }

    pub fn at(folder: impl AsRef<Path>) -> Self {
        Self {
            folder: folder.as_ref().to_owned(),
        }
    }

    fn json(&self, id: &str) -> PathBuf {
        self.folder.join(format!("{id}.json"))
    }

    pub fn find(&self, id: &str) -> Option<Own> {
        if !is_safe(id) {
            return None;
        }
        let text = std::fs::read(self.json(id)).ok()?;
        let own: Own = serde_json::from_slice(&text).ok()?;
        Some(Own {
            id: id.to_owned(),
            ..own
        })
    }

    /// All of them, by name.
    pub fn list(&self) -> Vec<Own> {
        let files = std::fs::read_dir(&self.folder).into_iter().flatten();
        let mut all: Vec<Own> = files
            .flatten()
            .filter_map(|f| {
                let name = f.file_name();
                self.find(name.to_str()?.strip_suffix(".json")?)
            })
            .collect();
        all.sort_by_key(|o| (o.name.to_lowercase(), o.id.clone()));
        all
    }

    fn new_id(&self) -> String {
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let mut n = now.map_or(1, |d| d.as_micros() as u64);
        loop {
            let id = format!("{PREFIX}{n:x}");
            if !self.json(&id).exists() {
                return id;
            }
            n += 1;
        }
    }

    /// Writes `own` whole or not at all.
    pub fn save(&self, own: &Own) -> io::Result<()> {
        if !is_safe(&own.id) {
            return Err(io::Error::other("not one of your characters"));
        }
        std::fs::create_dir_all(&self.folder)?;
        let own = Own {
            name: tidy(&own.name),
            ..own.clone()
        };
        let new = self.folder.join(format!("{}.new", own.id));
        std::fs::write(&new, serde_json::to_vec_pretty(&own)?)?;
        std::fs::rename(&new, self.json(&own.id))?;
        REVISION.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }

    pub fn add_recipe(&self, name: &str, recipe: &Recipe) -> io::Result<Own> {
        let own = Own {
            id: self.new_id(),
            name: tidy(name),
            content: Content::Recipe(recipe.clone()),
        };
        self.save(&own)?;
        Ok(own)
    }

    /// Keeps a copy of a model that [`import`] could read.
    pub fn add_model(
        &self,
        bytes: &[u8],
        name: &str,
        placement: &Placement,
        details: &Details,
    ) -> io::Result<Own> {
        std::fs::create_dir_all(&self.folder)?;
        let id = self.new_id();
        let file = format!("{id}.model");
        std::fs::write(self.folder.join(&file), bytes)?;
        let own = Own {
            id,
            name: tidy(name),
            content: Content::Model {
                file: file.clone(),
                turn: placement.turn,
                size: placement.size,
                up: placement.up,
                author: details.author.clone(),
                license: details.license.clone(),
            },
        };
        if let Err(e) = self.save(&own) {
            let _ = std::fs::remove_file(self.folder.join(&file));
            return Err(e);
        }
        Ok(own)
    }

    pub fn delete(&self, id: &str) -> io::Result<()> {
        if !is_safe(id) {
            return Err(io::Error::other("not one of your characters"));
        }
        std::fs::remove_file(self.json(id))?;
        REVISION.fetch_add(1, Ordering::AcqRel);
        let model = self.folder.join(format!("{id}.model"));
        if model.exists() {
            std::fs::remove_file(model)?;
        }
        Ok(())
    }

    /// Reads the character. Not for the video or UI thread.
    pub fn load(&self, own: &Own) -> Result<CharacterData, String> {
        match &own.content {
            Content::Recipe(recipe) => recipe.build().map_err(|e| e.to_string()),
            Content::Model { turn, size, up, .. } => {
                // Always the file of this id, whatever the JSON says.
                let path = self.folder.join(format!("{}.model", own.id));
                let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
                let placement = Placement {
                    turn: *turn,
                    size: *size,
                    up: *up,
                };
                let (data, _) = import(&bytes, &placement).map_err(|e| e.to_string())?;
                Ok(data)
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("clutch-lib-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn characters_are_kept_renamed_and_deleted() {
        let at = folder("keep");
        let library = Library::at(&at);
        assert!(library.list().is_empty(), "no folder yet");
        let mut recipe = Recipe::default();
        recipe.head.color = Some([200, 10, 30]);
        let boss = library.add_recipe("  Boss\n ", &recipe).unwrap();
        let other = library.add_recipe("", &Recipe::default()).unwrap();
        assert_ne!(boss.id, other.id);
        assert_eq!(
            (boss.name.as_str(), other.name.as_str()),
            ("Boss", "My character")
        );
        // After a restart.
        let again = Library::at(&at);
        assert_eq!(again.list(), [boss.clone(), other.clone()]);
        assert!(library.load(&boss).is_ok());
        let renamed = Own {
            name: "Zed".into(),
            ..boss.clone()
        };
        again.save(&renamed).unwrap();
        assert_eq!(again.list()[1].name, "Zed");
        assert_eq!(
            again.find(&boss.id).unwrap().content,
            Content::Recipe(recipe)
        );
        again.delete(&boss.id).unwrap();
        assert_eq!(again.list().len(), 1);
        assert!(again.delete(&boss.id).is_err());
        std::fs::remove_dir_all(&at).unwrap();
    }

    #[test]
    fn ids_never_lead_out_of_the_folder() {
        let at = folder("ids");
        std::fs::create_dir_all(at.join("in")).unwrap();
        std::fs::write(at.join("my-1.json"), "{}").unwrap();
        let library = Library::at(at.join("in"));
        for id in [
            "../my-1",
            "my-../my-1",
            "my-",
            "knight",
            "",
            "my-1/../../my-1",
            "my-ü",
        ] {
            assert!(library.find(id).is_none(), "{id}");
            assert!(library.delete(id).is_err(), "{id}");
        }
        assert!(at.join("my-1.json").exists());
        std::fs::remove_dir_all(&at).unwrap();
    }
}
