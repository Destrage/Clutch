//! `.clutchsound` files: a soundboard's pages and pads with their media, to share a board.
//!
//! A zip archive with `board.json` (the pages, file paths pointing into the archive) and the
//! media under `media/`. Written uncompressed (sounds and videos are compressed already); read
//! uncompressed or deflated, so a board repacked by another zip tool still opens.

use super::PadPage;
use estream_core::PadId;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const EXTENSION: &str = "clutchsound";

/// One media file may be at most this big.
const MAX_FILE: u64 = 200 * 1024 * 1024;
/// All of a board's files together.
const MAX_TOTAL: u64 = 1024 * 1024 * 1024;
const MAX_ENTRIES: usize = 2000;

#[derive(Debug, thiserror::Error)]
pub enum ArchiveError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("not a Clutch soundboard file: {0}")]
    NotABoard(String),
    #[error("{0} is too big to share (200 MB at most per file)")]
    TooBig(String),
}

#[derive(Serialize, Deserialize)]
struct BoardFile {
    version: u32,
    pages: Vec<PadPage>,
}

/// Writes `pages` and their media to `out`. Returns the media files that couldn't be read
/// (their pads are shared without them).
pub fn write(pages: &[PadPage], out: &Path) -> Result<Vec<String>, ArchiveError> {
    let mut pages = pages.to_vec();
    let mut names: HashMap<String, String> = HashMap::new();
    let mut media: Vec<(String, Vec<u8>)> = Vec::new();
    let mut missing = Vec::new();
    let mut total = 0u64;
    let mut take = |file: &mut String, missing: &mut Vec<String>| -> Result<bool, ArchiveError> {
        if let Some(name) = names.get(file.as_str()) {
            *file = name.clone();
            return Ok(true);
        }
        let path = Path::new(file.as_str());
        match std::fs::metadata(path) {
            Ok(m) if m.len() > MAX_FILE => return Err(ArchiveError::TooBig(file.clone())),
            Ok(m) => total += m.len(),
            Err(_) => {
                missing.push(file.clone());
                return Ok(false);
            }
        }
        if total > MAX_TOTAL {
            return Err(ArchiveError::TooBig("the board".into()));
        }
        let Ok(bytes) = std::fs::read(path) else {
            missing.push(file.clone());
            return Ok(false);
        };
        let base = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(safe_name)
            .unwrap_or_else(|| "file".into());
        let name = format!("media/{:03}-{base}", media.len() + 1);
        names.insert(file.clone(), name.clone());
        media.push((name.clone(), bytes));
        *file = name;
        Ok(true)
    };
    for pad in pages.iter_mut().flat_map(|p| &mut p.pads) {
        // Hotkeys and canvases belong to the sharer's setup.
        pad.hotkey = Default::default();
        if let Some(sound) = &mut pad.sound
            && !take(&mut sound.file, &mut missing)?
        {
            pad.sound = None;
        }
        if let Some(visual) = &mut pad.visual {
            visual.canvases.clear();
            if !take(&mut visual.file, &mut missing)? {
                pad.visual = None;
            }
        }
    }
    let board = serde_json::to_vec_pretty(&BoardFile { version: 1, pages })
        .map_err(|e| ArchiveError::NotABoard(e.to_string()))?;
    let mut zip = ZipWriter::default();
    zip.add("board.json", &board);
    for (name, bytes) in &media {
        zip.add(name, bytes);
    }
    let tmp = out.with_extension("clutchsound.part");
    std::fs::write(&tmp, zip.finish())?;
    std::fs::rename(&tmp, out)?;
    Ok(missing)
}

/// Reads a board from `archive`, unpacking its media into `media_dir`. The pads get new ids
/// and the files' new paths.
pub fn read(archive: &Path, media_dir: &Path) -> Result<Vec<PadPage>, ArchiveError> {
    let what = archive.display().to_string();
    let bytes = std::fs::read(archive)?;
    let entries = read_zip(&bytes).ok_or_else(|| ArchiveError::NotABoard(what.clone()))?;
    let board = entries
        .iter()
        .find(|(n, _)| n == "board.json")
        .ok_or_else(|| ArchiveError::NotABoard(what.clone()))?;
    let board: BoardFile =
        serde_json::from_slice(&board.1).map_err(|e| ArchiveError::NotABoard(e.to_string()))?;
    std::fs::create_dir_all(media_dir)?;
    let mut paths: HashMap<&str, PathBuf> = HashMap::new();
    for (name, data) in &entries {
        let Some(file) = name.strip_prefix("media/") else {
            continue;
        };
        // Only plain names: nothing can be written outside `media_dir`.
        let file = safe_name(file);
        if file.is_empty() {
            continue;
        }
        let path = media_dir.join(&file);
        std::fs::write(&path, data)?;
        paths.insert(name.as_str(), path);
    }
    let mut pages = board.pages;
    for pad in pages.iter_mut().flat_map(|p| &mut p.pads) {
        pad.id = PadId::new();
        let local = |f: &mut String| match paths.get(f.as_str()) {
            Some(p) => {
                *f = p.to_string_lossy().into_owned();
                true
            }
            None => false,
        };
        if let Some(s) = &mut pad.sound
            && !local(&mut s.file)
        {
            pad.sound = None;
        }
        if let Some(v) = &mut pad.visual
            && !local(&mut v.file)
        {
            pad.visual = None;
        }
    }
    Ok(pages)
}

/// A file name without folders or characters Windows refuses.
fn safe_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = base
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim().trim_matches('.').to_owned();
    if clean.is_empty() {
        String::new()
    } else {
        clean
    }
}

// --- A minimal zip writer and reader -------------------------------------------------------

#[derive(Default)]
struct ZipWriter {
    out: Vec<u8>,
    central: Vec<u8>,
    count: u16,
}

impl ZipWriter {
    /// A stored (uncompressed) entry.
    fn add(&mut self, name: &str, data: &[u8]) {
        self.add_entry(name, 0, data, data.len() as u32, crc32fast::hash(data));
    }

    /// An entry with `method` (0 stored, 8 deflated); `packed` is the data as stored.
    fn add_entry(&mut self, name: &str, method: u16, packed: &[u8], size: u32, crc: u32) {
        let offset = self.out.len() as u32;
        let packed_size = packed.len() as u32;
        let name_bytes = name.as_bytes();
        // Local header: UTF-8 name (flag bit 11), no timestamps.
        let mut h = Vec::with_capacity(30 + name_bytes.len());
        h.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        h.extend_from_slice(&20u16.to_le_bytes());
        h.extend_from_slice(&(1u16 << 11).to_le_bytes());
        h.extend_from_slice(&method.to_le_bytes());
        h.extend_from_slice(&0u16.to_le_bytes()); // time
        h.extend_from_slice(&0x21u16.to_le_bytes()); // date: 1980-01-01
        h.extend_from_slice(&crc.to_le_bytes());
        h.extend_from_slice(&packed_size.to_le_bytes());
        h.extend_from_slice(&size.to_le_bytes());
        h.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        h.extend_from_slice(&0u16.to_le_bytes());
        h.extend_from_slice(name_bytes);
        self.out.extend_from_slice(&h);
        self.out.extend_from_slice(packed);

        let c = &mut self.central;
        c.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        c.extend_from_slice(&20u16.to_le_bytes());
        c.extend_from_slice(&20u16.to_le_bytes());
        c.extend_from_slice(&(1u16 << 11).to_le_bytes());
        c.extend_from_slice(&method.to_le_bytes());
        c.extend_from_slice(&0u16.to_le_bytes());
        c.extend_from_slice(&0x21u16.to_le_bytes());
        c.extend_from_slice(&crc.to_le_bytes());
        c.extend_from_slice(&packed_size.to_le_bytes());
        c.extend_from_slice(&size.to_le_bytes());
        c.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        c.extend_from_slice(&[0; 8]); // extra, comment, disk, internal attributes
        c.extend_from_slice(&0u32.to_le_bytes()); // external attributes
        c.extend_from_slice(&offset.to_le_bytes());
        c.extend_from_slice(name_bytes);
        self.count += 1;
    }

    fn finish(mut self) -> Vec<u8> {
        let offset = self.out.len() as u32;
        let size = self.central.len() as u32;
        self.out.append(&mut self.central);
        self.out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        self.out.extend_from_slice(&[0; 4]);
        self.out.extend_from_slice(&self.count.to_le_bytes());
        self.out.extend_from_slice(&self.count.to_le_bytes());
        self.out.extend_from_slice(&size.to_le_bytes());
        self.out.extend_from_slice(&offset.to_le_bytes());
        self.out.extend_from_slice(&0u16.to_le_bytes());
        self.out
    }
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The entries of a zip archive (stored or deflated), or `None` when it isn't one or breaks
/// the size limits.
fn read_zip(b: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    // The end record is in the last 64 KiB + 22 bytes (after an optional comment).
    let lowest = b.len().saturating_sub(22 + 65_535);
    let end = (lowest..=b.len().checked_sub(22)?)
        .rev()
        .find(|&i| u32_at(b, i) == Some(0x0605_4b50))?;
    let count = u16_at(b, end + 10)? as usize;
    let mut at = u32_at(b, end + 16)? as usize;
    if count > MAX_ENTRIES {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    let mut total = 0u64;
    for _ in 0..count {
        if u32_at(b, at)? != 0x0201_4b50 {
            return None;
        }
        let method = u16_at(b, at + 10)?;
        let packed = u32_at(b, at + 20)? as usize;
        let size = u32_at(b, at + 24)? as u64;
        let name_len = u16_at(b, at + 28)? as usize;
        let extra_len = u16_at(b, at + 30)? as usize;
        let comment_len = u16_at(b, at + 32)? as usize;
        let local = u32_at(b, at + 42)? as usize;
        let name = String::from_utf8_lossy(b.get(at + 46..at + 46 + name_len)?).into_owned();
        at += 46 + name_len + extra_len + comment_len;
        total += size;
        if size > MAX_FILE || total > MAX_TOTAL {
            return None;
        }
        if name.ends_with('/') {
            continue;
        }
        if u32_at(b, local)? != 0x0403_4b50 {
            return None;
        }
        let start = local + 30 + u16_at(b, local + 26)? as usize + u16_at(b, local + 28)? as usize;
        let raw = b.get(start..start.checked_add(packed)?)?;
        let data = match method {
            0 => raw.to_vec(),
            8 => {
                let mut data = Vec::with_capacity(size as usize);
                flate2::read::DeflateDecoder::new(raw)
                    .take(size + 1)
                    .read_to_end(&mut data)
                    .ok()?;
                data
            }
            _ => return None,
        };
        if data.len() as u64 != size {
            return None;
        }
        out.push((name, data));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::soundboard::{Pad, PadSound, PadVisual};
    use std::io::Write;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("clutch-board-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_board_survives_sharing() {
        let dir = temp("share");
        let horn = dir.join("horn.ogg");
        std::fs::write(&horn, b"OggS horn").unwrap();
        let gif = dir.join("party.gif");
        std::fs::write(&gif, b"GIF89a").unwrap();
        let mut page = PadPage::new("Hype");
        let mut pad = Pad::new("Air horn");
        pad.sound = Some(PadSound::new(horn.to_string_lossy()));
        pad.visual = Some(PadVisual::new(gif.to_string_lossy()));
        pad.visual.as_mut().unwrap().canvases = vec![estream_core::CanvasId::new()];
        pad.hotkey = crate::Chord::parse("Ctrl+F1").unwrap();
        let old_id = pad.id;
        page.pads.push(pad);
        let mut gone = Pad::new("Gone");
        gone.sound = Some(PadSound::new(dir.join("nope.wav").to_string_lossy()));
        page.pads.push(gone);

        let file = dir.join("board.clutchsound");
        let missing = write(&[page], &file).unwrap();
        assert_eq!(missing.len(), 1);

        let pages = read(&file, &dir.join("unpacked")).unwrap();
        assert_eq!(pages[0].name, "Hype");
        let pad = &pages[0].pads[0];
        assert_ne!(pad.id, old_id, "new ids, so a board can be imported twice");
        assert!(pad.hotkey.is_empty());
        let sound = &pad.sound.as_ref().unwrap().file;
        assert!(sound.contains("unpacked"));
        assert_eq!(std::fs::read(sound).unwrap(), b"OggS horn");
        let visual = pad.visual.as_ref().unwrap();
        assert!(visual.canvases.is_empty());
        assert_eq!(std::fs::read(&visual.file).unwrap(), b"GIF89a");
        assert!(
            pages[0].pads[1].sound.is_none(),
            "the missing file stays out"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deflated_entries_and_unsafe_names() {
        // A zip as another tool would write it: deflated, with a path trying to escape.
        let board = br#"{"version":1,"pages":[{"name":"P","pads":[{"id":"0190e3c4-0000-7000-8000-000000000000","name":"x","sound":{"file":"media/../../evil.wav"}}]}]}"#;
        let mut packed = Vec::new();
        {
            let mut e =
                flate2::write::DeflateEncoder::new(&mut packed, flate2::Compression::default());
            e.write_all(board).unwrap();
            e.finish().unwrap();
        }
        let mut zip = ZipWriter::default();
        zip.add_entry(
            "board.json",
            8,
            &packed,
            board.len() as u32,
            crc32fast::hash(board),
        );
        zip.add("media/../../evil.wav", b"RIFF");
        let mut bytes = zip.finish();
        let entries = read_zip(&bytes).unwrap();
        assert_eq!(entries[0], ("board.json".to_owned(), board.to_vec()));
        assert!(read_zip(b"not a zip at all, sorry").is_none());

        let dir = temp("unsafe");
        let file = dir.join("b.clutchsound");
        std::fs::write(&file, &bytes).unwrap();
        let pages = read(&file, &dir.join("media")).unwrap();
        let path = PathBuf::from(&pages[0].pads[0].sound.as_ref().unwrap().file);
        assert!(path.starts_with(dir.join("media")), "{path:?}");
        assert!(!dir.join("evil.wav").exists());
        bytes.truncate(10);
        std::fs::write(&file, &bytes).unwrap();
        assert!(matches!(
            read(&file, &dir.join("media")),
            Err(ArchiveError::NotABoard(_))
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
