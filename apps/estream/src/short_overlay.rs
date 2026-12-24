//! Overlays of shorts (the `add-short-overlays` change): the shipped overlay pages, the values
//! of their inputs, and drawing them for the montage renderer at the time each frame needs.

use estream_capture::media::page_clock::{ClockError, ClockedPage};
use estream_capture::media::page_fields::{self, Manifest};
use estream_montage::{LayerPicture, LayerSource, Overlay};
use estream_project::Variable;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The shipped overlays: folder under `templates/shorts/` and name, in the order offered.
pub const SHIPPED: [(&str, &str); 4] = [
    ("logo", "Corner logo"),
    ("reveal", "Logo reveal"),
    ("bar", "Name bar"),
    ("frame", "Frame"),
];

/// The first picture includes starting the browser and loading the page.
const FIRST: Duration = Duration::from_secs(20);
const NEXT: Duration = Duration::from_secs(5);
/// A preview waits for typing to pause this long before it loads the page again.
const SETTLE: Duration = Duration::from_millis(250);

/// The page setting of shipped overlay `i`.
pub fn shipped_page(i: usize) -> Option<String> {
    let (id, _) = SHIPPED.get(i)?;
    Some(format!("template:shorts/{id}/index.html"))
}

/// Which shipped overlay `page` is.
pub fn shipped_index(page: &str) -> Option<usize> {
    (0..SHIPPED.len()).find(|i| shipped_page(*i).as_deref() == Some(page))
}

/// What to call the overlay `page`: the shipped name, else its file and folder.
pub fn name_of(page: &str) -> String {
    if let Some(i) = shipped_index(page) {
        return SHIPPED[i].1.into();
    }
    let path = Path::new(page);
    let part = |p: Option<&std::ffi::OsStr>| p.map(|p| p.to_string_lossy().into_owned());
    match (
        part(path.parent().and_then(Path::file_name)),
        part(path.file_name()),
    ) {
        (Some(folder), Some(file)) => format!("{folder}/{file}"),
        (None, Some(file)) => file,
        _ => page.to_owned(),
    }
}

/// The inputs `page` lists in its `clutch.json`: none without one, or why it can't be read.
pub fn manifest(page: &str) -> Result<Arc<Manifest>, String> {
    page_fields::load(&page_fields::resolve(page)).unwrap_or_else(|| Ok(Arc::default()))
}

/// The values a newly chosen page starts with: those `before` already had for the same
/// inputs, else the setup's variables the inputs suggest. Unset ones follow the page.
pub fn starting_values(
    manifest: &Manifest,
    before: Option<&Overlay>,
    vars: &[Variable],
) -> Map<String, Value> {
    let mut out = Map::new();
    for f in &manifest.fields {
        let kept = before.and_then(|o| o.values.get(&f.key()).cloned());
        let value = kept.or_else(|| {
            f.suggested()
                .and_then(|name| estream_project::variables::named(vars, name))
                .map(|v| v.value.for_setting(&v.name, Some(&f.property().default)))
                .filter(|v| v.as_str() != Some(""))
        });
        if let Some(v) = value {
            out.insert(f.key(), v);
        }
    }
    out
}

/// `overlay` as a short keeps it: every input with a value of its own, its text passed
/// through `fill`, so later changes to the page's defaults or the variables don't reach it.
pub fn filled(overlay: &Overlay, fill: &dyn Fn(&str) -> String) -> Overlay {
    let mut out = overlay.clone();
    let Ok(manifest) = manifest(&overlay.page) else {
        return out;
    };
    for f in &manifest.fields {
        let value = overlay
            .values
            .get(&f.key())
            .cloned()
            .unwrap_or_else(|| f.property().default);
        let text = matches!(f.kind.as_str(), "text" | "multiline" | "list");
        let value = match value {
            Value::String(s) if text => Value::String(fill(&s)),
            v => v,
        };
        out.values.insert(f.key(), value);
    }
    out
}

/// Copies the folder of `page` into a new folder under `into` and returns the copied page.
/// Styles and scripts shared by shipped pages keep coming from Clutch.
pub fn customize(page: &str, into: &Path) -> std::io::Result<PathBuf> {
    fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            let target = to.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                copy(&entry.path(), &target)?;
            } else {
                std::fs::copy(entry.path(), target)?;
            }
        }
        Ok(())
    }
    let file = page_fields::resolve(page);
    let (Some(folder), Some(name)) = (file.parent(), file.file_name()) else {
        return Err(std::io::ErrorKind::NotFound.into());
    };
    let base = match shipped_index(page) {
        Some(i) => SHIPPED[i].1.to_owned(),
        None => folder
            .file_name()
            .map_or("Overlay".into(), |n| n.to_string_lossy().into_owned()),
    };
    let mut target = into.join(&base);
    let mut n = 2;
    while target.exists() {
        target = into.join(format!("{base} {n}"));
        n += 1;
    }
    copy(folder, &target)?;
    Ok(target.join(name))
}

/// What a page was opened with.
#[derive(Clone, PartialEq)]
struct What {
    page: String,
    values: Map<String, Value>,
    size: (u32, u32),
}

struct Open {
    what: What,
    page: ClockedPage,
    /// Keeps the page served while it's open.
    _served: crate::overlay::Clocked,
    answered: bool,
}

impl Open {
    fn new(what: What) -> Result<Self, String> {
        let file = page_fields::resolve(&what.page);
        if !file.is_file() {
            return Err(format!(
                "The overlay page {} is missing",
                name_of(&what.page)
            ));
        }
        let manifest = manifest(&what.page)
            .map_err(|e| format!("The overlay's clutch.json can't be read: {e}"))?;
        let (width, height) = what.size;
        let served = crate::overlay::serve_clocked(&file, width, height, |asset| {
            manifest.values(&Value::Object(what.values.clone()), &[], asset)
        })
        .ok_or("The overlay can't be shown: Clutch's page server isn't running")?;
        let page = ClockedPage::new(&served.id, &served.url, width, height);
        Ok(Self {
            what,
            page,
            _served: served,
            answered: false,
        })
    }
}

/// Draws a montage's overlay page.
#[derive(Default)]
pub struct PageLayer {
    open: Option<Open>,
    /// What the preview will open once it stops changing.
    next: Option<(What, Instant)>,
}

impl PageLayer {
    pub fn boxed() -> Option<Box<dyn LayerSource>> {
        Some(Box::<Self>::default())
    }

    /// Opens the page for `what` unless it's open; false while a preview holds off.
    fn ready(&mut self, what: What, exact: bool) -> Result<bool, String> {
        if self.open.as_ref().is_some_and(|o| o.what == what) {
            self.next = None;
            return Ok(true);
        }
        if !exact && self.open.as_ref().is_some_and(|o| o.what.size == what.size) {
            match &self.next {
                Some((next, since)) if *next == what => {
                    if since.elapsed() < SETTLE {
                        return Ok(false);
                    }
                }
                _ => {
                    self.next = Some((what, Instant::now()));
                    return Ok(false);
                }
            }
        }
        self.next = None;
        self.open = None;
        self.open = Some(Open::new(what)?);
        Ok(true)
    }
}

fn plain(e: ClockError) -> String {
    match e {
        ClockError::Page(e) => format!("The overlay page can't be shown: {e}"),
        ClockError::Timeout => "The overlay page didn't answer in time".into(),
    }
}

impl LayerSource for PageLayer {
    fn picture(
        &mut self,
        overlay: &Overlay,
        size: (u32, u32),
        seconds: f64,
        exact: bool,
    ) -> Result<Option<LayerPicture<'_>>, String> {
        let settled = self.ready(
            What {
                page: overlay.page.clone(),
                values: overlay.values.clone(),
                size,
            },
            exact,
        )?;
        let Some(open) = &mut self.open else {
            return Ok(None);
        };
        let timeout = if open.answered { NEXT } else { FIRST };
        let (rgba, changed, current) = if exact {
            let (rgba, changed) = open.page.frame_at(seconds, timeout).map_err(plain)?;
            (rgba, changed, true)
        } else {
            match open.page.newest(seconds, timeout).map_err(plain)? {
                Some(n) => (n.rgba, n.new, n.current),
                None => return Ok(None),
            }
        };
        open.answered = true;
        Ok(Some(LayerPicture {
            width: size.0,
            height: size.1,
            rgba,
            changed,
            current: current && settled,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use estream_project::VarValue;

    fn read(id: &str) -> Manifest {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("templates/shorts")
            .join(id);
        assert!(path.join("index.html").is_file(), "{id} has a page");
        let text = std::fs::read_to_string(path.join("clutch.json")).unwrap();
        Manifest::parse(&text).unwrap()
    }

    #[test]
    fn shipped_overlays_have_a_logo_and_the_animation_choices() {
        for (i, (id, name)) in SHIPPED.iter().enumerate() {
            let m = read(id);
            assert_eq!(m.name, *name);
            let field = |id: &str| m.fields.iter().find(|f| f.id == id).unwrap();
            assert_eq!(field("logo").suggested(), Some("logo"));
            let choices: Vec<_> = field("animation")
                .options
                .iter()
                .filter_map(|o| o["label"].as_str())
                .collect();
            assert_eq!(choices, ["None", "At the start", "Repeat"]);
            let page = shipped_page(i).unwrap();
            assert_eq!(shipped_index(&page), Some(i));
            assert_eq!(name_of(&page), *name);
        }
        assert_eq!(name_of("C:/pages/mine/index.html"), "mine/index.html");
    }

    #[test]
    fn values_start_from_variables_then_follow_the_user() {
        let m = read("bar");
        let vars = [
            Variable::new("channel", VarValue::Text("Destrosphere".into())),
            Variable::new("logo", VarValue::Text(String::new())),
        ];
        let first = starting_values(&m, None, &vars);
        assert_eq!(first["field_channel"], "Destrosphere");
        assert!(!first.contains_key("field_logo"), "an empty variable");
        // Another overlay keeps what was set, also what the user emptied.
        let mut before = Overlay {
            values: first,
            ..Overlay::default()
        };
        before.values.insert("field_channel".into(), "Mine".into());
        let then = starting_values(&read("frame"), Some(&before), &vars);
        assert_eq!(then["field_channel"], "Mine");
        before.values.insert("field_channel".into(), "".into());
        let then = starting_values(&read("frame"), Some(&before), &vars);
        assert_eq!(then["field_channel"], "");
        // An input the last overlay didn't have starts from its variable.
        before.values.remove("field_channel");
        let then = starting_values(&m, Some(&before), &vars);
        assert_eq!(then["field_channel"], "Destrosphere");
    }

    /// Every overlay in every shape, through the real page server, browser helper and
    /// renderer. The preview must end up with the picture the export gets. Set `CLUTCH_SHOTS`
    /// to a folder to look at the pictures.
    #[test]
    #[ignore = "run alone; needs clutch-browser next to the test, and LOCALAPPDATA set to a scratch folder while Clutch runs"]
    fn overlays_draw_the_same_in_preview_and_export() {
        use estream_gpu::{GpuContext, GpuOptions};
        use estream_montage::model::{Format, Montage, Segment, Shape};
        use estream_montage::render::Renderer;

        let dir = std::env::temp_dir().join(format!("clutch-overlays-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        page_fields::set_template_root(Path::new(env!("CARGO_MANIFEST_DIR")).join("templates"));
        let _server = crate::overlay::OverlayServer::start(0, "tok").unwrap();
        let logo = dir.join("logo.svg");
        std::fs::write(
            &logo,
            "<svg xmlns='http://www.w3.org/2000/svg' width='400' height='400'>\
             <circle cx='200' cy='200' r='190' fill='#ff3fa4'/>\
             <path d='M120 90 L320 200 L120 310 Z' fill='white'/></svg>",
        )
        .unwrap();
        // Ten seconds of a flat 16:9 picture.
        let clip = dir.join("clip.y4m");
        let mut y4m = b"YUV4MPEG2 W320 H180 F10:1 Ip A1:1 C420jpeg\n".to_vec();
        for _ in 0..100 {
            y4m.extend(b"FRAME\n");
            y4m.extend(std::iter::repeat_n(90, 320 * 180));
            y4m.extend(std::iter::repeat_n(150, 160 * 90));
            y4m.extend(std::iter::repeat_n(110, 160 * 90));
        }
        std::fs::write(&clip, y4m).unwrap();

        let gpu = GpuContext::new_headless(&GpuOptions::default()).unwrap();
        let shots = std::env::var_os("CLUTCH_SHOTS").map(PathBuf::from);
        for shape in [Shape::Vertical, Shape::Square, Shape::Horizontal] {
            let format = Format::of_shape(shape, 720, 60);
            for (i, (id, _)) in SHIPPED.iter().enumerate() {
                let mut m = Montage::new("t", format);
                m.segments.push(Segment::new(1, &clip, 0.0, 10.0));
                let mut overlay = Overlay {
                    page: shipped_page(i).unwrap(),
                    ..Overlay::default()
                };
                let logo = logo.to_string_lossy().into_owned();
                overlay.values.insert("field_logo".into(), logo.into());
                overlay
                    .values
                    .insert("field_channel".into(), "Destrosphere".into());
                m.overlay = Some(filled(&overlay, &|t| {
                    t.replace("{title}", "Four down with one magazine left")
                }));
                let (w, h) = (format.width, format.height);
                let mut export = Renderer::new(&gpu, w, h);
                export.set_layers(PageLayer::boxed().unwrap(), true);
                let mut preview = Renderer::new(&gpu, w, h);
                preview.set_layers(PageLayer::boxed().unwrap(), false);
                let mut pictures = Vec::new();
                for t in [0.3, 1.2, 3.5, 9.0] {
                    export.render(&m, t).unwrap();
                    let want = export.read_rgba().unwrap();
                    let started = Instant::now();
                    loop {
                        preview.render(&m, t).unwrap();
                        assert_eq!(preview.layer_error(), None);
                        if !preview.layer_late() {
                            break;
                        }
                        assert!(started.elapsed() < FIRST, "{id}: no preview at {t} s");
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    let got = preview.read_rgba().unwrap();
                    let off = want.iter().zip(&got).filter(|(a, b)| a.abs_diff(**b) > 3);
                    assert_eq!(off.count(), 0, "{id} {shape:?} at {t} s");
                    if let Some(shots) = &shots {
                        std::fs::create_dir_all(shots).unwrap();
                        let path = shots.join(format!("{id}-{shape:?}-{t}.png"));
                        image::save_buffer(path, &want, w, h, image::ColorType::Rgba8).unwrap();
                    }
                    pictures.push(want);
                }
                assert_ne!(pictures[0], pictures[2], "{id} moves at the start");
            }
        }
        // No animation stands still, Repeat moves again later, and an overlay with nothing
        // filled in leaves the picture alone (the frame keeps its lines).
        let format = Format::of_shape(Shape::Vertical, 720, 60);
        let (w, h) = (format.width, format.height);
        let mut bare = Montage::new("t", format);
        bare.segments.push(Segment::new(1, &clip, 0.0, 10.0));
        let mut renderer = Renderer::new(&gpu, w, h);
        renderer.set_layers(PageLayer::boxed().unwrap(), true);
        let mut at = |m: &Montage, t: f64, name: &str| {
            renderer.render(m, t).unwrap();
            let picture = renderer.read_rgba().unwrap();
            if let Some(shots) = &shots {
                let path = shots.join(format!("{name}-{t}.png"));
                image::save_buffer(path, &picture, w, h, image::ColorType::Rgba8).unwrap();
            }
            picture
        };
        let clean = at(&bare, 5.0, "bare");
        for (i, (id, _)) in SHIPPED.iter().enumerate() {
            let with = |animation: &str, named: bool| {
                let mut overlay = Overlay {
                    page: shipped_page(i).unwrap(),
                    ..Overlay::default()
                };
                let mut set = |k: &str, v: String| {
                    overlay.values.insert(format!("field_{k}"), v.into());
                };
                set("animation", animation.into());
                set("every", "4".into());
                set("stay", "1".into());
                set("title", String::new());
                if named {
                    set("logo", logo.to_string_lossy().into_owned());
                    set("channel", "Destrosphere".into());
                }
                Montage {
                    overlay: Some(overlay),
                    ..bare.clone()
                }
            };
            let still = with("none", true);
            let first = at(&still, 0.3, &format!("{id}-none"));
            assert_eq!(first, at(&still, 4.3, id), "{id} stands still");
            assert_ne!(first, clean, "{id} shows without animation");
            let again = with("repeat", true);
            let moving = at(&again, 4.3, &format!("{id}-repeat"));
            let resting = at(&again, 3.9, &format!("{id}-repeat"));
            assert_ne!(moving, resting, "{id} moves again");
            let empty = at(&with("start", false), 5.0, &format!("{id}-empty"));
            if *id != "frame" {
                assert_eq!(empty, clean, "{id} with nothing filled in");
            }
        }
        // A page that is gone is an error, not a short without its logo.
        let mut m = Montage::new("t", Format::VERTICAL);
        m.segments.push(Segment::new(1, &clip, 0.0, 10.0));
        m.overlay = Some(Overlay {
            page: dir.join("gone/index.html").to_string_lossy().into_owned(),
            ..Overlay::default()
        });
        let mut export = Renderer::new(&gpu, 720, 1280);
        export.set_layers(PageLayer::boxed().unwrap(), true);
        let error = export.render(&m, 1.0).unwrap_err().to_string();
        assert_eq!(error, "The overlay page gone/index.html is missing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn customizing_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("clutch-customize-{}", std::process::id()));
        let page = dir.join("mine/index.html");
        std::fs::create_dir_all(page.parent().unwrap()).unwrap();
        std::fs::write(&page, "<p>").unwrap();
        std::fs::write(dir.join("mine/clutch.json"), "{}").unwrap();
        let source = page.to_string_lossy().into_owned();
        let out = dir.join("out");
        let a = customize(&source, &out).unwrap();
        let b = customize(&source, &out).unwrap();
        assert_ne!(a, b);
        for copy in [a, b] {
            assert!(copy.is_file());
            assert!(copy.with_file_name("clutch.json").is_file());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
