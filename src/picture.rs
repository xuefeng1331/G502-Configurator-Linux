//! The mouse's picture: which button is at a point, each button lit up, and its two lights in any colour.
//! Everything is in the picture's own pixels.

use std::cell::{OnceCell, RefCell};
use std::sync::{Arc, LazyLock};

use iced::widget::image::Handle;
use iced::{Point, Rectangle};

use crate::model::rgb_of;

pub const SIZE: (usize, usize) = (1180, 660);
/// Around the logo and the DPI lights, with room for their glow.
const LAMPS: [(usize, usize, usize, usize); 2] = [(850, 45, 105, 83), (795, 210, 100, 82)];
const HALO: usize = 40;

static SHAPES: LazyLock<Vec<Vec<Point>>> = LazyLock::new(|| {
    let raw: std::collections::HashMap<String, Vec<[f32; 2]>> = serde_json::from_str(include_str!("../assets/mouse/buttons.json")).expect("buttons.json is built in");
    (0..11).map(|b| raw[&b.to_string()].iter().map(|p| Point::new(p[0], p[1])).collect()).collect()
});

pub fn shape(button: u8) -> &'static [Point] {
    &SHAPES[button as usize]
}

pub fn inside(shape: &[Point], p: Point) -> bool {
    let mut odd = false;
    for (i, a) in shape.iter().enumerate() {
        let b = shape[(i + 1) % shape.len()];
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            odd = !odd;
        }
    }
    odd
}

/// 0 the logo, 1 the DPI lights.
pub fn lamp_area(zone: usize) -> Rectangle {
    let (x, y, w, h) = LAMPS[zone];
    Rectangle { x: x as f32, y: y as f32, width: w as f32, height: h as f32 }
}

/// A piece of the picture and where it goes.
#[derive(Clone)]
pub struct Piece {
    pub handle: Handle,
    pub at: Rectangle,
}

fn piece(x: f32, y: f32, w: usize, h: usize, scale: f32, rgba: Vec<u8>) -> Piece {
    Piece { handle: Handle::from_rgba(w as u32, h as u32, rgba), at: Rectangle { x, y, width: w as f32 * scale, height: h as f32 * scale } }
}

/// A light's colour, or none for all of them.
type Paint = Option<[u8; 3]>;

struct Lamp {
    mask: Vec<u8>,
    glow: Vec<u8>,
    /// The colour it was last drawn in: the light, then its glow.
    last: RefCell<Option<(Paint, Piece, Piece)>>,
}

pub struct Picture {
    pub mouse: Piece,
    pub shadow: Piece,
    /// For each button: under the pointer, and chosen.
    hover: Vec<Piece>,
    chosen: RefCell<([u8; 3], Vec<Piece>)>,
    body: Vec<u8>,
    lamps: [Lamp; 2],
    film: OnceCell<Arc<Film>>,
}

/// The picture taken apart for the shaders. Four bytes a pixel each.
#[derive(Debug)]
pub struct Film {
    /// The mouse, its colours already multiplied by how solid it is.
    pub body: Vec<u8>,
    /// Which button is there, from 1; how much of an edge; the logo; the DPI lights.
    pub map: Vec<u8>,
    /// A quarter of the size, with room around: the glow of the logo and of the DPI lights, and the mouse's shadow, far off and close by.
    pub soft: Vec<u8>,
}
pub const SOFT: (usize, usize) = (SIZE.0 / 4 + 2 * AIR, SIZE.1 / 4 + 2 * AIR);
pub const AIR: usize = 50;

fn decode(png: &[u8]) -> Vec<u8> {
    let img = image::load_from_memory(png).expect("the picture is built in").into_rgba8();
    assert_eq!((img.width() as usize, img.height() as usize), SIZE);
    img.into_raw()
}

/// How much of each pixel in the box a shape covers, 0 to 1.
fn cover(shape: &[Point], (x0, y0, w, h): (usize, usize, usize, usize)) -> Vec<f32> {
    const SUB: usize = 4;
    let mut out = vec![0.0; w * h];
    for row in 0..h * SUB {
        let y = y0 as f32 + (row as f32 + 0.5) / SUB as f32;
        let mut xs: Vec<f32> = (0..shape.len())
            .filter_map(|i| {
                let (a, b) = (shape[i], shape[(i + 1) % shape.len()]);
                ((a.y > y) != (b.y > y)).then(|| (b.x - a.x) * (y - a.y) / (b.y - a.y) + a.x - x0 as f32)
            })
            .collect();
        xs.sort_by(f32::total_cmp);
        for pair in xs.as_chunks::<2>().0 {
            for x in pair[0].max(0.0) as usize..(pair[1].ceil().max(0.0) as usize).min(w) {
                let part = (pair[1].min(x as f32 + 1.0) - pair[0].max(x as f32)).max(0.0);
                out[row / SUB * w + x] += part / SUB as f32;
            }
        }
    }
    out
}

fn around(shape: &[Point]) -> (usize, usize, usize, usize) {
    let min = |f: fn(&Point) -> f32| shape.iter().map(f).fold(f32::MAX, f32::min);
    let max = |f: fn(&Point) -> f32| shape.iter().map(f).fold(0.0, f32::max);
    let (x, y) = (min(|p| p.x) as usize - 1, min(|p| p.y) as usize - 1);
    (x, y, max(|p| p.x) as usize + 2 - x, max(|p| p.y) as usize + 2 - y)
}

/// One button cut out and recoloured from its own brightness, so it keeps its shape.
fn lit(body: &[u8], button: u8, colour: impl Fn([f32; 3]) -> [f32; 3]) -> Piece {
    let at @ (x0, y0, w, h) = around(shape(button));
    let cover = cover(shape(button), at);
    let mut out = Vec::with_capacity(w * h * 4);
    for (i, c) in cover.iter().enumerate() {
        let p = ((y0 + i / w) * SIZE.0 + x0 + i % w) * 4;
        let rgb = colour([0, 1, 2].map(|k| body[p + k] as f32));
        out.extend(rgb.map(|v| v.clamp(0.0, 255.0) as u8));
        out.push((body[p + 3] as f32 * c.min(1.0)) as u8);
    }
    piece(x0 as f32, y0 as f32, w, h, 1.0, out)
}

/// Three box blurs, which look like a round one.
fn blur(mut a: Vec<f32>, w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut b = vec![0.0; a.len()];
    for _ in 0..3 {
        for (n, m, at) in [(w, h, 1), (h, w, w)] {
            let other = if at == 1 { w } else { 1 };
            for line in 0..m {
                let i = |k: usize| line * other + k * at;
                let mut sum: f32 = (0..r.min(n)).map(|k| a[i(k)]).sum();
                for k in 0..n {
                    sum += if k + r < n { a[i(k + r)] } else { 0.0 } - if k > r { a[i(k - r - 1)] } else { 0.0 };
                    b[i(k)] = sum / (2 * r + 1) as f32;
                }
            }
            std::mem::swap(&mut a, &mut b);
        }
    }
    a
}

fn alpha_only(a: &[f32], rgb: [u8; 3], strength: f32) -> Vec<u8> {
    a.iter().flat_map(|v| [rgb[0], rgb[1], rgb[2], (v * strength).clamp(0.0, 255.0) as u8]).collect()
}

impl Picture {
    pub fn new() -> Picture {
        let body = decode(include_bytes!(concat!(env!("PICTURE"), "/mouse.png")));
        let masks = [decode(include_bytes!(concat!(env!("PICTURE"), "/light-logo.png"))), decode(include_bytes!(concat!(env!("PICTURE"), "/light-dpi.png")))];
        let hover = (0..11).map(|b| lit(&body, b, |c| [c[0] * 1.35 + 26.0, c[1] * 1.35 + 28.0, c[2] * 1.35 + 32.0])).collect();

        // The shadow is soft, so a quarter of the size is plenty.
        let (sw, sh, pad) = (SIZE.0 / 4 + 48, SIZE.1 / 4 + 48, 24);
        let mut dark = vec![0.0; sw * sh];
        for y in 0..SIZE.1 / 4 {
            for x in 0..SIZE.0 / 4 {
                dark[(y + pad) * sw + x + pad] = body[(y * 4 * SIZE.0 + x * 4) * 4 + 3] as f32;
            }
        }
        let shadow = piece(-96.0, -96.0 + 26.0, sw, sh, 4.0, alpha_only(&blur(dark, sw, sh, 5), [11, 13, 16], 0.62));

        let mut z = 0;
        let lamps = masks.map(|m| {
            let (x, y, w, h) = LAMPS[z];
            z += 1;
            let (gw, gh) = (w + 2 * HALO, h + 2 * HALO);
            let mut big = vec![0.0; gw * gh];
            for r in 0..h {
                for c in 0..w {
                    big[(r + HALO) * gw + c + HALO] = m[((y + r) * SIZE.0 + x + c) * 4 + 3] as f32;
                }
            }
            let mask = (0..w * h).map(|i| m[((y + i / w) * SIZE.0 + x + i % w) * 4 + 3]).collect();
            Lamp { mask, glow: blur(big, gw, gh, 9).iter().map(|v| (v * 1.1).min(255.0) as u8).collect(), last: RefCell::new(None) }
        });
        let mouse = piece(0.0, 0.0, SIZE.0, SIZE.1, 1.0, body.clone());
        Picture { mouse, shadow, hover, chosen: RefCell::new(([0; 3], Vec::new())), body, lamps, film: OnceCell::new() }
    }

    pub fn film(&self) -> Arc<Film> {
        self.film.get_or_init(|| Arc::new(self.develop())).clone()
    }

    fn develop(&self) -> Film {
        let (w, h) = SIZE;
        let pixels = self.body.as_chunks::<4>().0;
        let body = pixels.iter().flat_map(|&[r, g, b, a]| [r, g, b].map(|v| (u16::from(v) * u16::from(a) / 255) as u8).into_iter().chain([a])).collect();

        let mut map = vec![[0; 4]; w * h];
        // Big shapes first, as when they're clicked. The wheel's two sides belong to it.
        for b in [0, 1, 3, 4, 5, 6, 7, 8, 2] {
            let at @ (x0, y0, bw, _) = around(shape(b));
            for (i, c) in cover(shape(b), at).into_iter().enumerate() {
                if c > 0.5 {
                    map[(y0 + i / bw) * w + x0 + i % bw][0] = b + 1;
                }
            }
        }
        // Where the brightness jumps there's an edge. The picture's grain is smoothed away first.
        let grey = pixels.iter().map(|&[r, g, b, a]| (f32::from(r) * 0.3 + f32::from(g) * 0.59 + f32::from(b) * 0.11 + 34.0) * f32::from(a) / 255.0).collect();
        let grey = blur(grey, w, h, 1);
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let i = y * w + x;
                let (dx, dy) = (grey[i + 1] - grey[i - 1], grey[i + w] - grey[i - w]);
                map[i][1] = (dx.hypot(dy) * 9.0 - 14.0).clamp(0.0, 255.0) as u8;
            }
        }
        let (sw, sh) = SOFT;
        let mut soft = [(); 3].map(|()| vec![0.0; sw * sh]);
        for (z, l) in self.lamps.iter().enumerate() {
            let (x, y, lw, _) = LAMPS[z];
            for (i, &a) in l.mask.iter().enumerate() {
                let (px, py) = (x + i % lw, y + i / lw);
                map[py * w + px][2 + z] = a;
                soft[z][(py / 4 + AIR) * sw + px / 4 + AIR] += f32::from(a) / 16.0;
            }
        }
        for y in 0..h / 4 {
            for x in 0..w / 4 {
                soft[2][(y + AIR) * sw + x + AIR] = f32::from(pixels[y * 4 * w + x * 4][3]);
            }
        }
        let [logo, dpi, dark] = soft;
        let close = blur(dark.clone(), sw, sh, 2);
        let (logo, dpi, dark) = (blur(logo, sw, sh, 7), blur(dpi, sw, sh, 7), blur(dark, sw, sh, 9));
        let soft = (0..sw * sh).flat_map(|i| [logo[i] * 3.0, dpi[i] * 3.0, dark[i], close[i]].map(|v| v.min(255.0) as u8)).collect();
        Film { body, map: map.into_flattened(), soft }
    }

    pub fn hover(&self, button: u8) -> Piece {
        self.hover[button as usize].clone()
    }

    pub fn chosen(&self, button: u8, accent: [u8; 3]) -> Piece {
        let mut kept = self.chosen.borrow_mut();
        if kept.0 != accent || kept.1.is_empty() {
            let c = accent.map(f32::from);
            *kept = (accent, (0..11).map(|b| lit(&self.body, b, |p| {
                let m = (0.3 + 3.1 * (p[0] * 0.3 + p[1] * 0.59 + p[2] * 0.11) / 255.0).min(1.15);
                c.map(|v| v * m)
            })).collect());
        }
        kept.1[button as usize].clone()
    }

    /// The light itself, and the glow under it. Without a colour it's all of them, side by side.
    pub fn lamp(&self, zone: usize, rgb: Paint) -> (Piece, Piece) {
        let l = &self.lamps[zone];
        let mut last = l.last.borrow_mut();
        if let Some((c, light, glow)) = &*last
            && *c == rgb
        {
            return (light.clone(), glow.clone());
        }
        let (x, y, w, h) = LAMPS[zone];
        let tint = |m: &[u8], wide: usize| {
            let row: Vec<[u8; 3]> = (0..wide).map(|x| rgb.unwrap_or_else(|| rgb_of([x as f32 / wide as f32, 0.85, 1.0]))).collect();
            m.iter().enumerate().flat_map(|(i, &a)| { let c = row[i % wide]; [c[0], c[1], c[2], a] }).collect()
        };
        let light = piece(x as f32, y as f32, w, h, 1.0, tint(&l.mask, w));
        let glow = piece(x as f32 - HALO as f32, y as f32 - HALO as f32, w + 2 * HALO, h + 2 * HALO, 1.0, tint(&l.glow, w + 2 * HALO));
        *last = Some((rgb, light.clone(), glow.clone()));
        (light, glow)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blur_keeps_the_middle_brightest_and_adds_nothing() {
        let mut a = vec![0.0; 21 * 21];
        a[10 * 21 + 10] = 100.0;
        let b = blur(a, 21, 21, 2);
        assert!(b.iter().all(|&v| v <= b[10 * 21 + 10] + 1e-4));
        assert!((b.iter().sum::<f32>() - 100.0).abs() < 0.5);
    }

    #[test]
    fn a_lit_button_is_nothing_outside_its_shape() {
        let at = around(shape(4));
        let c = cover(shape(4), at);
        for (i, &v) in c.iter().enumerate() {
            let p = Point::new((at.0 + i % at.2) as f32 + 0.5, (at.1 + i / at.2) as f32 + 0.5);
            if v == 0.0 || v > 0.999 {
                assert_eq!(inside(shape(4), p), v > 0.5, "{p:?}");
            }
        }
        assert!(c.iter().any(|&v| v > 0.999));
    }
}
