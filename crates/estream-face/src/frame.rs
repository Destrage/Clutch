//! Camera frames (NV12) and cutting model inputs out of them.

use crate::FaceError;
use estream_core::Timestamp;

/// An owned NV12 camera frame: `height` rows of Y, then `height / 2` rows of CbCr, `stride` bytes each.
#[derive(Clone, Debug, Default)]
pub struct Frame {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    /// BT.709 colors (else BT.601).
    pub bt709: bool,
    pub full_range: bool,
    pub time: Timestamp,
}

impl Frame {
    pub fn view(&self) -> Result<FrameView<'_>, FaceError> {
        let (w, h, stride) = (
            self.width as usize,
            self.height as usize & !1,
            self.stride as usize,
        );
        let needed = stride.checked_mul(h).and_then(|y| y.checked_add(y / 2));
        if w < 2 || h < 2 || stride < w || needed.is_none_or(|n| self.data.len() < n) {
            return Err(FaceError::Frame);
        }
        let (y, uv) = self.data.split_at(stride * h);
        // Y'CbCr to R'G'B' factors: red from Cr, green from Cb and Cr, blue from Cb.
        let m = if self.bt709 {
            [1.5748, 0.1873, 0.4681, 1.8556]
        } else {
            [1.402, 0.3441, 0.7141, 1.772]
        };
        let (offset, luma, chroma) = if self.full_range {
            (0.0, 1.0 / 255.0, 1.0 / 255.0)
        } else {
            (16.0, 1.0 / 219.0, 1.0 / 224.0)
        };
        Ok(FrameView {
            y,
            uv,
            width: w & !1,
            height: h,
            stride,
            offset,
            luma,
            matrix: m.map(|f| f * chroma),
        })
    }
}

/// A checked frame that can be sampled as RGB.
pub struct FrameView<'a> {
    y: &'a [u8],
    uv: &'a [u8],
    pub(crate) width: usize,
    pub(crate) height: usize,
    stride: usize,
    offset: f32,
    luma: f32,
    matrix: [f32; 4],
}

/// A square cut out of a frame: center and side in pixels, turned by `angle` radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Region {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub angle: f32,
}

impl Region {
    /// Frame position of a point in the region (-0.5 to 0.5 on each axis).
    pub fn at(&self, u: f32, v: f32) -> (f32, f32) {
        let (s, c) = self.angle.sin_cos();
        let (u, v) = (u * self.size, v * self.size);
        (self.x + u * c - v * s, self.y + u * s + v * c)
    }

    /// So close to `other` that a face fits equally well in both.
    pub fn nearly(&self, other: &Self) -> bool {
        let near = 0.04 * other.size;
        (self.x - other.x).hypot(self.y - other.y) < near
            && (self.size - other.size).abs() < near
            && (self.angle - other.angle).abs() < 0.06
    }
}

/// How a picture is brightened for the models, which know faces in normal light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Light {
    /// Taken off first: the gray veil of a dark, noisy picture.
    black: f32,
    gain: f32,
}

/// Average brightness faces are lifted to.
const BRIGHT: f32 = 0.42;
const MAX_GAIN: f32 = 8.0;
/// From this gain on there is so much noise that samples are averaged over a wider area.
const NOISY: f32 = 2.0;

impl FrameView<'_> {
    /// The light in the middle of `region`. Bright pictures stay as they are.
    pub(crate) fn light(&self, region: Region) -> Light {
        const N: usize = 32;
        let mut levels = Vec::with_capacity(N * N);
        for i in 0..N * N {
            let at = |k: usize| ((k as f32 + 0.5) / N as f32 - 0.5) * 0.7;
            let (x, y) = region.at(at(i % N), at(i / N));
            if x >= 0.0 && y >= 0.0 && x < self.width as f32 && y < self.height as f32 {
                let level = self.y[y as usize * self.stride + x as usize] as f32;
                levels.push(((level - self.offset) * self.luma).clamp(0.0, 1.0));
            }
        }
        if levels.is_empty() {
            return Light {
                black: 0.0,
                gain: 1.0,
            };
        }
        let mean = levels.iter().sum::<f32>() / levels.len() as f32;
        let low = levels.len() / 20;
        let dark = *levels.select_nth_unstable_by(low, f32::total_cmp).1;
        // None of it in normal light, so nothing jumps where the correction begins.
        let black = dark * 0.8 * ((BRIGHT - mean) / BRIGHT).clamp(0.0, 1.0);
        Light {
            black,
            gain: (BRIGHT / (mean - black).max(1e-3)).clamp(1.0, MAX_GAIN),
        }
    }

    /// RGB in 0–1 at a pixel position (smooth in brightness), black outside the frame.
    fn rgb(&self, x: f32, y: f32) -> [f32; 3] {
        let (x, y) = (x - 0.5, y - 0.5);
        // Also false for NaN.
        let inside =
            x > -0.5 && y > -0.5 && x < self.width as f32 - 0.5 && y < self.height as f32 - 0.5;
        if !inside {
            return [0.0; 3];
        }
        let (x, y) = (x.max(0.0), y.max(0.0));
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let luma = |x: usize, y: usize| self.y[y * self.stride + x] as f32;
        let top = luma(x0, y0) * (1.0 - fx) + luma(x1, y0) * fx;
        let bottom = luma(x0, y1) * (1.0 - fx) + luma(x1, y1) * fx;
        let l = (top * (1.0 - fy) + bottom * fy - self.offset) * self.luma;
        let c = (y0 / 2) * self.stride + (x0 & !1);
        let (cb, cr) = (self.uv[c] as f32 - 128.0, self.uv[c + 1] as f32 - 128.0);
        let m = &self.matrix;
        [l + m[0] * cr, l - m[1] * cb - m[2] * cr, l + m[3] * cb].map(|v| v.clamp(0.0, 1.0))
    }

    /// Cuts `region` out as `n` × `n` RGB values, each `value * scale + bias`. Regions much larger
    /// than `n` average several samples per value, so small faces don't flicker in and out.
    pub(crate) fn cut(&self, region: Region, n: usize, scale: f32, bias: f32, out: &mut Vec<f32>) {
        out.clear();
        out.reserve(n * n * 3);
        let light = self.light(region);
        let noisy = light.gain > NOISY;
        let taps = (region.size / n as f32 / 2.0).round().clamp(1.0, 2.0) as usize;
        let taps = if noisy { 3 } else { taps };
        let wide = if noisy { 2.0 } else { 1.0 };
        let (cell, share) = (1.0 / n as f32, 1.0 / (taps * taps) as f32);
        let at = |k: usize, tap: usize| {
            let inside = (tap as f32 + 0.5) / taps as f32 - 0.5;
            (k as f32 + 0.5 + inside * wide) * cell - 0.5
        };
        for row in 0..n {
            for col in 0..n {
                let mut sum = [0.0f32; 3];
                for i in 0..taps * taps {
                    let (x, y) = region.at(at(col, i % taps), at(row, i / taps));
                    let rgb = self.rgb(x, y);
                    for (s, c) in sum.iter_mut().zip(rgb) {
                        *s += c;
                    }
                }
                out.extend(sum.map(|s| {
                    let lit = ((s * share - light.black) * light.gain).clamp(0.0, 1.0);
                    lit * scale + bias
                }));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gray(level: u8, bt709: bool, full_range: bool) -> Frame {
        let mut data = vec![level; 64 * 32];
        data.extend(vec![128; 64 * 16]);
        Frame {
            data,
            width: 60,
            height: 32,
            stride: 64,
            bt709,
            full_range,
            time: Timestamp::default(),
        }
    }

    #[test]
    fn white_and_black_use_the_whole_range() {
        for (level, full, want) in [(235, false, 1.0), (16, false, 0.0), (255, true, 1.0)] {
            let f = gray(level, true, full);
            for c in f.view().unwrap().rgb(30.0, 10.0) {
                assert!((c - want).abs() < 0.01, "{level}: {c}");
            }
        }
    }

    #[test]
    fn red_is_red() {
        let mut f = gray(81, false, false);
        for uv in f.data[64 * 32..].chunks_mut(2) {
            uv.copy_from_slice(&[90, 240]);
        }
        let [r, g, b] = f.view().unwrap().rgb(20.0, 20.0);
        assert!(r > 0.97 && g < 0.03 && b < 0.03, "{r} {g} {b}");
    }

    #[test]
    fn outside_is_black_and_short_frames_are_refused() {
        let mut f = gray(235, true, false);
        let v = f.view().unwrap();
        for (x, y) in [(-3.0, 5.0), (61.0, 5.0), (5.0, 40.0), (f32::NAN, 5.0)] {
            assert_eq!(v.rgb(x, y), [0.0; 3]);
        }
        f.data.truncate(64 * 40);
        assert!(matches!(f.view(), Err(FaceError::Frame)));
    }
}
