// Converts the linear-light canvas into output formats:
//  - fs_srgb: same-size copy into an *Srgb target (hardware does the encode)
//  - fs_y / fs_uv: BT.709 limited-range NV12 planes (Y full size, interleaved UV half size)
//  - fs_y_srgb: the Y plane and the preview at once

@group(0) @binding(0) var canvas: texture_2d<f32>;

// How to read the input: the canvas as it is (`straight` = 0), or one source frame drawn over
// the canvas background, as the compositor would (`straight` = 1: straight alpha, single-source
// pass-through).
struct Input {
    background: vec4<f32>,
    straight: f32,
};
@group(0) @binding(1) var<uniform> input: Input;

fn load(p: vec2<i32>) -> vec4<f32> {
    let c = textureLoad(canvas, p, 0);
    if (input.straight == 0.0) {
        return c;
    }
    let a = clamp(c.a, 0.0, 1.0);
    return vec4<f32>(c.rgb * a + input.background.rgb * (1.0 - a), a + input.background.a * (1.0 - a));
}

@vertex
fn vs_fullscreen(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

// Premultiplied canvas composited over black, then sRGB-encoded.
fn encoded(p: vec2<i32>) -> vec3<f32> {
    let c = load(p);
    return linear_to_srgb(clamp(c.rgb, vec3<f32>(0.0), vec3<f32>(1.0)));
}

const KR: f32 = 0.2126;
const KB: f32 = 0.0722;

fn luma(rgb: vec3<f32>) -> f32 {
    return KR * rgb.r + (1.0 - KR - KB) * rgb.g + KB * rgb.b;
}

@fragment
fn fs_srgb(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    return load(vec2<i32>(pos.xy));
}

@fragment
fn fs_y(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let y = luma(encoded(vec2<i32>(pos.xy)));
    return vec4<f32>((16.0 + 219.0 * y) / 255.0, 0.0, 0.0, 1.0);
}

@fragment
fn fs_uv(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let base = vec2<i32>(pos.xy) * 2;
    let rgb = (encoded(base) + encoded(base + vec2<i32>(1, 0))
             + encoded(base + vec2<i32>(0, 1)) + encoded(base + vec2<i32>(1, 1))) * 0.25;
    let y = luma(rgb);
    let cb = (rgb.b - y) / (2.0 * (1.0 - KB));
    let cr = (rgb.r - y) / (2.0 * (1.0 - KR));
    return vec4<f32>((128.0 + 224.0 * cb) / 255.0, (128.0 + 224.0 * cr) / 255.0, 0.0, 1.0);
}

// Scaled NV12 (outputs smaller than the canvas): each output pixel is the area average, in
// linear light, of the canvas pixels it covers. `ratio` is canvas size / output Y size.
struct Scale {
    ratio: vec2<f32>,
};
@group(1) @binding(0) var<uniform> scale: Scale;

fn area(lo: vec2<f32>, hi: vec2<f32>) -> vec3<f32> {
    let size = vec2<i32>(textureDimensions(canvas));
    let x0 = max(i32(floor(lo.x)), 0);
    let y0 = max(i32(floor(lo.y)), 0);
    // At most 16 taps per axis (a 4K canvas into 480p needs 10 for chroma).
    let x1 = min(min(i32(ceil(hi.x)), size.x), x0 + 16);
    let y1 = min(min(i32(ceil(hi.y)), size.y), y0 + 16);
    var sum = vec3<f32>(0.0);
    var total = 0.0;
    for (var y = y0; y < y1; y++) {
        let wy = min(hi.y, f32(y + 1)) - max(lo.y, f32(y));
        for (var x = x0; x < x1; x++) {
            let wx = min(hi.x, f32(x + 1)) - max(lo.x, f32(x));
            let c = load(vec2<i32>(x, y)).rgb;
            sum += clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)) * (wx * wy);
            total += wx * wy;
        }
    }
    return linear_to_srgb(sum / max(total, 1e-6));
}

@fragment
fn fs_y_scaled(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = floor(pos.xy);
    let y = luma(area(p * scale.ratio, (p + 1.0) * scale.ratio));
    return vec4<f32>((16.0 + 219.0 * y) / 255.0, 0.0, 0.0, 1.0);
}

@fragment
fn fs_uv_scaled(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = floor(pos.xy) * 2.0;
    let rgb = area(p * scale.ratio, (p + 2.0) * scale.ratio);
    let y = luma(rgb);
    let cb = (rgb.b - y) / (2.0 * (1.0 - KB));
    let cr = (rgb.r - y) / (2.0 * (1.0 - KR));
    return vec4<f32>((128.0 + 224.0 * cb) / 255.0, (128.0 + 224.0 * cr) / 255.0, 0.0, 1.0);
}

// Y plane and same-size preview in one pass: one read of the canvas instead of two. The
// same math as fs_y and fs_srgb, so the result is identical.
struct YAndPreview {
    @location(0) y: vec4<f32>,
    @location(1) preview: vec4<f32>,
};

@fragment
fn fs_y_srgb(@builtin(position) pos: vec4<f32>) -> YAndPreview {
    let c = load(vec2<i32>(pos.xy));
    let y = luma(linear_to_srgb(clamp(c.rgb, vec3<f32>(0.0), vec3<f32>(1.0))));
    var out: YAndPreview;
    out.y = vec4<f32>((16.0 + 219.0 * y) / 255.0, 0.0, 0.0, 1.0);
    out.preview = c;
    return out;
}
