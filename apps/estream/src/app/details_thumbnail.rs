//! The YouTube card's thumbnail in the Go live window: choose an image, take one from the
//! canvas the destination streams, or remove it. Clutch keeps its own copy (`crate::thumbnail`).

use super::App;
use crossbeam_channel::Receiver;
use std::path::{Path, PathBuf};

/// A canvas picture being read and saved for section `section`.
pub(super) struct ThumbnailJob {
    section: usize,
    result: Receiver<Result<PathBuf, String>>,
}

impl App {
    /// The thumbnail buttons on a YouTube card: "choose", "canvas" or "remove".
    pub fn details_thumbnail(&mut self, row: i32, what: &str) {
        let Some(i) = self.details.as_ref().and_then(|d| d.section_of_row(row)) else {
            return;
        };
        let dir = self.paths.thumbnails();
        match what {
            "remove" => {
                if let Some(d) = &mut self.details {
                    d.set_thumbnail(i, None);
                }
            }
            "choose" => {
                let Some(file) = crate::file_dialog::new()
                    .set_title("Choose a thumbnail")
                    .add_filter("Pictures", &["jpg", "jpeg", "png", "webp", "bmp", "gif"])
                    .pick_file()
                else {
                    return;
                };
                match crate::thumbnail::store_file(&dir, &file) {
                    Ok(path) => {
                        if let Some(d) = &mut self.details {
                            d.set_thumbnail(i, Some(path));
                        }
                    }
                    Err(e) => self.toast(format!("Thumbnail: {e}"), true),
                }
            }
            "canvas" => match self.start_canvas_thumbnail(i, dir) {
                Ok(job) => self.details_thumbnail_job = Some(job),
                Err(e) => self.toast(format!("Thumbnail: {e}"), true),
            },
            _ => {}
        }
        self.show_details();
    }

    /// Reads the canvas that section `i`'s destination streams and saves it as a thumbnail.
    fn start_canvas_thumbnail(&self, i: usize, dir: PathBuf) -> Result<ThumbnailJob, String> {
        let config = self
            .details
            .as_ref()
            .and_then(|d| d.sections.get(i))
            .map(|s| s.config)
            .ok_or("The destination is gone")?;
        let engine = self.engine.as_ref().ok_or("Clutch has no setup open yet")?;
        let wanted = self
            .settings
            .destinations
            .get(config)
            .and_then(|d| d.stream.canvas);
        let snapshot = engine.snapshot();
        let canvas = Self::resolve_canvas(&snapshot, wanted)
            .and_then(|c| snapshot.canvas(c))
            .ok_or("This setup has no canvas")?;
        let result = self.read_canvas(canvas.id, &canvas.name, move |picture| {
            picture.and_then(|(w, h, rgba)| crate::thumbnail::store_rgba(&dir, w, h, rgba))
        })?;
        Ok(ThumbnailJob { section: i, result })
    }

    /// Puts a finished canvas thumbnail on its card.
    pub(super) fn tick_details_thumbnail(&mut self) {
        let Some(job) = &self.details_thumbnail_job else {
            return;
        };
        let Ok(result) = job.result.try_recv() else {
            return;
        };
        let section = job.section;
        self.details_thumbnail_job = None;
        match result {
            Ok(path) => {
                if let Some(d) = &mut self.details {
                    d.set_thumbnail(section, Some(path));
                }
                self.show_details();
            }
            Err(e) => self.toast(format!("Thumbnail: {e}"), true),
        }
    }
}

/// The picture of a chosen thumbnail for the card, read once per file.
pub(super) fn thumbnail_picture(
    cache: &mut Option<(PathBuf, slint::Image)>,
    path: &Path,
) -> Option<slint::Image> {
    if cache.as_ref().is_none_or(|(p, _)| p != path) {
        *cache = slint::Image::load_from_path(path)
            .ok()
            .map(|picture| (path.to_owned(), picture));
    }
    cache.as_ref().map(|(_, picture)| picture.clone())
}
