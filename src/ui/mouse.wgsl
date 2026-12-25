// What both shaders know about the mouse's picture. SIZE, AIR and SOFT come from gpu.rs.

@group(0) @binding(1) var smooth_: sampler;
@group(0) @binding(2) var body: texture_2d<f32>;
@group(0) @binding(3) var map: texture_2d<f32>;
@group(0) @binding(4) var soft: texture_2d<f32>;

/// Where the cable meets the mouse.
const PLUG = vec2f(262.0, 536.0);

struct Spot { @builtin(position) at: vec4f, @location(0) uv: vec2f }

@vertex
fn corners(@builtin(vertex_index) i: u32) -> Spot {
    let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return Spot(vec4f(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0), p);
}

fn inside(q: vec2f) -> f32 {
    return f32(all(q > vec2f(0.0)) && all(q < SIZE));
}
fn photo(q: vec2f) -> vec4f { return textureSampleLevel(body, smooth_, q / SIZE, 0.0) * inside(q); }
fn marks(q: vec2f) -> vec4f { return textureSampleLevel(map, smooth_, q / SIZE, 0.0) * inside(q); }
fn glow(q: vec2f) -> vec4f { return textureSampleLevel(soft, smooth_, (q + AIR) / SOFT, 0.0); }

/// How much of this pixel each of the four around it belongs to a part, blended by hand: numbers of parts can't be mixed.
fn near(q: vec2f) -> array<vec2f, 4> {
    let p = q - 0.5;
    let i = vec2i(floor(p));
    let f = fract(p);
    let w = vec4f((1.0 - f.x) * (1.0 - f.y), f.x * (1.0 - f.y), (1.0 - f.x) * f.y, f.x * f.y);
    var all_: array<vec2f, 4>;
    for (var n = 0; n < 4; n++) {
        let id = round(textureLoad(map, i + vec2i(n & 1, n >> 1u), 0).r * 255.0);
        all_[n] = vec2f(id, w[n]);
    }
    return all_;
}
fn cover(q: vec2f, part: i32) -> f32 {
    var c = 0.0;
    let all_ = near(q);
    for (var n = 0; n < 4; n++) { c += f32(i32(all_[n].x) == part + 1) * all_[n].y; }
    return c;
}

/// The same with a soft edge, wide enough to draw a line on.
fn shape(q: vec2f, part: i32) -> f32 {
    let d = 0.9;
    return (cover(q + vec2f(d, 0.3), part) + cover(q + vec2f(-0.3, d), part) + cover(q + vec2f(-d, -0.3), part) + cover(q + vec2f(0.3, -d), part)) * 0.25;
}

fn bell(x: f32) -> f32 { return exp(-x * x); }

/// The cable's middle, going on past the picture's edge.
fn cable(x: f32) -> f32 {
    return 637.0 - (x - 25.0) * 0.52 + (x - 25.0) * (x - 25.0) * 0.00035;
}
