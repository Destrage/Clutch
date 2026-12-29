//! Camera formats, shared by the platform camera sources. Subtypes use the same names on
//! every system (`NV12`, `YUY2`, `MJPG`), so a saved format key reads the same everywhere.

/// Whether camera settings show an avatar instead of the plain picture. A choice this version
/// doesn't know (from a newer one) counts as one, so it hides the face.
pub fn has_avatar(settings: &serde_json::Value) -> bool {
    settings
        .get("avatar")
        .is_some_and(|v| v.as_str().is_none_or(is_avatar))
}

pub(crate) fn is_avatar(choice: &str) -> bool {
    !matches!(choice, "" | "off")
}

/// The setting that turns a camera off.
pub const OFF_SETTING: &str = "camera_off";

/// The "Turn camera off" button among a camera's settings.
pub const POWER_BUTTON: &str = "camera_power";

/// Whether camera settings turn the camera off.
pub fn is_off(settings: &serde_json::Value) -> bool {
    settings
        .get(OFF_SETTING)
        .and_then(serde_json::Value::as_bool)
        .unwrap_or_default()
}

#[derive(Clone, Debug, PartialEq)]
pub struct CameraFormat {
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    pub subtype: String,
}

impl CameraFormat {
    /// Reads what [`CameraFormat::key`] wrote.
    pub fn from_key(key: &str) -> Option<Self> {
        let (size, rest) = key.split_once('@')?;
        let (rate, subtype) = rest.split_once(':')?;
        let (width, height) = size.split_once('x')?;
        let (num, den) = rate.split_once('/')?;
        Some(Self {
            width: width.parse().ok()?,
            height: height.parse().ok()?,
            fps_num: num.parse().ok()?,
            fps_den: den.parse().ok()?,
            subtype: subtype.to_owned(),
        })
    }

    pub fn fps(&self) -> f64 {
        self.fps_num as f64 / self.fps_den.max(1) as f64
    }

    pub fn key(&self) -> String {
        format!(
            "{}x{}@{}/{}:{}",
            self.width, self.height, self.fps_num, self.fps_den, self.subtype
        )
    }

    pub fn label(&self) -> String {
        format!(
            "{} × {} · {:.4} fps · {}",
            self.width,
            self.height,
            self.fps(),
            self.subtype
        )
        .replace(".0000 fps", " fps")
    }
}

/// Picks the default format: smooth motion (24 fps or more) when the camera has it, then the
/// highest resolution up to 1080p, then the highest fps up to 60.
pub fn best_format(list: &[CameraFormat]) -> Option<CameraFormat> {
    list.iter()
        .filter(|f| f.height <= 1080 && f.fps() <= 61.0)
        .max_by_key(|f| {
            (
                f.fps() >= 23.9,
                f.width * f.height,
                (f.fps() * 1000.0) as u64,
                // Uncompressed formats cost no decoding.
                match f.subtype.as_str() {
                    "NV12" => 2,
                    "YUY2" => 1,
                    _ => 0,
                },
            )
        })
        .or_else(|| list.first())
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(w: u32, h: u32, fps: u32, sub: &str) -> CameraFormat {
        CameraFormat {
            width: w,
            height: h,
            fps_num: fps,
            fps_den: 1,
            subtype: sub.into(),
        }
    }

    #[test]
    fn best_format_prefers_1080p60() {
        let list = vec![
            f(3840, 2160, 30, "MJPG"),
            f(1920, 1080, 30, "YUY2"),
            f(1920, 1080, 60, "MJPG"),
            f(1280, 720, 60, "NV12"),
        ];
        assert_eq!(best_format(&list).unwrap(), f(1920, 1080, 60, "MJPG"));
        assert_eq!(
            best_format(&[f(3840, 2160, 30, "MJPG")]).unwrap().width,
            3840
        );
        assert_eq!(f(1920, 1080, 60, "MJPG").key(), "1920x1080@60/1:MJPG");
        let odd = f(640, 480, 15, "NV12");
        assert_eq!(CameraFormat::from_key(&odd.key()), Some(odd));
        assert_eq!(CameraFormat::from_key("640x480"), None);
        // A bigger picture at a choppy rate loses to smooth 720p.
        assert_eq!(
            best_format(&[f(1280, 800, 10, "YUY2"), f(1280, 720, 30, "MJPG")]).unwrap(),
            f(1280, 720, 30, "MJPG")
        );
    }
}
