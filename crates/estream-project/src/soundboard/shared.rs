//! Reactions shared by every setup: the pages not kept to one setup, and the Stop all hotkey,
//! saved in one file of their own. A setup file keeps a copy of them (so older versions still
//! open it with its pads), which the shared file replaces when the setup opens.

use super::Soundboard;
use crate::persist::{PersistError, write_atomic};
use std::path::Path;

/// The shared part of `board`: its pages not kept to one setup, and the Stop all hotkey.
pub fn shared_part(board: &Soundboard) -> Soundboard {
    Soundboard {
        pages: board
            .pages
            .iter()
            .filter(|p| !p.setup_only)
            .cloned()
            .collect(),
        stop_hotkey: board.stop_hotkey.clone(),
    }
}

/// The board a setup shows: the shared pages, then the setup's own pages.
pub fn combine(shared: &Soundboard, setup: &Soundboard) -> Soundboard {
    let mut board = shared_part(shared);
    board
        .pages
        .extend(setup.pages.iter().filter(|p| p.setup_only).cloned());
    board
}

/// Adds the shared pages of `other` to `target`: pages with the same name are merged, and pads
/// already in `target` aren't added twice. `target` keeps its Stop all hotkey if it has one.
pub fn merge_into(target: &mut Soundboard, other: &Soundboard) {
    for page in other.pages.iter().filter(|p| !p.setup_only) {
        let mut page = page.clone();
        page.pads.retain(|p| target.find(p.id).is_none());
        match target
            .pages
            .iter()
            .position(|p| !p.setup_only && p.name.trim().eq_ignore_ascii_case(page.name.trim()))
        {
            Some(i) => target.pages[i].pads.extend(page.pads),
            None => target.pages.push(page),
        }
    }
    if target.stop_hotkey.is_empty() {
        target.stop_hotkey = other.stop_hotkey.clone();
    }
}

/// Reads the shared file (`None` when there is none yet).
pub fn read(path: &Path) -> Result<Option<Soundboard>, PersistError> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(PersistError::Io {
                path: path.to_owned(),
                source,
            });
        }
    };
    Ok(Some(serde_json::from_str(&text)?))
}

/// Writes the shared part of `board` to the shared file.
pub fn write(path: &Path, board: &Soundboard) -> Result<(), PersistError> {
    let json = serde_json::to_string_pretty(&shared_part(board))?;
    write_atomic(path, json.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Pad, PadPage};

    fn page(name: &str, pads: &[&Pad], setup_only: bool) -> PadPage {
        let mut p = PadPage::new(name);
        p.pads = pads.iter().map(|p| (*p).clone()).collect();
        p.setup_only = setup_only;
        p
    }

    #[test]
    fn a_setup_shows_the_shared_pages_and_its_own() {
        let (horn, bruh, callout) = (Pad::new("Horn"), Pad::new("Bruh"), Pad::new("Push"));
        let shared = Soundboard {
            pages: vec![page("Sounds", &[&horn, &bruh], false)],
            ..Default::default()
        };
        // The setup file has an old copy of the shared page and a page of its own.
        let setup = Soundboard {
            pages: vec![
                page("Sounds", &[&horn], false),
                page("Apex", &[&callout], true),
            ],
            ..Default::default()
        };
        let board = combine(&shared, &setup);
        assert_eq!(board.pads().count(), 3);
        assert_eq!(board.pages[1].name, "Apex");
        assert_eq!(shared_part(&board), shared);
    }

    #[test]
    fn setups_merge_by_page_without_doubles() {
        let (horn, bruh) = (Pad::new("Horn"), Pad::new("Bruh"));
        let mut target = Soundboard::default();
        let a = Soundboard {
            pages: vec![page("Sounds", &[&horn], false)],
            stop_hotkey: crate::Chord::parse("Ctrl+F12").unwrap(),
        };
        let b = Soundboard {
            pages: vec![
                page("sounds", &[&horn, &bruh], false),
                page("Own", &[&bruh], true),
            ],
            ..Default::default()
        };
        merge_into(&mut target, &a);
        merge_into(&mut target, &b);
        assert_eq!(target.pages.len(), 1);
        assert_eq!(target.pads().count(), 2);
        assert_eq!(target.stop_hotkey, a.stop_hotkey);
    }

    #[test]
    fn the_shared_file_round_trips() {
        let dir = std::env::temp_dir().join(format!("clutch-shared-{}", uuid::Uuid::now_v7()));
        let path = dir.join("reactions.json");
        assert!(read(&path).unwrap().is_none());
        let board = Soundboard {
            pages: vec![
                page("Sounds", &[&Pad::new("Horn")], false),
                page("Own", &[], true),
            ],
            ..Default::default()
        };
        write(&path, &board).unwrap();
        assert_eq!(read(&path).unwrap(), Some(shared_part(&board)));
        let _ = std::fs::remove_dir_all(dir);
    }
}
