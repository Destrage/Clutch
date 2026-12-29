//! Turning cameras off, and who has one open. Both go by device: sources that show the same camera
//! are off together, and a camera is opened again only once its last reader has closed it.

use crate::camera::{CameraFormat, OFF_SETTING, POWER_BUTTON, is_off};
use estream_engine::{PropKind, Property, SelectOption};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// How many sources keep each camera off.
static OFF: LazyLock<Mutex<HashMap<String, usize>>> = LazyLock::new(Mutex::default);
/// Cameras a reader has open, or is still closing.
static OPEN: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

/// Only held for a lookup or a small change, never while a device is opened or closed.
fn off_cameras() -> MutexGuard<'static, HashMap<String, usize>> {
    OFF.lock().unwrap_or_else(PoisonError::into_inner)
}

fn open_cameras() -> MutexGuard<'static, HashSet<String>> {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Keeps a camera off for as long as it exists, whichever source wants to show it.
pub struct KeepOff(String);

impl KeepOff {
    /// For a source with these settings, if they turn the camera off.
    pub fn wanted(off: bool, device: &str) -> Option<Self> {
        (off && !device.is_empty()).then(|| {
            *off_cameras().entry(device.to_owned()).or_default() += 1;
            Self(device.to_owned())
        })
    }
}

impl Drop for KeepOff {
    fn drop(&mut self) {
        let mut off = off_cameras();
        if let Some(count) = off.get_mut(&self.0) {
            *count -= 1;
            if *count == 0 {
                off.remove(&self.0);
            }
        }
    }
}

pub fn kept_off(device: &str) -> bool {
    off_cameras().contains_key(device)
}

/// How long a reader waits for the one before it. A camera that doesn't answer may never close.
const CLOSING: Duration = Duration::from_secs(5);

/// A reader's hold on a camera, from before it is opened until after it is closed: declare it
/// before the device, so that it is dropped after it.
pub struct OpenCamera {
    device: String,
    /// Whether this one is noted in [`OPEN`] (not after giving up on a reader that never ended).
    noted: bool,
    pub started: bool,
}

impl OpenCamera {
    /// Waits until the reader before has closed `device`. `None` when `stop` is set meanwhile.
    /// Call it on the reader's own thread.
    pub fn wait(device: &str, stop: &AtomicBool) -> Option<Self> {
        Self::wait_for(device, stop, CLOSING)
    }

    fn wait_for(device: &str, stop: &AtomicBool, at_most: Duration) -> Option<Self> {
        let since = Instant::now();
        loop {
            if stop.load(Ordering::Acquire) {
                return None;
            }
            let noted = open_cameras().insert(device.to_owned());
            if noted || since.elapsed() >= at_most {
                return Some(Self {
                    device: device.to_owned(),
                    noted,
                    started: false,
                });
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for OpenCamera {
    fn drop(&mut self) {
        if self.started {
            tracing::info!(device = %self.device, "camera stopped");
        }
        if self.noted {
            open_cameras().remove(&self.device);
        }
    }
}

/// The formats to choose from and the button to turn the camera off or on. `formats` opens the
/// camera, so while it is off only `known` ones and the saved one are listed.
pub fn properties(
    settings: &serde_json::Value,
    device: &str,
    known: impl FnOnce(&str) -> Vec<CameraFormat>,
    formats: impl FnOnce(&str) -> Vec<CameraFormat>,
) -> [Property; 2] {
    let off = is_off(settings) || kept_off(device);
    let list = match device {
        "" => Vec::new(),
        d if off => known(d),
        d => formats(d),
    };
    let mut options = vec![SelectOption::new(
        "",
        "Automatic (best quality up to 1080p60)",
    )];
    options.extend(list.iter().map(|f| SelectOption::new(f.key(), f.label())));
    let saved = settings.get("format").and_then(|f| f.as_str());
    if let Some(saved) = saved.filter(|s| off && !s.is_empty())
        && !list.iter().any(|f| f.key() == saved)
    {
        let label = CameraFormat::from_key(saved).map_or(saved.to_owned(), |f| f.label());
        options.push(SelectOption::new(saved, label));
    }
    let (text, hint) = if off {
        (
            "Turn camera on",
            "The camera is off, so other apps can use it. Its settings are kept.",
        )
    } else {
        (
            "Turn camera off",
            "Lets go of the camera and keeps this source. Hiding a source leaves its camera on.",
        )
    };
    [
        Property::select("format", "Resolution / frame rate", options, ""),
        Property::new(POWER_BUTTON, "", PropKind::Button { text: text.into() }, 0).hint(hint),
    ]
}

/// What a saved or remote change of the off setting is checked against.
pub fn validation() -> Property {
    Property::bool(OFF_SETTING, "Camera off", false)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Arc;

    #[test]
    fn a_camera_stays_off_until_no_source_keeps_it_off() {
        let device = "test:kept";
        assert!(KeepOff::wanted(false, device).is_none());
        assert!(KeepOff::wanted(true, "").is_none(), "no camera chosen");
        let (a, b) = (KeepOff::wanted(true, device), KeepOff::wanted(true, device));
        assert!(kept_off(device) && !kept_off("test:other"));
        drop(a);
        assert!(kept_off(device));
        drop(b);
        assert!(!kept_off(device));
    }

    #[test]
    fn the_next_reader_waits_for_the_last_one_to_close() {
        let device = "test:closing";
        let go = Arc::new(AtomicBool::new(false));
        let first = OpenCamera::wait(device, &go).unwrap();
        let next = {
            let go = go.clone();
            std::thread::spawn(move || {
                let _open = OpenCamera::wait(device, &go).unwrap();
                Instant::now()
            })
        };
        std::thread::sleep(Duration::from_millis(60));
        let closed = Instant::now();
        drop(first);
        assert!(next.join().unwrap() >= closed);
        assert!(!open_cameras().contains(device));
    }

    #[test]
    fn waiting_ends_when_told_to_and_when_a_camera_never_closes() {
        let device = "test:stuck";
        let (go, stop) = (AtomicBool::new(false), AtomicBool::new(true));
        let stuck = OpenCamera::wait(device, &go).unwrap();
        assert!(OpenCamera::wait(device, &stop).is_none());
        let late = OpenCamera::wait_for(device, &go, Duration::from_millis(30)).unwrap();
        drop(late);
        assert!(open_cameras().contains(device), "still the stuck one's");
        drop(stuck);
        assert!(!open_cameras().contains(device));
    }

    #[test]
    fn settings_of_a_camera_that_is_off_never_open_it() {
        let format = |list: &[Property]| match &list[0].kind {
            PropKind::Select { options } => options.iter().map(|o| o.label.clone()).collect(),
            _ => Vec::new(),
        };
        let button = |list: &[Property]| match &list[1].kind {
            PropKind::Button { text } => text.clone(),
            _ => String::new(),
        };
        let never = |_: &str| -> Vec<CameraFormat> { panic!("opened the camera") };
        let saved = json!({ "camera_off": true, "format": "1280x720@30/1:YUY2" });
        let list = properties(&saved, "test:schema", |_| Vec::new(), never);
        assert_eq!(format(&list)[1], "1280 × 720 · 30 fps · YUY2");
        assert_eq!(button(&list), "Turn camera on");

        // Another source keeps the same camera off.
        let _off = KeepOff::wanted(true, "test:schema");
        let list = properties(&json!({}), "test:schema", |_| Vec::new(), never);
        assert_eq!(button(&list), "Turn camera on");
        let list = properties(&json!({}), "test:schema-on", never, |_| Vec::new());
        assert_eq!(button(&list), "Turn camera off");
    }
}
