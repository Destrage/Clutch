//! Taking camera noise out of the face picture by combining it with the ones before.
//!
//! In a dark room most of what changes from frame to frame is noise. Where nothing moves, the new
//! picture only adds its share to what was there; where something does (a lip, an eyelid), the new
//! one is used as it is, so expressions are neither smeared nor late.

use crate::frame::Region;

/// Motion is judged in squares of this many values.
const BLOCK: usize = 8;
/// More than this is never noise.
const MAX_NOISE: f32 = 0.12;
/// Share of the new picture where nothing moves.
const STILL: f32 = 0.25;

/// The cleaned picture so far.
#[derive(Default)]
pub(crate) struct Calm {
    /// Where in the camera picture `values` was cut out; `None` before the first one.
    region: Option<Region>,
    /// `n` × `n` RGB values.
    values: Vec<f32>,
    aligned: Vec<f32>,
    /// Share of the new picture for each block.
    shares: Vec<f32>,
    spreads: Vec<f32>,
    /// How noisy the camera is, as far as known. It starts at nothing.
    noise: f32,
}

impl Calm {
    pub fn reset(&mut self) {
        self.region = None;
    }

    /// Cleans `new`, the `n` × `n` picture cut out at `region`, in place.
    pub fn clean(&mut self, region: Region, n: usize, new: &mut Vec<f32>) {
        let before = self.region.replace(region);
        if let Some(before) = before
            && self.values.len() == new.len()
        {
            if before != region {
                self.align(before, region, n);
            }
            self.measure(n, new);
            self.mix(n, new);
        }
        self.values.clone_from(new);
    }

    /// Moves the picture so far to where the new one was cut out.
    fn align(&mut self, from: Region, to: Region, n: usize) {
        self.aligned.clear();
        let (sin, cos) = from.angle.sin_cos();
        let last = (n - 1) as f32;
        for i in 0..n * n {
            let at = |k: usize| (k as f32 + 0.5) / n as f32 - 0.5;
            let (x, y) = to.at(at(i % n), at(i / n));
            let (x, y) = (x - from.x, y - from.y);
            let place = |v: f32| ((v / from.size + 0.5) * n as f32 - 0.5).clamp(0.0, last);
            let (u, v) = (place(x * cos + y * sin), place(y * cos - x * sin));
            let (col, row) = ((u as usize).min(n - 2), (v as usize).min(n - 2));
            let (fu, fv) = (u - col as f32, v - row as f32);
            let first = (row * n + col) * 3;
            for c in first..first + 3 {
                let line = |c: usize| self.values[c] * (1.0 - fu) + self.values[c + 3] * fu;
                self.aligned
                    .push(line(c) * (1.0 - fv) + line(c + n * 3) * fv);
            }
        }
        std::mem::swap(&mut self.values, &mut self.aligned);
    }

    /// Finds out what moved, compared with how noisy the whole picture is.
    fn measure(&mut self, n: usize, new: &[f32]) {
        let side = n / BLOCK;
        self.shares.clear();
        self.spreads.clear();
        for block in 0..side * side {
            let (left, top) = (block % side * BLOCK, block / side * BLOCK);
            let (mut sum, mut squares) = (0.0f32, 0.0f32);
            for row in top..top + BLOCK {
                for col in left..left + BLOCK {
                    let i = (row * n + col) * 3;
                    let light = |v: &[f32]| (v[i] + v[i + 1] + v[i + 2]) / 3.0;
                    let change = light(new) - light(&self.values);
                    sum += change;
                    squares += change * change;
                }
            }
            let count = (BLOCK * BLOCK) as f32;
            let mean = sum / count;
            self.shares.push(mean.abs());
            self.spreads
                .push((squares / count - mean * mean).max(0.0).sqrt());
        }
        // Mostly the picture keeps still, so the middle value is the noise. When everything changes
        // at once (the head left) it is not, so the noise is only believed to grow slowly. Without
        // that, a head that is gone would live on in the picture.
        let mut sorted = std::mem::take(&mut self.aligned);
        sorted.clone_from(&self.spreads);
        let middle = sorted.len() / 2;
        let middle = *sorted.select_nth_unstable_by(middle, f32::total_cmp).1;
        self.aligned = sorted;
        let noise = middle.min(self.noise);
        self.noise = middle.min(self.noise * 1.1 + 0.001).min(MAX_NOISE);
        for (share, spread) in self.shares.iter_mut().zip(&self.spreads) {
            // Noise nearly cancels out in a block's mean, and is spread alike everywhere.
            let shifted = *share / (0.8 * noise + 0.006);
            let changed = spread / (1.5 * noise + 0.006);
            let moved = (shifted.max(changed) - 0.7).clamp(0.0, 1.0);
            *share = STILL + (1.0 - STILL) * moved;
        }
    }

    fn mix(&self, n: usize, new: &mut [f32]) {
        let side = n / BLOCK;
        for row in 0..n {
            for col in 0..n {
                // Between the middles of the blocks, so no edges show.
                let at = |k: usize| {
                    let v = (k as f32 + 0.5) / BLOCK as f32 - 0.5;
                    let first = (v.max(0.0) as usize).min(side - 2);
                    (first, (v - first as f32).clamp(0.0, 1.0))
                };
                let ((x, fx), (y, fy)) = (at(col), at(row));
                let share = |x: usize, y: usize| self.shares[y * side + x];
                let top = share(x, y) * (1.0 - fx) + share(x + 1, y) * fx;
                let bottom = share(x, y + 1) * (1.0 - fx) + share(x + 1, y + 1) * fx;
                let share = top * (1.0 - fy) + bottom * fy;
                let i = (row * n + col) * 3;
                for (new, old) in new[i..i + 3].iter_mut().zip(&self.values[i..]) {
                    *new = old + (*new - old) * share;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: usize = 64;
    const HERE: Region = Region {
        x: 100.0,
        y: 100.0,
        size: 64.0,
        angle: 0.0,
    };

    /// A smooth picture with a dark spot ("mouth") of `open` rows, and noise.
    fn picture(open: usize, noise: f32, seed: &mut u32) -> Vec<f32> {
        let mut values = Vec::new();
        for i in 0..N * N {
            let (x, y) = (i % N, i / N);
            let mouth = (20..44).contains(&x) && (40..40 + open).contains(&y);
            let level = if mouth { 0.1 } else { 0.3 + x as f32 / 200.0 };
            for _ in 0..3 {
                *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let random = (*seed >> 8) as f32 / (1 << 24) as f32 - 0.5;
                values.push(level + random * 2.0 * noise);
            }
        }
        values
    }

    fn error(a: &[f32], b: &[f32]) -> f32 {
        let squares: f32 = a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum();
        (squares / a.len() as f32).sqrt()
    }

    #[test]
    fn noise_goes_and_a_mouth_that_opens_shows_at_once() {
        let (mut calm, mut seed) = (Calm::default(), 7);
        let clean = picture(0, 0.0, &mut seed);
        let mut shown = Vec::new();
        for _ in 0..60 {
            shown = picture(0, 0.15, &mut seed);
            calm.clean(HERE, N, &mut shown);
        }
        let raw = error(&picture(0, 0.15, &mut seed), &clean);
        assert!(
            error(&shown, &clean) < raw * 0.5,
            "{}",
            error(&shown, &clean)
        );
        shown = picture(12, 0.15, &mut seed);
        calm.clean(HERE, N, &mut shown);
        let inside: Vec<f32> = (44..48)
            .flat_map(|y| (28..36).map(move |x| (y * N + x) * 3))
            .map(|i| shown[i])
            .collect();
        let level = inside.iter().sum::<f32>() / inside.len() as f32;
        assert!(level < 0.15, "the open mouth is still {level}");
    }

    #[test]
    fn nothing_is_left_when_everything_changes_at_once() {
        for noise in [0.0, 0.05, 0.12] {
            let (mut calm, mut seed) = (Calm::default(), 7);
            for _ in 0..60 {
                calm.clean(HERE, N, &mut picture(24, noise, &mut seed));
            }
            // The same brightness on average, but another picture.
            let gone: Vec<f32> = picture(24, noise, &mut seed).into_iter().rev().collect();
            let mut shown = gone.clone();
            calm.clean(HERE, N, &mut shown);
            assert!(error(&shown, &gone) < 0.05 + noise * 0.5, "noise {noise}");
        }
    }

    #[test]
    fn the_picture_so_far_moves_along_with_the_area() {
        // The same scene, cut out 8 pixels further right.
        let mut calm = Calm::default();
        let whole = |x: f32| 0.3 + x / 300.0;
        let cut = |left: f32| -> Vec<f32> {
            let value = |i: usize| whole(left + (i / 3 % N) as f32 + 0.5);
            (0..N * N * 3).map(value).collect()
        };
        calm.clean(HERE, N, &mut cut(68.0));
        let there = Region { x: 108.0, ..HERE };
        calm.align(HERE, there, N);
        for (i, v) in calm.values.iter().enumerate() {
            if i / 3 % N < N - 10 {
                assert!((v - cut(76.0)[i % (N * 3)]).abs() < 0.002, "{i}: {v}");
            }
        }
    }
}
