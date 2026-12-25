//! Lights that follow the screen or the music: small looks at either, turned into a colour or a loudness.

use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::model::{Fx, hsv_of, rgb_of};
use crate::watch::Said;
use crate::worker::Line;

/// The program each needs, and the package that brings it.
pub fn needs(fx: Fx) -> (&'static str, &'static str) {
    if fx == Fx::Screen { ("grim", "grim") } else { ("parec", "libpulse") }
}
pub fn has(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(program).is_file()))
}

/// Something that's being followed. It stops when this is dropped.
pub struct Source {
    stop: Arc<AtomicBool>,
    child: Option<Child>,
}

impl Drop for Source {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(c) = &mut self.child {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// How many strips of the screen are looked at, one after the other. The whole screen at once costs forty times as much.
const STRIPS: usize = 3;
/// Lights change at most this often.
const BEAT: Duration = Duration::from_millis(33);

pub fn screen(line: Line<Said>) -> Source {
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    std::thread::spawn(move || {
        let (mut strips, mut now, mut told) = ([[0.0; 4]; STRIPS], None, None);
        let mut place = None;
        for n in 0.. {
            // The monitor in use can change.
            if n % (2 * STRIPS) == 0 {
                place = monitor();
            }
            if let Some(seen) = place.and_then(|p| look(p, n % STRIPS)) {
                strips[n % STRIPS] = seen;
            }
            let goal = blend(std::array::from_fn(|i| strips[(n + STRIPS - i) % STRIPS]));
            // Three looks a second. The compositor pays for each, so more would be felt.
            for _ in 0..9 {
                if stopped.load(Ordering::Relaxed) {
                    return;
                }
                let c = ease(now.unwrap_or(goal), goal, BEAT.as_secs_f32());
                now = Some(c);
                let c = c.map(|v| v.round() as u8);
                if told != Some(c) {
                    told = Some(c);
                    if !line.send(Said::Screen(c)) {
                        return;
                    }
                }
                std::thread::sleep(BEAT);
            }
        }
    });
    Source { stop, child: None }
}

/// Where the monitor in use is, from Hyprland.
// shortcut: other desktops don't say, so the lights keep their fixed colour there.
fn monitor() -> Option<[i64; 4]> {
    let out = Command::new("hyprctl").args(["monitors", "-j"]).stderr(Stdio::null()).output().ok()?;
    let all: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).ok()?;
    let m = all.iter().find(|m| m["focused"] == true).or(all.first())?;
    let (w, h) = (m["width"].as_f64()?, m["height"].as_f64()?);
    let (w, h) = if m["transform"].as_i64()? % 2 == 1 { (h, w) } else { (w, h) };
    let scale = m["scale"].as_f64()?;
    Some([m["x"].as_i64()?, m["y"].as_i64()?, (w / scale) as i64, (h / scale) as i64])
}

fn look([x, y, w, h]: [i64; 4], strip: usize) -> Option<[f32; 4]> {
    let y = y + h * (2 * strip as i64 + 1) / (2 * STRIPS as i64);
    let out = Command::new("grim").args(["-g", &format!("{x},{y} {w}x8"), "-t", "ppm", "-"]).stderr(Stdio::null()).output().ok()?;
    strip_colour(&out.stdout)
}

/// Adds up a picture's colours, the strong ones far more, so grey areas don't wash them out. The last number is how much that was.
fn strip_colour(ppm: &[u8]) -> Option<[f32; 4]> {
    let mut parts = ppm.splitn(4, |b| b.is_ascii_whitespace());
    let number = |p: Option<&[u8]>| std::str::from_utf8(p?).ok()?.parse::<usize>().ok();
    let (kind, w, h) = (parts.next()?, number(parts.next())?, number(parts.next())?);
    let pixels = parts.next()?.strip_prefix(b"255\n")?;
    if kind != b"P6" || pixels.len() != w.checked_mul(h)?.checked_mul(3)? || pixels.is_empty() {
        return None;
    }
    let mut sum = [0.0; 4];
    // Every seventh pixel is plenty.
    for p in pixels.as_chunks::<3>().0.iter().step_by(7) {
        let [r, g, b] = p.map(f32::from);
        let much = 0.03 + (r.max(g).max(b) - r.min(g).min(b)) / 255.0;
        for (s, v) in sum.iter_mut().zip([r * much, g * much, b * much, much]) {
            *s += v;
        }
    }
    Some(sum)
}

/// One colour from the strips, newest first. The older ones count for less.
fn blend(strips: [[f32; 4]; STRIPS]) -> [f32; 3] {
    let mut sum = [0.0; 4];
    for (strip, much) in strips.iter().zip([1.0, 0.7, 0.5]) {
        sum.iter_mut().zip(strip).for_each(|(s, v)| *s += v * much);
    }
    if sum[3] == 0.0 {
        return [0.0; 3];
    }
    // An average is paler than what it's made of.
    let [h, s, v] = hsv_of([sum[0], sum[1], sum[2]].map(|c| (c / sum[3]).round() as u8));
    rgb_of([h, s.powf(0.6), v]).map(f32::from)
}

fn ease(from: [f32; 3], to: [f32; 3], dt: f32) -> [f32; 3] {
    let t = 1.0 - (-dt * 6.0).exp();
    std::array::from_fn(|i| if (to[i] - from[i]).abs() < 0.5 { to[i] } else { from[i] + (to[i] - from[i]) * t })
}

pub fn music(line: Line<Said>) -> Option<Source> {
    let mut child = Command::new("parec")
        .args(["-d", "@DEFAULT_MONITOR@", "--format=s16le", "--rate=16000", "--channels=1", "--latency-msec=30"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut sound = child.stdout.take()?;
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    std::thread::spawn(move || {
        // 32 ms of it at a time.
        let (mut bytes, mut heard, mut told) = ([0; 1024], Loudness::default(), 0.0_f32);
        while sound.read_exact(&mut bytes).is_ok() {
            let loud = heard.push(&bytes.as_chunks().0.iter().map(|b| i16::from_le_bytes(*b)).collect::<Vec<_>>());
            if (loud - told).abs() > 0.01 || (loud == 0.0 && told > 0.0) {
                told = loud;
                if !line.send(Said::Loud(loud)) {
                    return;
                }
            }
        }
        // It ended by itself, as when the sound system restarts: try again in a while.
        std::thread::sleep(Duration::from_secs(2));
        if !stopped.load(Ordering::Relaxed) {
            line.send(Said::Deaf);
        }
    });
    Some(Source { stop, child: Some(child) })
}

/// How loud it is, 0 to 1, next to the loudest of late: quiet music moves the lights as well. Quick up, slow down.
#[derive(Default)]
struct Loudness {
    most: f32,
    now: f32,
}

impl Loudness {
    fn push(&mut self, sound: &[i16]) -> f32 {
        let power = sound.iter().map(|&s| (f32::from(s) / 32768.0).powi(2)).sum::<f32>() / sound.len().max(1) as f32;
        let loud = power.sqrt();
        self.most = loud.max(self.most * 0.999).max(0.02);
        let to = if loud < 0.001 { 0.0 } else { (loud / self.most).powf(1.6) };
        self.now = if to > self.now { to } else { self.now + (to - self.now) * 0.14 };
        if self.now < 0.004 {
            self.now = 0.0;
        }
        self.now
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ppm(pixels: &[[u8; 3]]) -> Vec<u8> {
        [format!("P6\n{} 1\n255\n", pixels.len()).as_bytes(), &pixels.concat()].concat()
    }
    fn colour(p: &[u8]) -> [f32; 3] {
        blend([strip_colour(p).unwrap(); STRIPS])
    }

    #[test]
    fn a_red_window_on_grey_reads_red() {
        let mut p = vec![[120; 3]; 700];
        p[..210].fill([200, 20, 20]);
        let [r, g, b] = colour(&ppm(&p));
        assert!(r > 150.0 && g < 60.0 && b < 60.0, "{r} {g} {b}");
    }

    /// Looks at the real screen: `cargo test real_screen -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs Hyprland"]
    fn real_screen() {
        let place = monitor().expect("no monitor");
        let strips = std::array::from_fn(|i| look(place, i).expect("grim showed nothing"));
        println!("{place:?} {:?}", blend(strips));
    }

    #[test]
    fn dark_grey_and_broken_pictures() {
        assert_eq!(colour(&ppm(&[[0; 3]; 70])), [0.0; 3]);
        let [r, g, b] = colour(&ppm(&[[90; 3]; 70]));
        assert_eq!((r, g, b), (90.0, 90.0, 90.0));
        let whole = ppm(&[[9; 3]; 70]);
        for bad in [&b""[..], b"P6\n", b"P6\n0 0\n255\n", b"P6\n99999999999999999999 9\n255\n", b"P5\n1 1\n255\nabc", &whole[..whole.len() - 1]] {
            assert!(strip_colour(bad).is_none());
        }
    }

    #[test]
    fn colours_arrive_and_then_stay() {
        let (mut c, to) = ([0.0; 3], [200.0, 10.0, 0.0]);
        for _ in 0..60 {
            c = ease(c, to, 0.033);
        }
        assert_eq!(c, to);
    }

    #[test]
    fn loudness_stays_in_range_and_silence_fades_to_dark() {
        let mut l = Loudness::default();
        let beat = |v: i16| [v, -v].repeat(256);
        assert_eq!(l.push(&beat(0)), 0.0);
        assert!(l.push(&beat(i16::MAX)) > 0.95, "a beat shows at once");
        for v in [3000, i16::MIN + 1, 1, 12_000] {
            assert!((0.0..=1.0).contains(&l.push(&beat(v))));
        }
        let first = l.push(&beat(0));
        assert!(first > 0.05 && l.push(&beat(0)) < first, "it doesn't just go out");
        for _ in 0..60 {
            l.push(&beat(0));
        }
        assert_eq!(l.push(&beat(0)), 0.0);
        assert_eq!(l.push(&[]), 0.0);
    }
}
