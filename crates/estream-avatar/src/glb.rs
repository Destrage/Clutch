//! Reading GLB files from strangers: every offset and count is checked, so a damaged or hostile
//! file is an error and never a crash.

use crate::CharacterError;
use glam::{Mat4, Quat, Vec3};
use serde_json::Value;

/// Files, vertices and triangles past these are refused.
pub(crate) const MAX_FILE: usize = 200 << 20;
const MAX_ITEMS: usize = 3_000_000;

const FLOAT: u64 = 5126;

pub(crate) fn unusable(why: impl Into<String>) -> CharacterError {
    CharacterError::Import(why.into())
}

fn damaged() -> CharacterError {
    unusable("the file is damaged")
}

/// `value[key]` as an index or count.
pub(crate) fn index(value: &Value, key: &str) -> Option<usize> {
    value.get(key)?.as_u64()?.try_into().ok()
}

pub(crate) fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

pub(crate) fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

pub(crate) fn float(value: &Value, key: &str, default: f32) -> f32 {
    let v = value.get(key).and_then(Value::as_f64);
    v.map(|v| v as f32)
        .filter(|v| v.is_finite())
        .unwrap_or(default)
}

/// `value[key]` as numbers; missing ones come from `default`.
pub(crate) fn floats<const N: usize>(value: &Value, key: &str, default: [f32; N]) -> [f32; N] {
    let mut out = default;
    for (o, v) in out.iter_mut().zip(list(value, key)) {
        *o = v
            .as_f64()
            .map(|v| v as f32)
            .filter(|v| v.is_finite())
            .unwrap_or(*o);
    }
    out
}

pub(crate) struct Glb<'a> {
    pub json: Value,
    bin: &'a [u8],
}

/// Values of an accessor: where they start, how far apart they are, and their type.
struct Run<'a> {
    data: &'a [u8],
    stride: usize,
    kind: u64,
    normalized: bool,
}

fn size_of_kind(kind: u64) -> Result<usize, CharacterError> {
    match kind {
        5120 | 5121 => Ok(1),
        5122 | 5123 => Ok(2),
        5125 | FLOAT => Ok(4),
        _ => Err(damaged()),
    }
}

impl Run<'_> {
    fn whole(&self, at: usize) -> Option<u32> {
        let d = self.data.get(at..)?;
        Some(match self.kind {
            5121 => u32::from(*d.first()?),
            5123 => u32::from(u16::from_le_bytes(*d.first_chunk()?)),
            5125 => u32::from_le_bytes(*d.first_chunk()?),
            _ => return None,
        })
    }

    fn number(&self, at: usize) -> Option<f32> {
        let d = self.data.get(at..)?;
        let (v, most) = match self.kind {
            FLOAT => {
                let v = f32::from_le_bytes(*d.first_chunk()?);
                return Some(if v.is_finite() { v } else { 0.0 });
            }
            5120 => (f32::from(*d.first()? as i8), 127.0),
            5121 => (f32::from(*d.first()?), 255.0),
            5122 => (f32::from(i16::from_le_bytes(*d.first_chunk()?)), 32767.0),
            5123 => (f32::from(u16::from_le_bytes(*d.first_chunk()?)), 65535.0),
            _ => (u32::from_le_bytes(*d.first_chunk()?) as f32, 1.0),
        };
        Some(if self.normalized {
            (v / most).max(-1.0)
        } else {
            v
        })
    }
}

impl<'a> Glb<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, CharacterError> {
        if bytes.len() > MAX_FILE {
            return Err(unusable("the file is larger than 200 MB"));
        }
        let word = |at: usize| {
            let four = bytes.get(at..)?.first_chunk()?;
            Some(u32::from_le_bytes(*four))
        };
        if !bytes.starts_with(b"glTF") {
            return Err(unusable("it isn't a VRM or GLB file"));
        }
        if word(4) != Some(2) {
            return Err(unusable("it uses an old GLB version"));
        }
        let (mut json, mut bin): (Option<&[u8]>, &[u8]) = (None, &[]);
        let mut at = 12usize;
        while let (Some(length), Some(kind)) = (word(at), word(at + 4)) {
            let end = (at + 8).checked_add(length as usize).ok_or_else(damaged)?;
            let chunk = bytes.get(at + 8..end).ok_or_else(damaged)?;
            match kind {
                0x4E4F_534A if json.is_none() => json = Some(chunk),
                0x004E_4942 if bin.is_empty() => bin = chunk,
                _ => {}
            }
            at = end.next_multiple_of(4);
        }
        let json: Value =
            serde_json::from_slice(json.ok_or_else(damaged)?).map_err(|_| damaged())?;
        // Packed geometry or pictures this reader can't unpack.
        for name in list(&json, "extensionsRequired")
            .iter()
            .filter_map(Value::as_str)
        {
            if name.contains("draco") || name.contains("meshopt") {
                return Err(unusable(
                    "its shapes are compressed. Export it again without compression",
                ));
            }
        }
        Ok(Self { json, bin })
    }

    /// The extension `name` of `value`.
    pub fn extension<'v>(value: &'v Value, name: &str) -> Option<&'v Value> {
        value.get("extensions")?.get(name)
    }

    pub fn view(&self, i: usize) -> Result<(&'a [u8], usize), CharacterError> {
        let view = list(&self.json, "bufferViews").get(i).ok_or_else(damaged)?;
        if index(view, "buffer") != Some(0) {
            return Err(unusable("parts of it are in other files"));
        }
        let start = index(view, "byteOffset").unwrap_or(0);
        let length = index(view, "byteLength").ok_or_else(damaged)?;
        let end = start.checked_add(length).ok_or_else(damaged)?;
        let data = self.bin.get(start..end).ok_or_else(damaged)?;
        Ok((data, index(view, "byteStride").unwrap_or(0)))
    }

    /// Runs over the accessor `i` with `n` numbers per item. `None`: all zero.
    fn run(
        &self,
        source: &Value,
        n: usize,
        count: usize,
    ) -> Result<Option<Run<'a>>, CharacterError> {
        let Some(view) = index(source, "bufferView") else {
            return Ok(None);
        };
        let kind = source
            .get("componentType")
            .and_then(Value::as_u64)
            .ok_or_else(damaged)?;
        let item = size_of_kind(kind)? * n;
        let (data, stride) = self.view(view)?;
        let data = data
            .get(index(source, "byteOffset").unwrap_or(0)..)
            .ok_or_else(damaged)?;
        let stride = if stride == 0 { item } else { stride };
        let needed = stride
            .checked_mul(count.saturating_sub(1))
            .and_then(|b| b.checked_add(item))
            .ok_or_else(damaged)?;
        if count > 0 && data.len() < needed {
            return Err(damaged());
        }
        Ok(Some(Run {
            data,
            stride,
            kind,
            normalized: source.get("normalized") == Some(&Value::Bool(true)),
        }))
    }

    fn accessor(&self, i: usize, n: usize) -> Result<(&Value, usize), CharacterError> {
        let source = list(&self.json, "accessors").get(i).ok_or_else(damaged)?;
        let count = index(source, "count").ok_or_else(damaged)?;
        let kind = match n {
            1 => "SCALAR",
            2 => "VEC2",
            3 => "VEC3",
            4 => "VEC4",
            _ => "MAT4",
        };
        if text(source, "type") != kind {
            return Err(damaged());
        }
        if count > MAX_ITEMS {
            return Err(unusable("it has too many points"));
        }
        Ok((source, count))
    }

    /// The accessor `i` as `N` numbers per item.
    pub fn numbers<const N: usize>(&self, i: usize) -> Result<Vec<[f32; N]>, CharacterError> {
        let (source, count) = self.accessor(i, N)?;
        let mut out = vec![[0.0; N]; count];
        let fill = |run: &Run<'_>, item: usize, to: &mut [f32; N]| -> Option<()> {
            let step = size_of_kind(run.kind).ok()?;
            for (k, v) in to.iter_mut().enumerate() {
                *v = run.number(item * run.stride + k * step)?;
            }
            Some(())
        };
        if let Some(run) = self.run(source, N, count)? {
            for (item, to) in out.iter_mut().enumerate() {
                fill(&run, item, to).ok_or_else(damaged)?;
            }
        }
        // Sparse: only some items differ (common for face shapes).
        if let Some(sparse) = source.get("sparse") {
            let few = index(sparse, "count").ok_or_else(damaged)?;
            if few > count {
                return Err(damaged());
            }
            let which = self
                .run(sparse.get("indices").ok_or_else(damaged)?, 1, few)?
                .ok_or_else(damaged)?;
            let mut values = sparse.get("values").ok_or_else(damaged)?.clone();
            values["componentType"] = source["componentType"].clone();
            values["normalized"] = source.get("normalized").cloned().unwrap_or_default();
            let values = self.run(&values, N, few)?.ok_or_else(damaged)?;
            for k in 0..few {
                let item = which.whole(k * which.stride).ok_or_else(damaged)?;
                let to = out.get_mut(item as usize).ok_or_else(damaged)?;
                fill(&values, k, to).ok_or_else(damaged)?;
            }
        }
        Ok(out)
    }

    /// The accessor `i` as `N` whole numbers per item (indices, joints).
    pub fn wholes<const N: usize>(&self, i: usize) -> Result<Vec<[u32; N]>, CharacterError> {
        let (source, count) = self.accessor(i, N)?;
        let Some(run) = self.run(source, N, count)? else {
            return Ok(vec![[0; N]; count]);
        };
        let step = size_of_kind(run.kind)?;
        (0..count)
            .map(|item| {
                let mut out = [0; N];
                for (k, v) in out.iter_mut().enumerate() {
                    *v = run
                        .whole(item * run.stride + k * step)
                        .ok_or_else(damaged)?;
                }
                Ok(out)
            })
            .collect()
    }

    /// Each node's parent.
    pub fn parents(&self) -> Vec<Option<usize>> {
        let nodes = list(&self.json, "nodes");
        let mut parents = vec![None; nodes.len()];
        for (i, node) in nodes.iter().enumerate() {
            for child in list(node, "children").iter().filter_map(Value::as_u64) {
                if let Some(p) = parents.get_mut(child as usize)
                    && child as usize != i
                {
                    *p = Some(i);
                }
            }
        }
        parents
    }

    /// Each node's place in the whole model.
    pub fn places(&self, parents: &[Option<usize>]) -> Vec<Mat4> {
        let nodes = list(&self.json, "nodes");
        let local: Vec<Mat4> = nodes
            .iter()
            .map(|node| {
                if node.get("matrix").is_some() {
                    let m = floats(node, "matrix", Mat4::IDENTITY.to_cols_array());
                    return Mat4::from_cols_array(&m);
                }
                let q = Quat::from_array(floats(node, "rotation", [0.0, 0.0, 0.0, 1.0]));
                Mat4::from_scale_rotation_translation(
                    Vec3::from(floats(node, "scale", [1.0; 3])),
                    if q.length_squared() > 1e-6 {
                        q.normalize()
                    } else {
                        Quat::IDENTITY
                    },
                    Vec3::from(floats(node, "translation", [0.0; 3])),
                )
            })
            .collect();
        (0..nodes.len())
            .map(|i| {
                line(parents, i).fold(Mat4::IDENTITY, |m, n| local.get(n).map_or(m, |l| *l * m))
            })
            .collect()
    }
}

/// `node`, its parent, and so on. Ends also when a damaged file goes round in circles.
pub(crate) fn line(parents: &[Option<usize>], node: usize) -> impl Iterator<Item = usize> {
    std::iter::successors(Some(node), |n| parents.get(*n).copied().flatten()).take(256)
}
