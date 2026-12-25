// The loading screen, one pixel at a time. SIZE, AIR and SOFT come from intro.rs.

struct Values {
    /// The window's width and height, seconds, how much is read.
    win: vec4f,
    /// Where the picture is and how big, how solid the whole screen is.
    cam: vec4f,
    /// Seconds since everything was read, how far the first light has come.
    end: vec4f,
    accent: vec4f,
    room: vec4f,
    steel: vec4f,
    logo: vec4f,
    dpi: vec4f,
    /// For each part: how far off it is, how loose, how fresh in place; then its box.
    part: array<array<vec4f, 2>, 9>,
}
@group(0) @binding(0) var<uniform> v: Values;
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

/// Light running away from the plug, over whatever it meets.
fn wave(q: vec2f) -> f32 {
    let d = distance(q * vec2f(1.0, 1.25), PLUG * vec2f(1.0, 1.25));
    let t = v.win.z;
    let w = fract(d / 520.0 - t * 1.5);
    return pow(w, 7.0) * smoothstep(0.0, 1.0, (t - 0.35) * 1700.0 - d) * exp(-d / 1100.0);
}

/// The cable's middle, going on past the picture's edge.
fn cable(x: f32) -> f32 {
    return 637.0 - (x - 25.0) * 0.52 + (x - 25.0) * (x - 25.0) * 0.00035;
}

@fragment
fn light(s: Spot) -> @location(0) vec4f {
    let t = v.win.z;
    let read = v.win.w;
    let end = v.end.x;
    let accent = v.accent.rgb;
    let q = (s.uv * v.win.xy - v.cam.xy) / v.cam.z;
    let mid = (q - vec2f(610.0, 330.0)) / vec2f(760.0, 480.0);

    // A tube that catches: on, off, on, off, on.
    var on = step(0.02, end) * (1.0 - step(0.07, end)) + step(0.13, end) * (1.0 - step(0.17, end)) * 0.6 + smoothstep(0.21, 0.27, end);
    let bloom = on + 1.6 * exp(-max(end - 0.24, 0.0) / 0.16) * step(0.21, end);
    let house = smoothstep(0.24, 0.75, end);

    // The room: dark, a pool of light under the mouse, brighter with every part.
    let pool = exp(-dot(mid, mid) * 2.4);
    var c = v.room.rgb * (0.30 + 0.25 * pool);
    c += mix(accent, vec3f(1.0), 0.5) * pool * (0.045 + 0.085 * read);
    let down = s.uv.y;
    c = mix(c, v.steel.rgb * (1.12 - 0.5 * down) * (0.55 + 0.55 * pool), house);
    let around_ = glow(q);
    c *= 1.0 - (0.35 + 0.35 * read) * glow(q - vec2f(0.0, 34.0)).b;

    // When the lights come on, a ring of them runs over the floor.
    let floor_ = (q - vec2f(690.0, 470.0)) * vec2f(1.0, 2.1);
    let ring = length(floor_) - max(end - 0.22, 0.0) * 2300.0;
    c += v.logo.rgb * v.logo.a * bell(ring / 46.0) * 0.55 * exp(-max(end - 0.22, 0.0) * 5.0) * step(0.22, end);
    c += (v.logo.rgb * v.logo.a + v.dpi.rgb * v.dpi.a) * pool * 0.10 * on;

    // The mouse: lines of light, and behind them the real thing as far as it's read.
    let p = photo(q);
    let m = marks(q);
    let away = distance(q * vec2f(1.0, 1.25), PLUG * vec2f(1.0, 1.25)) / 1050.0;
    let front = read * 1.25 - 0.12;
    let real = smoothstep(0.0, 0.16, front - away);
    let rim = bell((front - away - 0.02) / 0.05) * step(0.001, read) * (1.0 - smoothstep(0.0, 0.3, end));
    let run = wave(q) * (1.0 - smoothstep(0.0, 0.25, end));
    var hit = 0.0;
    var hole = 0.0;
    let ids = near(q);
    for (var n = 0; n < 4; n++) {
        let id = i32(ids[n].x) - 1;
        if id >= 0 {
            hole += ids[n].y * smoothstep(0.0, 0.05, v.part[id][0].z);
            hit += ids[n].y * v.part[id][0].w;
        }
    }
    let grey = dot(p.rgb, vec3f(0.3, 0.59, 0.11));
    let lines = m.g * p.a;
    var skin = p.rgb * mix(0.10, 1.0, real) * (1.0 + 1.2 * rim);
    skin = mix(skin, v.room.rgb * 0.35 * p.a, hole * 0.88);
    skin += accent * lines * ((0.42 + 1.5 * run) * (1.0 - real) + 0.35 * run * real + 1.5 * rim) * (1.0 - 0.65 * hole);
    skin += accent * hit * (0.10 * p.a + 1.6 * lines + 1.4 * grey);
    c = c * (1.0 - p.a) + skin;

    // The loose parts, each where it hangs, nearer and so a little bigger.
    let order = array<i32, 9>(0, 1, 3, 4, 5, 6, 7, 8, 2);
    for (var n = 0; n < 9; n++) {
        let i = order[n];
        let part = v.part[i][0];
        if part.z <= 0.0 { continue; }
        let box = v.part[i][1];
        let o = (box.xy + box.zw) * 0.5;
        let r = (q - o - part.xy) / (1.0 + 0.10 * part.z) + o;
        if any(r < box.xy - 2.0) || any(r > box.zw + 2.0) { continue; }
        let face = photo(r);
        let k = shape(r, i) * face.a;
        if k <= 0.0 { continue; }
        let l = marks(r).g;
        let solid = smoothstep(1.0, 0.25, part.z);
        let edge = clamp(4.0 * k * (1.0 - k), 0.0, 1.0);
        let w = wave(q);
        var f = face.rgb * mix(0.35, 1.25, solid) + accent * (0.045 + 0.09 * w);
        f += accent * max(l, edge) * mix(0.80 + 1.4 * w, 0.8, solid);
        c = mix(c, f, k * mix(0.80, 1.0, solid));
    }

    // A streak of light over the finished mouse.
    let slant = q.x + q.y * 0.55;
    let streak = bell((slant - mix(-200.0, 1900.0, smoothstep(0.26, 0.80, end))) / 90.0) * step(0.26, end);
    c += (p.rgb * 2.2 + lines * 0.28) * streak * p.a;

    // Its own lights.
    c = mix(c, v.logo.rgb, m.b * p.a * min(on, 1.0) * v.logo.a) + v.logo.rgb * v.logo.a * around_.r * bloom * 0.55;
    c = mix(c, v.dpi.rgb, m.a * p.a * min(on, 1.0) * v.dpi.a) + v.dpi.rgb * v.dpi.a * around_.g * bloom * 0.55;

    // Sparks up the cable. They come from outside and end in the mouse.
    let calm = 1.0 - smoothstep(0.0, 0.15, end);
    let off = (q.y - cable(q.x)) * 0.88;
    let far = -v.cam.x / v.cam.z - 60.0;
    for (var n = 0; n < 3; n++) {
        let x = mix(far, PLUG.x, fract(t * 1.15 + f32(n) / 3.0));
        if t * 1.15 + f32(n) / 3.0 < 1.0 && n > 0 { continue; }
        let d = x - q.x;
        let tail = exp(-max(d, 0.0) / 95.0) * step(q.x, x + 3.0) * smoothstep(PLUG.x + 6.0, PLUG.x - 6.0, q.x);
        c += accent * tail * (bell(off / 2.2) * 0.95 + bell(off / 11.0) * 0.22) * calm;
        c += mix(accent, vec3f(1.0), 0.6) * bell(length(vec2f(d, off)) / 5.0) * calm;
    }

    // Finer than the screen can show, so the dark has no steps in it.
    let grain = fract(sin(dot(s.at.xy, vec2f(12.9898, 78.233))) * 43758.5453) - 0.5;
    c += grain / 255.0;
    return vec4f(clamp(c, vec3f(0.0), vec3f(1.0)), 1.0) * v.cam.w;
}
