//! OBS filters that Clutch has, with their values converted to Clutch's ranges.

use crate::FilterDef;
use crate::import::Report;
use estream_core::Rgba8;
use serde_json::{Value, json};

/// OBS's audio filter ids (the rest are video filters).
const AUDIO: &[&str] = &[
    "gain_filter",
    "noise_suppress_filter",
    "noise_suppress_filter_v2",
    "noise_gate_filter",
    "compressor_filter",
    "limiter_filter",
    "expander_filter",
    "upward_compressor_filter",
    "invert_polarity_filter",
    "basic_eq_filter",
    "eq3_filter",
    "vst_filter",
];

pub(super) fn is_audio(id: &str) -> bool {
    AUDIO.contains(&base(id))
}

/// The id without OBS's version suffix ("color_filter_v2" → "color_filter").
fn base(id: &str) -> &str {
    match id.rsplit_once("_v") {
        Some((b, v)) if v.chars().all(|c| c.is_ascii_digit()) && !v.is_empty() => b,
        _ => id,
    }
}

fn num(s: &Value, k: &str) -> Option<f64> {
    s.get(k).and_then(Value::as_f64)
}

fn text<'a>(s: &'a Value, k: &str) -> &'a str {
    s.get(k).and_then(Value::as_str).unwrap_or_default()
}

/// An OBS color (`0xAABBGGRR`).
pub(super) fn abgr(v: u64) -> Rgba8 {
    let [r, g, b, a] = (v as u32).to_le_bytes();
    Rgba8::new(r, g, b, a)
}

fn hue(c: Rgba8) -> f64 {
    let (r, g, b) = (c.r as f64 / 255.0, c.g as f64 / 255.0, c.b as f64 / 255.0);
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    if d <= 0.0 {
        return 0.0;
    }
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h * 60.0
}

fn def(kind: &str, enabled: bool, settings: Value) -> FilterDef {
    FilterDef {
        id: uuid::Uuid::now_v7().to_string(),
        kind: kind.into(),
        enabled,
        settings,
    }
}

/// An OBS video filter as a Clutch filter, or `None` (noted in `report`).
pub(super) fn video(f: &Value, source: &str, report: &mut Report) -> Option<FilterDef> {
    let id = text(f, "id");
    let name = text(f, "name");
    let what = format!("{source}: filter \"{name}\"");
    let enabled = f.get("enabled").and_then(Value::as_bool).unwrap_or(true);
    let s = f.get("settings").cloned().unwrap_or(json!({}));
    let v2 = id.ends_with("_v2");
    let settings = match base(id) {
        "color_filter" => {
            // v1 used 0–100 for opacity.
            let opacity = num(&s, "opacity").map_or(1.0, |o| if v2 { o } else { o / 100.0 });
            json!({
                "brightness": num(&s, "brightness").unwrap_or(0.0).clamp(-1.0, 1.0),
                "contrast": num(&s, "contrast").unwrap_or(0.0).clamp(-1.0, 1.0),
                // OBS: 0 = unchanged; Clutch: 1 = unchanged.
                "saturation": (1.0 + num(&s, "saturation").unwrap_or(0.0)).clamp(0.0, 3.0),
                "gamma": num(&s, "gamma").unwrap_or(0.0).clamp(-2.0, 2.0),
                "hue_shift": num(&s, "hue_shift").unwrap_or(0.0),
                "opacity": opacity.clamp(0.0, 1.0),
            })
        }
        "chroma_key_filter" | "color_key_filter" => {
            let key = match text(&s, "key_color_type") {
                "blue" => 240.0,
                "magenta" => 300.0,
                "red" => 0.0,
                "custom" => hue(abgr(num(&s, "key_color").unwrap_or(0.0) as u64)),
                _ => 120.0,
            };
            if base(id) == "color_key_filter" {
                report.changed(&what, "color key became a chroma key on the same color");
            }
            // OBS: 1–1000.
            let part = |k: &str, d: f64| num(&s, k).map_or(d, |v| v / 1000.0);
            json!({
                "hue": key,
                "similarity": part("similarity", 0.4).clamp(0.0, 1.0),
                "smoothness": part("smoothness", 0.08).clamp(0.0, 0.5),
                "spill": part("spill", 0.1).clamp(0.0, 1.0),
            })
        }
        "luma_key_filter" => json!({
            "low": num(&s, "luma_min").unwrap_or(0.0).clamp(0.0, 1.0),
            "high": num(&s, "luma_max").unwrap_or(1.0).clamp(0.0, 1.0),
            "smoothness": num(&s, "luma_max_smooth")
                .unwrap_or(0.0)
                .max(num(&s, "luma_min_smooth").unwrap_or(0.0))
                .clamp(0.0, 0.5),
        }),
        "crop_filter" => {
            let px = |k: &str| num(&s, k).unwrap_or(0.0);
            if s.get("relative").and_then(Value::as_bool) == Some(false) {
                report.changed(&what, "set as crop on each side (it was a fixed size)");
            }
            json!({
                "left": px("left"),
                "top": px("top"),
                "right": px("right"),
                "bottom": px("bottom"),
            })
        }
        "sharpness_filter" => {
            json!({ "amount": num(&s, "sharpness").unwrap_or(0.08).clamp(0.0, 2.0) })
        }
        "mask_filter" => {
            let file = text(&s, "image_path");
            json!({
                "file": file,
                "use_luminance": if text(&s, "type").contains("alpha") { 0.0 } else { 1.0 },
            })
        }
        "clut_filter" => {
            let file = text(&s, "image_path");
            if !file.to_lowercase().ends_with(".cube") {
                report.skipped(&what, "image LUTs aren't supported; use a .cube LUT");
                return None;
            }
            json!({ "file": file, "strength": num(&s, "clut_amount").unwrap_or(1.0).clamp(0.0, 1.0) })
        }
        "scroll_filter" => {
            report.skipped(&what, "scrolling isn't available yet");
            return None;
        }
        "gpu_delay" | "async_delay_filter" => {
            report.skipped(&what, "video delay isn't available");
            return None;
        }
        "scale_filter" => {
            report.skipped(&what, "set the size in the item's layout instead");
            return None;
        }
        "shader_filter" => {
            report.skipped(
                &what,
                "OBS shaders don't run in Clutch; Clutch has its own custom shader filter",
            );
            return None;
        }
        "color_grade_filter" => {
            report.skipped(&what, "use Clutch's LUT filter with a .cube file");
            return None;
        }
        _ => {
            report.skipped(&what, "plugin filter not available");
            return None;
        }
    };
    let kind = match base(id) {
        "color_filter" => "color_correction",
        "chroma_key_filter" | "color_key_filter" => "chroma_key",
        "luma_key_filter" => "luma_key",
        "crop_filter" => "crop_pad",
        "sharpness_filter" => "sharpen",
        "mask_filter" => "image_mask",
        _ => "lut",
    };
    Some(def(kind, enabled, settings))
}

/// An OBS audio filter as a Clutch audio filter, or `None` (noted in `report`).
pub(super) fn audio(f: &Value, source: &str, report: &mut Report) -> Option<FilterDef> {
    let id = text(f, "id");
    let name = text(f, "name");
    let what = format!("{source}: filter \"{name}\"");
    let enabled = f.get("enabled").and_then(Value::as_bool).unwrap_or(true);
    let s = f.get("settings").cloned().unwrap_or(json!({}));
    let ms = |k: &str, d: f64| num(&s, k).unwrap_or(d);
    let (kind, settings) = match base(id) {
        "gain_filter" => (
            "gain",
            json!({ "gain_db": ms("db", 0.0).clamp(-30.0, 30.0) }),
        ),
        "noise_suppress_filter" => {
            // NVIDIA's denoiser is the strong one; RNNoise and Speex are lighter.
            let strong = text(&s, "method").starts_with("nvafx");
            (
                "noise_suppression",
                json!({ "strength": if strong { 1.0 } else { 0.0 }, "amount": 100.0 }),
            )
        }
        "noise_gate_filter" => (
            "noise_gate",
            json!({
                "open_db": ms("open_threshold", -26.0),
                "close_db": ms("close_threshold", -32.0),
                "attack_ms": ms("attack_time", 25.0),
                "hold_ms": ms("hold_time", 200.0),
                "release_ms": ms("release_time", 150.0),
            }),
        ),
        "compressor_filter" => {
            if !text(&s, "sidechain_source").is_empty() && text(&s, "sidechain_source") != "none" {
                report.changed(
                    &what,
                    "sidechain (ducking) isn't available; it compresses on its own",
                );
            }
            (
                "compressor",
                json!({
                    "threshold_db": ms("threshold", -18.0),
                    "ratio": ms("ratio", 10.0).clamp(1.0, 32.0),
                    "attack_ms": ms("attack_time", 6.0),
                    "release_ms": ms("release_time", 60.0).max(1.0),
                    "makeup_db": ms("output_gain", 0.0).clamp(-32.0, 32.0),
                }),
            )
        }
        "limiter_filter" => (
            "limiter",
            json!({
                "threshold_db": ms("threshold", -6.0),
                "release_ms": ms("release_time", 60.0).max(1.0),
            }),
        ),
        "expander_filter" => {
            report.changed(&what, "became a noise gate at the same threshold");
            let t = ms("threshold", -40.0);
            (
                "noise_gate",
                json!({
                    "open_db": t,
                    "close_db": t - 6.0,
                    "attack_ms": ms("attack_time", 10.0),
                    "hold_ms": 0.0,
                    "release_ms": ms("release_time", 50.0),
                }),
            )
        }
        "vst_filter" => {
            report.skipped(&what, "VST plugins aren't supported");
            return None;
        }
        "eq3_filter"
        | "basic_eq_filter"
        | "upward_compressor_filter"
        | "invert_polarity_filter" => {
            report.skipped(&what, "this filter isn't available yet");
            return None;
        }
        _ => {
            report.skipped(&what, "plugin filter not available");
            return None;
        }
    };
    Some(def(kind, enabled, settings))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn filter(id: &str, settings: Value) -> Value {
        json!({ "id": id, "name": "F", "enabled": true, "settings": settings })
    }

    #[test]
    fn color_correction_ranges() {
        let mut r = Report::default();
        let f = video(
            &filter(
                "color_filter_v2",
                json!({"brightness": 0.1, "saturation": -0.5, "contrast": 3.0}),
            ),
            "Cam",
            &mut r,
        )
        .unwrap();
        assert_eq!(f.kind, "color_correction");
        assert_eq!(f.settings["saturation"], 0.5);
        assert_eq!(f.settings["contrast"], 1.0);
        assert_eq!(f.settings["opacity"], 1.0);
        assert!(r.is_clean());
    }

    #[test]
    fn chroma_key_and_custom_color() {
        let mut r = Report::default();
        // Custom pure blue, as OBS stores it (0xAABBGGRR).
        let f = video(
            &filter(
                "chroma_key_filter_v2",
                json!({"key_color_type": "custom", "key_color": 0xffff0000u32, "similarity": 400}),
            ),
            "Cam",
            &mut r,
        )
        .unwrap();
        assert_eq!(f.settings["hue"], 240.0);
        assert_eq!(f.settings["similarity"], 0.4);
    }

    #[test]
    fn plugin_and_unsupported_filters_are_reported() {
        let mut r = Report::default();
        assert!(video(&filter("streamfx-filter-blur", json!({})), "Cam", &mut r).is_none());
        assert!(video(&filter("scroll_filter", json!({})), "Ticker", &mut r).is_none());
        assert!(audio(&filter("vst_filter", json!({})), "Mic", &mut r).is_none());
        assert_eq!(r.skipped.len(), 3);
        assert_eq!(r.skipped[0].reason, "plugin filter not available");
    }

    #[test]
    fn audio_filters() {
        let mut r = Report::default();
        let gate = audio(
            &filter(
                "noise_gate_filter",
                json!({"open_threshold": -30.0, "close_threshold": -40.0}),
            ),
            "Mic",
            &mut r,
        )
        .unwrap();
        assert_eq!(
            (gate.kind.as_str(), gate.settings["open_db"].as_f64()),
            ("noise_gate", Some(-30.0))
        );
        let ns = audio(
            &filter(
                "noise_suppress_filter_v2",
                json!({"method": "nvafx_denoiser"}),
            ),
            "Mic",
            &mut r,
        )
        .unwrap();
        assert_eq!(ns.settings["strength"], 1.0);
        assert!(is_audio("noise_suppress_filter_v2") && !is_audio("color_filter_v2"));
    }
}
