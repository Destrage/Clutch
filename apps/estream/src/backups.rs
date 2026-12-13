//! Named backups of Clutch's settings file, in `backups/` in the Clutch data folder. A backup is
//! the settings file as it was: stream keys and sign-ins stay encrypted for this Windows user (or
//! this computer's keyring), as they are in the settings themselves.

use std::path::{Path, PathBuf};

/// One backup: its name, when it was made, and its file.
#[derive(Clone, Debug, PartialEq)]
pub struct Backup {
    pub name: String,
    pub made: chrono::DateTime<chrono::Local>,
    pub path: PathBuf,
}

/// `name` as a file name: letters, digits, spaces, `-` and `_`; anything else becomes `-`.
fn file_name(name: &str) -> Result<String, String> {
    let clean: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let clean = clean.trim().to_owned();
    if clean.is_empty() {
        return Err("Give the backup a name".into());
    }
    if clean.chars().count() > 80 {
        return Err("Give the backup a shorter name (80 characters at most)".into());
    }
    Ok(format!("{clean}.json"))
}

/// The backups in `dir`, newest first.
pub fn list(dir: &Path) -> Vec<Backup> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<Backup> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("json") {
                return None;
            }
            let name = path.file_stem()?.to_string_lossy().into_owned();
            let made = e.metadata().ok()?.modified().ok()?.into();
            Some(Backup { name, made, path })
        })
        .collect();
    out.sort_by_key(|b| std::cmp::Reverse(b.made));
    out
}

/// The backup named `name` in `dir` (letter case ignored).
pub fn find(dir: &Path, name: &str) -> Result<Backup, String> {
    let all = list(dir);
    let wanted = file_name(name)?;
    all.iter()
        .find(|b| {
            b.path
                .file_name()
                .is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(&wanted))
        })
        .cloned()
        .ok_or_else(|| {
            let names: Vec<&str> = all.iter().map(|b| b.name.as_str()).collect();
            if names.is_empty() {
                "There are no settings backups yet".to_owned()
            } else {
                format!(
                    "There's no backup named “{}”. Backups: {}",
                    name.trim(),
                    names.join(", ")
                )
            }
        })
}

/// Copies the settings file `settings` to a backup named `name` in `dir`. A name already taken
/// is refused, so a backup is never replaced by accident.
pub fn save(dir: &Path, settings: &Path, name: &str) -> Result<Backup, String> {
    let path = dir.join(file_name(name)?);
    // Names are found ignoring case, so a name differing only in case is taken too (also on
    // case-sensitive file systems).
    let wanted = path.file_stem().map(|s| s.to_string_lossy().to_lowercase());
    let taken = list(dir)
        .iter()
        .any(|b| Some(b.name.to_lowercase()) == wanted);
    if taken || path.exists() {
        return Err(format!(
            "A backup named “{}” already exists: pick another name",
            name.trim()
        ));
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't make the backups folder ({e})"))?;
    std::fs::copy(settings, &path).map_err(|e| format!("Couldn't save the backup ({e})"))?;
    Ok(Backup {
        name: path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        made: chrono::Local::now(),
        path,
    })
}

/// A name for the automatic backup taken before a restore.
pub fn before_restore_name(restoring: &str) -> String {
    format!(
        "Before restoring {} {}",
        restoring.trim(),
        chrono::Local::now().format("%Y-%m-%d %H%M%S")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("clutch-backups-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn a_backup_is_saved_listed_and_found_by_name() {
        let d = dir("save");
        let settings = d.join("settings.json");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(&settings, br#"{"accent":"x"}"#).unwrap();
        let backups = d.join("backups");
        let b = save(&backups, &settings, "before golive prep").unwrap();
        assert_eq!(b.name, "before golive prep");
        assert_eq!(std::fs::read(&b.path).unwrap(), br#"{"accent":"x"}"#);
        assert!(save(&backups, &settings, "Before Golive Prep").is_err());
        assert_eq!(list(&backups).len(), 1);
        assert_eq!(find(&backups, "BEFORE GOLIVE PREP").unwrap().path, b.path);
        assert!(
            find(&backups, "other")
                .unwrap_err()
                .contains("before golive prep")
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn names_become_safe_file_names() {
        assert_eq!(file_name("a/b:c").unwrap(), "a-b-c.json");
        assert!(file_name("  ").is_err());
        assert!(file_name(&"x".repeat(81)).is_err());
        assert!(before_restore_name("old").starts_with("Before restoring old "));
    }

    #[test]
    fn no_folder_means_no_backups() {
        assert!(list(Path::new("Z:/no/such/clutch/folder")).is_empty());
        assert!(
            find(Path::new("Z:/no/such/clutch/folder"), "x")
                .unwrap_err()
                .contains("no settings backups")
        );
    }
}
