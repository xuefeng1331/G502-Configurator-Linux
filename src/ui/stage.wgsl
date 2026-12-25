
// The mouse on its floor, one pixel at a time: its shadow, its lights, and the parts that answer to the hand.

struct Values {
    /// The window's width and height, seconds.
    win: vec4f,
    /// Where the picture is and how big, how much of it is there.
    cam: vec4f,
    /// The floor: left, top, right and bottom, in the window's points.
    slab: vec4f,
    /// The pointer in the picture's pixels, how near it is, how busy the cable is.
    hand: vec4f,
    /// Where the shadow falls. Whether each light shows every colour side by side.
    sun: vec4f,
    accent: vec4f,
    lamp: array<vec4f, 2>,
    /// The lights before the profile changed.
    was: array<vec4f, 2>,
    /// Seconds since it was saved, the profile changed, the DPI changed, a button got its action.
    age: vec4f,
    /// Where that button is.
    spot: vec4f,
    /// For each part: how far it's moved and lifted, how much of the highlight's colour it has; its box;
    /// how lit it is, how fresh in place, which side of it is meant.
    part: array<array<vec4f, 3>, 9>,
}
@group(0) @binding(0) var<uniform> v: Values;

const CUT = 150.0;
const TAN = 0.554;

/// How much of a part is around a point: a blurred edge for its shadow.
fn blurred(q: vec2f, part: i32, d: f32) -> f32 {
    var c = 0.0;
    // Points of a sunflower: evenly spread, never in rows.
    for (var n = 0; n < 20; n++) {
        let a = f32(n) * 2.39996;
        c += cover(q + vec2f(cos(a), sin(a)) * d * sqrt((f32(n) + 0.5) / 20.0), part);
    }
    return c / 20.0;
}

/// How far along the light that runs over the mouse when the profile changes.
fn slant(q: vec2f) -> f32 { return q.x + q.y * 0.55; }

/// A light's colour now, and in w its strength.
fn lamp(z: i32, q: vec2f) -> vec4f {
    let at = array<f32, 2>(949.0, 983.0)[z];
    let passed = (mix(-150.0, 1750.0, v.age.y / 0.55) - at) / 3450.0;
    var c = mix(v.was[z], v.lamp[z], smoothstep(-0.01, 0.01, passed));
    // It flares up as the light passes.
    c.a *= 1.0 + 1.3 * step(0.0, passed) * exp(-max(passed, 0.0) / 0.12);
    let hue = (q.x - array<f32, 2>(850.0, 795.0)[z]) / 105.0;
    let all_ = clamp(abs(fract(hue + vec3f(0.0, 0.6667, 0.3333)) * 6.0 - 3.0) - 1.0, vec3f(0.0), vec3f(1.0)) * 0.85 + 0.15;
    return vec4f(mix(c.rgb, all_, v.sun[z + 2]), c.a);
}

@fragment
fn light(s: Spot) -> @location(0) vec4f {
    let at = s.uv * v.win.xy;
    let q = (at - v.cam.xy) / v.cam.z;
    let accent = v.accent.rgb;
    let p = photo(q);
    let m = marks(q);
    let around_ = glow(q);
    let logo = lamp(0, q);
    let dpi = lamp(1, q);

    // The floor has two corners cut off. Nothing falls beside it.
    let a = at - v.slab.xy;
    let b = v.slab.zw - at;
    let edge = min(min(min(a.x, a.y), min(b.x, b.y)), min(a.x + a.y * TAN - CUT, b.x + b.y * TAN - CUT) * 0.87);
    let on = clamp(edge + 0.5, 0.0, 1.0);

    // The shadow: dark where the mouse stands, longer and softer away from the light.
    var dark = glow(q - vec2f(3.0, 13.0)).a * 0.90;
    for (var n = 1; n <= 24; n++) {
        let f = f32(n) / 24.0;
        let g = glow(q - v.sun.xy * f);
        dark = max(dark, mix(g.a, g.b, sqrt(f)) * (0.90 - 0.38 * f));
    }
    dark *= on;

    // Light on the floor: from the mouse's own lights, and from the pointer.
    let mid = (q - vec2f(660.0, 390.0)) / vec2f(640.0, 330.0);
    let pool = exp(-dot(mid, mid) * 1.5);
    let far = distance(q, v.hand.xy);
    var c = (logo.rgb * logo.a + dpi.rgb * dpi.a * 0.6) * pool * 0.10;
    c += vec3f(bell(far / 460.0) * 0.075 * v.hand.z);
    // A new DPI runs over it as a ring.
    let flat_ = (q - vec2f(690.0, 470.0)) * vec2f(1.0, 2.1);
    c += mix(dpi.rgb, vec3f(1.0), 0.25) * bell((length(flat_) - 260.0 - v.age.z * 1700.0) / 44.0) * 0.55 * exp(-v.age.z * 4.5);
    c *= on * (1.0 - 0.85 * dark);
    var solid = dark;

    // The mouse. Light from the pointer brings out its edges.
    let grey = dot(p.rgb, vec3f(0.3, 0.59, 0.11));
    let lines = m.g * p.a;
    let sheen = bell(far / 340.0) * v.hand.z;
    var hole = 0.0;
    let ids = near(q);
    for (var n = 0; n < 4; n++) {
        let id = i32(ids[n].x) - 1;
        if id >= 0 { hole += ids[n].y * clamp(v.part[id][0].z, 0.0, 1.0); }
    }
    var skin = p.rgb * (1.0 + 0.95 * sheen) + vec3f(lines * 0.07 * sheen);
    skin *= 1.0 - 0.93 * hole;
    let from_plug = distance(q * vec2f(1.0, 1.25), PLUG * vec2f(1.0, 1.25));
    let late = v.age.w - 0.2;
    let wave = bell((from_plug - v.age.x * 1900.0) / 120.0) * exp(-v.age.x * 1.7)
        + bell((distance(q, v.spot.xy) - late * 1700.0) / 90.0) * exp(-late * 3.2) * step(0.0, late);
    skin += accent * (lines * 1.5 + grey * 0.9) * wave;
    let front = mix(-150.0, 1750.0, v.age.y / 0.55);
    let streak = bell((slant(q) - front) / 95.0) * p.a;
    skin += (p.rgb * 2.4 + lines * 0.32) * streak;
    c = c * (1.0 - p.a) + skin;
    solid = solid * (1.0 - p.a) + p.a;

    // The parts that stand out, big ones first.
    let order = array<i32, 9>(0, 1, 3, 4, 5, 6, 7, 8, 2);
    for (var n = 0; n < 9; n++) {
        let i = order[n];
        let part = v.part[i][0];
        let mood = v.part[i][2];
        if abs(part.z) + part.w + mood.x + mood.y < 0.004 { continue; }
        let box = v.part[i][1];
        let o = (box.xy + box.zw) * 0.5;
        let r = (q - o - part.xy) / (1.0 + 0.035 * part.z) + o;
        if any(r < box.xy - 40.0) || any(r > box.zw + 50.0) { continue; }
        // Its shadow on what's under it.
        let up = max(part.z, 0.0);
        if up > 0.01 {
            let under = blurred(r - vec2f(6.0, 15.0) * up, i, 4.0 + 10.0 * up) * min(up * 1.6, 1.0) * 0.62;
            c *= 1.0 - under;
            solid += under * on * (1.0 - solid);
        }
        let face = photo(r);
        let k = shape(r, i) * face.a;
        if k <= 0.0 { continue; }
        let g = dot(face.rgb, vec3f(0.3, 0.59, 0.11));
        let l = max(marks(r).g, clamp(4.0 * k * (1.0 - k), 0.0, 1.0));
        // Of the wheel, only the side it's tilted to.
        let half_ = clamp(0.5 + dot(r - o, vec2f(0.0175, 0.0078)) * mood.z, 1.0 - abs(mood.z), 1.0);
        var f = face.rgb * (1.0 + 0.5 * mood.x * half_ + 0.12 * part.z + 0.95 * sheen) + 0.055 * mood.x * half_;
        f += mix(accent, vec3f(1.0), 0.45) * l * 0.42 * mood.x * half_;
        f = mix(f, accent * min(0.3 + 3.1 * g + 0.4 * sheen * g, 1.15), part.w * half_);
        f += (p.rgb * 1.5 + l * 0.32) * streak * (1.0 - part.w);
        f += mix(accent, vec3f(1.0), 0.5) * mood.y * (0.12 + 1.1 * g + 1.0 * l);
        c = mix(c, f, k);
        solid = mix(solid, 1.0, k);
    }

    // Its own lights. After a new DPI the three bars fill again from below.
    let bar = (292.0 - q.y) / 82.0;
    let filled = v.age.z / 0.38 * 1.5 - 0.15;
    let bars = 1.0 - smoothstep(filled - 0.08, filled + 0.08, bar);
    let head = bell((bar - filled) / 0.16);
    let seen = max(on, p.a);
    c = mix(c, mix(logo.rgb, vec3f(1.0), 0.12), m.b * p.a * min(logo.a, 1.0)) + logo.rgb * logo.a * around_.r * 0.40 * seen;
    c = mix(c, mix(dpi.rgb, vec3f(1.0), 0.12 + 0.8 * head), m.a * p.a * min(dpi.a, 1.0) * max(bars, head)) + dpi.rgb * dpi.a * around_.g * (0.40 * bars + 0.7 * head) * seen;

    // While it saves, sparks run up the cable.
    let off = (q.y - cable(q.x)) * 0.88;
    for (var n = 0; n < 2; n++) {
        let x = mix(0.0, PLUG.x, fract(v.win.z * 1.5 + f32(n) * 0.5));
        let d = x - q.x;
        let there = smoothstep(10.0, 90.0, q.x) * v.hand.w;
        let tail = exp(-max(d, 0.0) / 70.0) * step(q.x, x + 3.0) * (1.0 - smoothstep(PLUG.x - 6.0, PLUG.x + 6.0, q.x));
        let spark = accent * tail * (bell(off / 2.4) + bell(off / 12.0) * 0.3) + mix(accent, vec3f(1.0), 0.6) * bell(length(vec2f(d, off)) / 5.0);
        c += spark * there;
        solid = max(solid, tail * bell(off / 2.4) * there);
    }

    let grain = fract(sin(dot(s.at.xy, vec2f(12.9898, 78.233))) * 43758.5453) - 0.5;
    c += grain / 255.0 * on;
    return vec4f(clamp(c, vec3f(0.0), vec3f(1.0)), clamp(solid, 0.0, 1.0)) * v.cam.w;
}
