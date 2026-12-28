// Lit 3D models (avatars). Physically based shading with a small studio computed in the shader
// instead of an environment picture. Output is tone mapped, linear, premultiplied by coverage.

struct View {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    // For vertices that don't move with their part.
    body: mat4x4<f32>,
    // Height of the fade at the bottom, its size, 1 to leave the body out.
    options: vec4<f32>,
};

struct Part {
    model: mat4x4<f32>,
    // Inverse transpose of `model`, for normals.
    normal: mat4x4<f32>,
    // Linear base color, metal.
    color: vec4<f32>,
    // Emitted light, roughness.
    glow: vec4<f32>,
    // Color under worn paint, how much is worn (0-1).
    wear: vec4<f32>,
    // Clear coat, bump strength, bump size, bend.
    surface: vec4<f32>,
    // Drawn look: color in the shadow, and where the shadow's edge is.
    shade: vec4<f32>,
    // Drawn look on, hardness of the edge, opacity, alpha (0 opaque, above 0 the cut, below 0 mixed).
    toon: vec4<f32>,
};

@group(0) @binding(0) var<uniform> view: View;
@group(1) @binding(0) var<uniform> part: Part;
@group(2) @binding(0) var picture: texture_2d<f32>;
@group(2) @binding(1) var picture_sampler: sampler;

// Centroid: at a silhouette the pixel center can lie outside the triangle, where normals are wrong.
struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(perspective, centroid) world: vec3<f32>,
    @location(1) @interpolate(perspective, centroid) normal: vec3<f32>,
    @location(2) @interpolate(perspective, centroid) object: vec3<f32>,
    @location(3) @interpolate(perspective, centroid) uv: vec2<f32>,
    @location(4) @interpolate(perspective, centroid) lag: f32,
};

@vertex
fn vs_main(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) lag: f32,
) -> VsOut {
    let bent = position + vec3<f32>(0.0, part.surface.w * position.x * position.x, 0.0);
    let world = mix(part.model * vec4<f32>(bent, 1.0), view.body * vec4<f32>(bent, 1.0), lag);
    var out: VsOut;
    out.position = view.view_proj * world;
    out.world = world.xyz;
    let turned = mix(part.normal * vec4<f32>(normal, 0.0), view.body * vec4<f32>(normal, 0.0), lag);
    out.normal = turned.xyz;
    out.uv = uv;
    out.lag = lag;
    out.object = position;
    return out;
}

fn hash(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q, q.zyx + 31.32);
    return fract((q.x + q.y) * q.z);
}

fn noise(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let e = vec2<f32>(0.0, 1.0);
    return mix(
        mix(mix(hash(i), hash(i + e.yxx), u.x), mix(hash(i + e.xyx), hash(i + e.yyx), u.x), u.y),
        mix(mix(hash(i + e.xxy), hash(i + e.yxy), u.x), mix(hash(i + e.xyy), hash(i + e.yyy), u.x), u.y),
        u.z,
    );
}

fn layers(p: vec3<f32>) -> f32 {
    return noise(p) * 0.5 + noise(p * 2.03) * 0.25 + noise(p * 4.1) * 0.15 + noise(p * 8.3) * 0.1;
}

// A rectangular studio lamp in direction `d`, seen in direction `r`; `blur` softens its edges.
fn lamp(r: vec3<f32>, d: vec3<f32>, size: vec2<f32>, blur: f32) -> f32 {
    let right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), d));
    let up = cross(d, right);
    let q = vec2<f32>(dot(r, right), dot(r, up)) / max(dot(r, d), 0.05);
    let s = 0.03 + blur;
    let edge = 1.0 - smoothstep(size - s, size + s, abs(q));
    // A blurred lamp spreads the same light over more room.
    let spread = (size.x * size.y) / ((size.x + blur * 0.7) * (size.y + blur * 0.7));
    return edge.x * edge.y * smoothstep(0.0, 0.2, dot(r, d)) * spread;
}

fn studio(r: vec3<f32>, rough: f32) -> vec3<f32> {
    let blur = rough * rough * 1.4 + rough * 0.15;
    let soft = 0.15 + rough;
    // Bright ceiling, darker walls with a horizon, dark floor.
    let sky = mix(vec3<f32>(0.16, 0.17, 0.2), vec3<f32>(0.62, 0.66, 0.74), smoothstep(-soft, 1.0, r.y));
    let base = mix(vec3<f32>(0.07, 0.065, 0.07), sky, smoothstep(-soft, soft * 0.6, r.y + 0.1));
    let key = lamp(r, normalize(vec3<f32>(-0.62, 0.5, 0.62)), vec2<f32>(0.42, 0.5), blur) * 4.2;
    let fill = lamp(r, normalize(vec3<f32>(0.85, 0.12, 0.5)), vec2<f32>(0.18, 0.7), blur) * 2.2;
    let back = lamp(r, normalize(vec3<f32>(0.35, 0.5, -0.8)), vec2<f32>(0.7, 0.35), blur) * 3.2;
    return base + key * vec3<f32>(1.0, 0.96, 0.9) + (fill + back) * vec3<f32>(0.82, 0.9, 1.0);
}

// Light a matte surface facing `n` gets from the studio.
fn matte(n: vec3<f32>) -> vec3<f32> {
    let sky = mix(vec3<f32>(0.2, 0.19, 0.2), vec3<f32>(0.5, 0.53, 0.6), n.y * 0.5 + 0.5);
    let key = max(dot(n, normalize(vec3<f32>(-0.55, 0.55, 0.65))), 0.0) * 0.95;
    let fill = max(dot(n, normalize(vec3<f32>(0.85, 0.1, 0.5))), 0.0) * 0.28;
    let back = max(dot(n, normalize(vec3<f32>(0.3, 0.5, -0.8))), 0.0) * 0.4;
    return sky + key * vec3<f32>(1.0, 0.96, 0.9) + (fill + back) * vec3<f32>(0.82, 0.9, 1.0);
}

// How much of the studio a surface reflects (after Karis' fit for split-sum shading).
fn reflectance(f0: vec3<f32>, rough: f32, nv: f32) -> vec3<f32> {
    let r = rough * vec4<f32>(-1.0, -0.0275, -0.572, 0.022) + vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let a = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y;
    let ab = vec2<f32>(-1.04, 1.04) * a + r.zw;
    return f0 * ab.x + ab.y;
}

// Leaves colors alone up to 0.7, then rolls off so lamps and glow don't clip hard.
fn shoulder(c: vec3<f32>) -> vec3<f32> {
    let over = max(c - 0.7, vec3<f32>(0.0));
    return min(c, vec3<f32>(0.7)) + 0.3 * (1.0 - exp(-over / 0.3 * 0.8));
}

@fragment
fn fs_main(in: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let skin = textureSample(picture, picture_sampler, in.uv);
    let cut = part.toon.w;
    let opacity = skin.a * part.toon.z;
    if ((cut > 0.0 && opacity < cut) || (view.options.z > 0.5 && in.lag > 0.5)) {
        discard;
    }
    let faded = smoothstep(view.options.x - view.options.y, view.options.x, in.object.y);
    let alpha = select(1.0, opacity, cut < 0.0) * faded;

    var n = normalize(select(-in.normal, in.normal, front));
    let v = normalize(view.eye.xyz - in.world);
    if (part.toon.x > 0.5) {
        let soft = max(1.0 - part.toon.y, 0.02);
        let facing = dot(n, normalize(vec3<f32>(-0.35, 0.45, 0.82))) + part.shade.w;
        let lit = mix(part.shade.rgb, part.color.rgb, smoothstep(-soft, soft, facing));
        return vec4<f32>(min(skin.rgb * lit + part.glow.rgb, vec3<f32>(1.0)) * alpha, alpha);
    }
    var color = part.color.rgb * skin.rgb;
    var rough = part.glow.w;
    var metal = part.color.w;

    let bump = part.surface.y;
    if (bump > 0.0) {
        let p = in.object * part.surface.z;
        let e = 0.08;
        let here = layers(p);
        let slope = vec3<f32>(
            layers(p + vec3<f32>(e, 0.0, 0.0)) - here,
            layers(p + vec3<f32>(0.0, e, 0.0)) - here,
            layers(p + vec3<f32>(0.0, 0.0, e)) - here,
        ) / e;
        n = normalize(n - (part.normal * vec4<f32>(slope, 0.0)).xyz / length(part.normal[0].xyz) * bump * 0.12);
        rough = clamp(rough + (here - 0.5) * 0.25, 0.03, 1.0);
    }
    if (part.wear.w > 0.0) {
        let w = smoothstep(0.0, 0.07, layers(in.object * 5.0 + 7.0) - 1.0 + 0.55 * part.wear.w + 0.1);
        color = mix(color, part.wear.rgb, w * 0.85);
        rough = mix(rough, min(rough + 0.25, 1.0), w);
    }

    let nv = clamp(dot(n, v), 0.02, 1.0);
    let r = reflect(-v, n);
    let f0 = mix(vec3<f32>(0.04), color, metal);
    var light = color * (1.0 - metal) * matte(n) + studio(r, rough) * reflectance(f0, rough, nv);
    let coat = part.surface.x;
    if (coat > 0.0) {
        let c = reflectance(vec3<f32>(0.04), 0.04, nv).x * coat;
        light = light * (1.0 - c) + studio(r, 0.04) * c;
    }
    return vec4<f32>(shoulder(light + part.glow.rgb) * alpha, alpha);
}
