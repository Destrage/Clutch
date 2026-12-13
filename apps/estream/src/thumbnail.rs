//! YouTube thumbnails: Clutch keeps its own copy of each chosen image (in `thumbnails/` in the
//! Clutch data folder), as a JPEG or PNG under YouTube's 2 MB limit, so moving or deleting the
//! original doesn't lose it.

use std::path::{Path, PathBuf};

/// YouTube's largest thumbnail.
pub const MAX_BYTES: usize = 2 * 1024 * 1024;

/// The long side of a thumbnail Clutch makes (1280×720 for 16:9, 720×1280 for 9:16).
pub const LONG_SIDE: u32 = 1280;

/// The MIME type of a JPEG or PNG image, from its first bytes.
pub fn image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else {
        None
    }
}

/// Keeps a copy of the image file `source` in `dir`: its path.
pub fn store_file(dir: &Path, source: &Path) -> Result<PathBuf, String> {
    let bytes = std::fs::read(source).map_err(|e| format!("Couldn't read the image ({e})"))?;
    store(dir, bytes)
}

/// Keeps `bytes` (any image Clutch can read) in `dir` as YouTube takes it: JPEG and PNG under
/// 2 MB as they are, anything else as a JPEG that fits. Its path.
pub fn store(dir: &Path, bytes: Vec<u8>) -> Result<PathBuf, String> {
    let (bytes, extension) = match image_type(&bytes) {
        Some(kind) if bytes.len() <= MAX_BYTES => {
            (bytes, if kind == "image/png" { "png" } else { "jpg" })
        }
        _ => {
            let picture = image::load_from_memory(&bytes)
                .map_err(|_| "That file isn't a picture Clutch can read".to_string())?;
            (fitting_jpeg(picture)?, "jpg")
        }
    };
    write(dir, &bytes, extension)
}

/// Keeps a canvas picture (`width`×`height` RGBA) in `dir` as a JPEG scaled to [`LONG_SIDE`]:
/// its path.
pub fn store_rgba(dir: &Path, width: u32, height: u32, rgba: Vec<u8>) -> Result<PathBuf, String> {
    let picture = image::RgbaImage::from_raw(width, height, rgba)
        .ok_or("The canvas picture came back the wrong size")?;
    let picture = image::DynamicImage::ImageRgba8(picture);
    write(dir, &fitting_jpeg(picture)?, "jpg")
}

/// `picture` as a JPEG under 2 MB, at most [`LONG_SIDE`] on its long side.
fn fitting_jpeg(picture: image::DynamicImage) -> Result<Vec<u8>, String> {
    let (w, h) = (picture.width(), picture.height());
    let long = w.max(h).max(1);
    let picture = if long > LONG_SIDE {
        let scale = |v: u32| ((u64::from(v) * u64::from(LONG_SIDE)) / u64::from(long)).max(1);
        picture.resize_exact(
            scale(w) as u32,
            scale(h) as u32,
            image::imageops::FilterType::Triangle,
        )
    } else {
        picture
    };
    let rgb = picture.to_rgb8();
    for quality in [90, 80, 65, 50] {
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
            .encode_image(&rgb)
            .map_err(|e| format!("Couldn't make the picture ({e})"))?;
        if out.len() <= MAX_BYTES {
            return Ok(out);
        }
    }
    Err("The picture is too detailed to fit YouTube's 2 MB limit".into())
}

/// Writes `bytes` to `dir`, named by their content (the same picture is kept once).
fn write(dir: &Path, bytes: &[u8], extension: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't save the thumbnail ({e})"))?;
    let path = dir.join(format!("{:016x}.{extension}", fnv1a(bytes)));
    if !path.exists() {
        std::fs::write(&path, bytes).map_err(|e| format!("Couldn't save the thumbnail ({e})"))?;
    }
    Ok(path)
}

/// A stable 64-bit hash (FNV-1a), for file names.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("clutch-thumbs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(w, h, image::Rgba([200, 30, 30, 255]))
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    #[test]
    fn a_small_png_is_kept_as_it_is() {
        let d = dir("png");
        let bytes = png(64, 36);
        let path = store(&d, bytes.clone()).unwrap();
        assert_eq!(path.extension().unwrap(), "png");
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert_eq!(
            store(&d, bytes).unwrap(),
            path,
            "the same picture is kept once"
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn another_format_becomes_a_jpeg() {
        let d = dir("bmp");
        let mut bmp = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(40, 20, image::Rgb([1, 2, 3]))
            .write_to(&mut bmp, image::ImageFormat::Bmp)
            .unwrap();
        let path = store(&d, bmp.into_inner()).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(image_type(&bytes), Some("image/jpeg"));
        assert!(store(&d, b"not a picture".to_vec()).is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_large_image_is_scaled_and_fits_two_megabytes() {
        // Noise compresses badly: a big PNG of it is well over 2 MB.
        let (w, h) = (2400, 1350);
        let mut seed = 1u32;
        let noise = image::RgbImage::from_fn(w, h, |_, _| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            let b = seed.to_le_bytes();
            image::Rgb([b[1], b[2], b[3]])
        });
        let mut out = std::io::Cursor::new(Vec::new());
        noise.write_to(&mut out, image::ImageFormat::Png).unwrap();
        let bytes = out.into_inner();
        assert!(bytes.len() > MAX_BYTES);
        let d = dir("big");
        let path = store(&d, bytes).unwrap();
        let kept = std::fs::read(&path).unwrap();
        assert!(kept.len() <= MAX_BYTES, "{}", kept.len());
        let picture = image::load_from_memory(&kept).unwrap();
        assert_eq!((picture.width(), picture.height()), (1280, 720));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_vertical_canvas_makes_a_720_by_1280_thumbnail() {
        let d = dir("canvas");
        let rgba = vec![90u8; 1080 * 1920 * 4];
        let path = store_rgba(&d, 1080, 1920, rgba).unwrap();
        let picture = image::open(&path).unwrap();
        assert_eq!((picture.width(), picture.height()), (720, 1280));
        let _ = std::fs::remove_dir_all(d);
    }
}
