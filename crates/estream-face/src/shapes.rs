//! Reading expressions from landmarks with MediaPipe's Blendshape V2: how strong each of 52 small
//! face movements is (a smile on the left, the inner eyebrows raised, the lips pursed, …).
//!
//! It is a small MLP-Mixer. Clutch runs Google's own file: the weights are read from their places
//! in it, and the few steps they are used in are below.

use glam::Vec3;

static MODEL: &[u8] = include_bytes!("../models/face_blendshapes.tflite");

/// Number of movements. The first one says "nothing" and isn't used.
pub const SHAPES: usize = 52;

/// Movements by their number. Left and right are the person's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Shape {
    BrowDownLeft = 1,
    BrowDownRight = 2,
    BrowInnerUp = 3,
    BrowOuterUpLeft = 4,
    BrowOuterUpRight = 5,
    LookDownLeft = 11,
    LookDownRight = 12,
    LookInLeft = 13,
    LookInRight = 14,
    LookOutLeft = 15,
    LookOutRight = 16,
    LookUpLeft = 17,
    LookUpRight = 18,
    JawOpen = 25,
    FrownLeft = 30,
    FrownRight = 31,
    Funnel = 32,
    Pucker = 38,
    SmileLeft = 44,
    SmileRight = 45,
}

/// How strong each movement is, from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shapes(pub [f32; SHAPES]);

impl Default for Shapes {
    fn default() -> Self {
        Self([0.0; SHAPES])
    }
}

impl Shapes {
    pub fn get(&self, shape: Shape) -> f32 {
        self.0[shape as usize]
    }

    /// The mean of two movements, mostly the left and right one.
    pub fn both(&self, a: Shape, b: Shape) -> f32 {
        (self.get(a) + self.get(b)) / 2.0
    }
}

/// The landmarks the model looks at.
const POINTS: [u16; 146] = [
    0, 1, 4, 5, 6, 7, 8, 10, 13, 14, 17, 21, 33, 37, 39, 40, 46, 52, 53, 54, 55, 58, 61, 63, 65,
    66, 67, 70, 78, 80, 81, 82, 84, 87, 88, 91, 93, 95, 103, 105, 107, 109, 127, 132, 133, 136,
    144, 145, 146, 148, 149, 150, 152, 153, 154, 155, 157, 158, 159, 160, 161, 162, 163, 168, 172,
    173, 176, 178, 181, 185, 191, 195, 197, 234, 246, 249, 251, 263, 267, 269, 270, 276, 282, 283,
    284, 285, 288, 291, 293, 295, 296, 297, 300, 308, 310, 311, 312, 314, 317, 318, 321, 323, 324,
    332, 334, 336, 338, 356, 361, 362, 365, 373, 374, 375, 377, 378, 379, 380, 381, 382, 384, 385,
    386, 387, 388, 389, 390, 397, 398, 400, 402, 405, 409, 415, 454, 466, 468, 469, 470, 471, 472,
    473, 474, 475, 476, 477,
];

/// Tokens (96 mixes of the points and one for the answer) and values per token.
const TOKENS: usize = 97;
const WIDTH: usize = 64;
const TOKEN_HIDDEN: usize = 384;
const HIDDEN: usize = 256;

/// Where a block's weights start in the file: scales before mixing tokens and before mixing values,
/// then weights and offsets of the four layers.
struct Places {
    scale_tokens: usize,
    scale_values: usize,
    tokens: [(usize, usize); 2],
    values: [(usize, usize); 2],
}

const BLOCKS: [Places; 4] = [
    Places {
        scale_tokens: 3856,
        scale_values: 4000,
        tokens: [(795_872, 905_184), (721_360, 900_160)],
        values: [(688_576, 904_656), (655_792, 900_016)],
    },
    Places {
        scale_tokens: 4144,
        scale_values: 4288,
        tokens: [(581_280, 903_872), (506_768, 899_808)],
        values: [(473_984, 903_344), (441_200, 899_664)],
    },
    Places {
        scale_tokens: 4432,
        scale_values: 4576,
        tokens: [(366_688, 902_560), (292_176, 899_456)],
        values: [(259_392, 902_032), (226_608, 899_312)],
    },
    Places {
        scale_tokens: 4720,
        scale_values: 4864,
        tokens: [(152_096, 901_248), (77_584, 899_104)],
        values: [(44_800, 900_720), (12_016, 898_960)],
    },
];

/// 16-bit floating point numbers, which the file uses, as `f32`.
fn half(bits: u16) -> f32 {
    let sign = if bits >> 15 == 1 { -1.0 } else { 1.0 };
    let (exponent, fraction) = (i32::from(bits >> 10 & 31), f32::from(bits & 1023));
    sign * match exponent {
        0 => fraction * 2f32.powi(-24),
        _ => (1.0 + fraction / 1024.0) * 2f32.powi(exponent - 15),
    }
}

fn weights(at: usize, count: usize) -> Vec<f32> {
    let bytes = MODEL[at..at + count * 2].as_chunks::<2>().0;
    bytes.iter().map(|b| half(u16::from_le_bytes(*b))).collect()
}

/// `rows` × `columns` weights with their axes swapped.
fn turned(at: usize, rows: usize, columns: usize) -> Vec<f32> {
    let w = weights(at, rows * columns);
    let value = |i: usize| w[i % rows * columns + i / rows];
    (0..rows * columns).map(value).collect()
}

/// `out` = `a` × `b`, where `b` has rows of `width` and `a` as many columns as `b` has rows.
fn product(a: &[f32], b: &[f32], width: usize, out: &mut Vec<f32>) {
    let columns = b.len() / width;
    out.clear();
    out.resize(a.len() / columns * width, 0.0);
    for (out, a) in out.chunks_exact_mut(width).zip(a.chunks_exact(columns)) {
        for (factor, b) in a.iter().zip(b.chunks_exact(width)) {
            for (out, b) in out.iter_mut().zip(b) {
                *out += factor * b;
            }
        }
    }
}

struct Block {
    scale_tokens: Vec<f32>,
    scale_values: Vec<f32>,
    /// Weights and one offset per row.
    tokens: [(Vec<f32>, Vec<f32>); 2],
    /// Weights (swapped) and one offset per column.
    values: [(Vec<f32>, Vec<f32>); 2],
}

/// The model, ready to run.
pub(crate) struct ShapeReader {
    points: (Vec<f32>, Vec<f32>),
    embed: (Vec<f32>, Vec<f32>),
    answer: Vec<f32>,
    scale: f32,
    tiny: f32,
    blocks: Vec<Block>,
    output: (Vec<f32>, Vec<f32>),
    // Reused between runs.
    x: Vec<f32>,
    normal: Vec<f32>,
    hidden: Vec<f32>,
    change: Vec<f32>,
}

impl ShapeReader {
    pub fn new() -> Self {
        let block = |p: &Places| Block {
            scale_tokens: weights(p.scale_tokens, WIDTH),
            scale_values: weights(p.scale_values, WIDTH),
            tokens: [
                (
                    weights(p.tokens[0].0, TOKEN_HIDDEN * TOKENS),
                    weights(p.tokens[0].1, TOKEN_HIDDEN),
                ),
                (
                    weights(p.tokens[1].0, TOKENS * TOKEN_HIDDEN),
                    weights(p.tokens[1].1, TOKENS),
                ),
            ],
            values: [
                (
                    turned(p.values[0].0, HIDDEN, WIDTH),
                    weights(p.values[0].1, HIDDEN),
                ),
                (
                    turned(p.values[1].0, WIDTH, HIDDEN),
                    weights(p.values[1].1, WIDTH),
                ),
            ],
        };
        Self {
            points: (
                weights(870_656, (TOKENS - 1) * POINTS.len()),
                weights(900_512, TOKENS - 1),
            ),
            embed: (turned(870_384, WIDTH, 2), weights(900_368, WIDTH)),
            answer: weights(5008, WIDTH),
            scale: weights(3840, 1)[0],
            tiny: weights(3792, 1)[0],
            blocks: BLOCKS.iter().map(block).collect(),
            output: (turned(5280, SHAPES, WIDTH), weights(898_832, SHAPES)),
            x: Vec::new(),
            normal: Vec::new(),
            hidden: Vec::new(),
            change: Vec::new(),
        }
    }

    /// The expression of a face with these landmarks.
    pub fn read(&mut self, landmarks: &[Vec3]) -> Shapes {
        let points = POINTS.map(|i| landmarks[usize::from(i)].truncate());
        let count = points.len() as f32;
        let middle = points.iter().sum::<glam::Vec2>() / count;
        let size = points.iter().map(|p| p.distance(middle)).sum::<f32>() / count;
        let scale = self.scale / size.max(1e-6);
        let places: Vec<f32> = points
            .iter()
            .flat_map(|p| ((*p - middle) * scale).to_array())
            .collect();

        product(&self.points.0, &places, 2, &mut self.hidden);
        offset_rows(&mut self.hidden, 2, &self.points.1);
        product(&self.hidden, &self.embed.0, WIDTH, &mut self.change);
        offset_columns(&mut self.change, &self.embed.1);
        self.x.clear();
        self.x.extend(&self.answer);
        self.x.extend(&self.change);

        for block in &self.blocks {
            normalize(&self.x, &block.scale_tokens, self.tiny, &mut self.normal);
            let [(first, first_offset), (second, second_offset)] = &block.tokens;
            product(first, &self.normal, WIDTH, &mut self.hidden);
            offset_rows(&mut self.hidden, WIDTH, first_offset);
            self.hidden.iter_mut().for_each(|v| *v = v.max(0.0));
            product(second, &self.hidden, WIDTH, &mut self.change);
            offset_rows(&mut self.change, WIDTH, second_offset);
            add(&mut self.x, &self.change);

            normalize(&self.x, &block.scale_values, self.tiny, &mut self.normal);
            let [(first, first_offset), (second, second_offset)] = &block.values;
            product(&self.normal, first, HIDDEN, &mut self.hidden);
            offset_columns(&mut self.hidden, first_offset);
            self.hidden.iter_mut().for_each(|v| *v = v.max(0.0));
            product(&self.hidden, second, WIDTH, &mut self.change);
            offset_columns(&mut self.change, second_offset);
            add(&mut self.x, &self.change);
        }

        product(&self.x[..WIDTH], &self.output.0, SHAPES, &mut self.change);
        offset_columns(&mut self.change, &self.output.1);
        let mut shapes = Shapes::default();
        for (shape, v) in shapes.0.iter_mut().zip(&self.change) {
            *shape = 1.0 / (1.0 + (-v).exp());
        }
        shapes
    }
}

fn add(x: &mut [f32], change: &[f32]) {
    x.iter_mut().zip(change).for_each(|(x, c)| *x += c);
}

fn offset_rows(values: &mut [f32], width: usize, offsets: &[f32]) {
    for (row, offset) in values.chunks_exact_mut(width).zip(offsets) {
        row.iter_mut().for_each(|v| *v += offset);
    }
}

fn offset_columns(values: &mut [f32], offsets: &[f32]) {
    for row in values.chunks_exact_mut(offsets.len()) {
        add(row, offsets);
    }
}

/// Each token with mean 0 and spread 1, times `scale`.
fn normalize(x: &[f32], scale: &[f32], tiny: f32, out: &mut Vec<f32>) {
    out.clear();
    for token in x.as_chunks::<WIDTH>().0 {
        let mean = token.iter().sum::<f32>() / WIDTH as f32;
        let variance = token.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / WIDTH as f32;
        let factor = 1.0 / (variance + tiny).sqrt();
        out.extend(
            token
                .iter()
                .zip(scale)
                .map(|(v, s)| (v - mean) * factor * s),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_the_one_the_places_belong_to() {
        assert_eq!(MODEL.len(), 955_312);
        assert_eq!(&MODEL[4..8], b"TFL3");
        assert_eq!(
            [half(0x3C00), half(0xC000), half(0x3555)],
            [1.0, -2.0, 0.333_251_95]
        );
        let reader = ShapeReader::new();
        // Small numbers of both signs everywhere, as in every trained model.
        for block in &reader.blocks {
            for (w, offsets) in block.tokens.iter().chain(&block.values) {
                let mean = w.iter().sum::<f32>() / w.len() as f32;
                assert!(mean.abs() < 0.05, "{mean}");
                assert!(w.iter().chain(offsets).all(|v| v.abs() < 20.0));
            }
        }
        assert!(reader.scale > 0.0 && reader.tiny > 0.0 && reader.tiny < 0.01);
    }
}
