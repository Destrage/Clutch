// Puts a rendered model (premultiplied, linear) over an optional background. Straight alpha out.

struct Place {
    // Where the model's picture goes: x, y, width, height (0-1 of the output).
    rect: vec4<f32>,
};

@group(0) @binding(0) var<uniform> place: Place;
@group(0) @binding(1) var model_tex: texture_2d<f32>;
@group(0) @binding(2) var model_sampler: sampler;
@group(1) @binding(0) var back_tex: texture_2d<f32>;
@group(1) @binding(1) var back_sampler: sampler;

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VsOut {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var out: VsOut;
    out.position = vec4<f32>(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0);
    out.uv = p;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let q = (in.uv - place.rect.xy) / place.rect.zw;
    let back = textureSampleLevel(back_tex, back_sampler, in.uv, 0.0);
    let sampled = textureSampleLevel(model_tex, model_sampler, q, 0.0);
    let inside = all(q >= vec2<f32>(0.0)) && all(q <= vec2<f32>(1.0));
    let m = select(vec4<f32>(0.0), sampled, inside);
    let under = back.a * (1.0 - m.a);
    let a = m.a + under;
    return vec4<f32>((m.rgb + back.rgb * under) / max(a, 1e-4), a);
}
