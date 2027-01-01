//! A skirt in a fall: the air comes from below, opens it like a bell and turns it up around its waistband, and it comes down
//! again when she lands. The swing of `sway` is small and of each point by itself. This is of the whole skirt: every point goes
//! along a line from the waistband to the hem that keeps its length and bends, so nothing is stretched from top to bottom.
use std::ops::Range;

use ogc::math::V3;
use rayon::prelude::*;

use crate::bones::Aff;

/// So many ways around her, and so many steps down each.
const AROUND: usize = 48;
const STEPS: usize = 24;
/// Its top, that it hangs from, is this much, and the hem and the waistband are looked for in as much, m.
const BELT: f32 = 0.05;
const LONGEST: f32 = 1.20;
/// How much wider than it was made the hem may get as it goes up.
const RING: f32 = 2.3;
/// The same for one 60 cm and longer.
const LONG_RING: f32 = 1.35;
const RIM: f32 = 0.03;
/// Turned so far all the way up, over so much of its length.
const UP: f32 = 2.9;
const BEND: f32 = 0.13;
/// Clothes this close over it hold it down, m, and what is left below them has to be this long to lift.
const OVER: f32 = 0.04;
const SHORT: f32 = 0.06;
/// Falling this fast, m/s, it begins to lift, and is all the way up.
const FROM: f32 = 1.6;
const ALL: f32 = 4.2;
/// Swings a second and how soon they die down, on its way up and down.
/// A fall is short: up fast, and slower down.
const RISES: [f32; 2] = [5.0, 0.8];
const DROPS: [f32; 2] = [0.9, 0.8];
/// Leaning so far she still falls feet first, and here not any more: how much of what is up for her is up.
const LEANS: [f32; 2] = [-0.1, 0.4];
/// Turned by this much, it is no longer on her legs.
const LEGS: f32 = 1.6;
/// Below this nothing is to be seen of it.
const LEAST: f32 = 2e-3;

/// How fast she falls, out of how high she is. Stairs, lifts and cars going down are no fall: one begins with nothing under her.
#[derive(Clone, Copy, Debug, Default)]
pub struct Falls {
    last: Option<f32>,
    /// Upwards, m/s, smoothed, and how that changes.
    speed: f32,
    gains: f32,
    is: bool,
}

/// Nothing under her: she gains this much, m/s2. It is over when she hardly falls.
const LOOSE: f32 = -4.5;
/// This fast nothing else goes down, m/s.
const SURELY: f32 = -5.5;
const LANDS: f32 = -0.8;
const SMOOTH: f32 = 0.035;
const GAINS: f32 = 0.05;
/// No one goes this fast from one frame to the next: she was put elsewhere.
const PUT: f32 = 90.0;
const PAUSE: f32 = 0.2;

impl Falls {
    /// `None`: not known, or in a car. How fast she falls now, m/s.
    pub fn next(&mut self, high: Option<f32>, dt: f32) -> f32 {
        let (Some(high), true) = (high.filter(|h| h.is_finite()), dt < PAUSE) else { *self = Falls { last: high, ..Falls::default() }; return 0.0 };
        if dt < 1e-3 { return self.now() }
        let Some(last) = self.last.replace(high) else { return 0.0 };
        let v = (high - last) / dt;
        if v.abs() > PUT { *self = Falls { last: Some(high), ..Falls::default() }; return 0.0 }
        let was = self.speed;
        self.speed += (v - was) * (1.0 - (-dt / SMOOTH).exp());
        self.gains += ((self.speed - was) / dt - self.gains) * (1.0 - (-dt / GAINS).exp());
        self.is = self.speed < LANDS && (self.is || self.gains < LOOSE || self.speed < SURELY);
        self.now()
    }

    fn now(&self) -> f32 {
        if self.is { -self.speed } else { 0.0 }
    }
}

/// How far up a skirt is, 0 to 1, how fast that changes, and since when it flutters.
#[derive(Clone, Copy, Debug, Default)]
pub struct Up {
    pub u: f32,
    v: f32,
    t: f32,
    /// How upright she was last, 1 to -1.
    pub upright: f32,
}

impl Up {
    pub fn go(&mut self, fall: f32, dt: f32) {
        let x = ((fall - FROM) / (ALL - FROM)).clamp(0.0, 1.0);
        let to = x * (2.0 - x);
        let [often, calm] = if to > self.u { RISES } else { DROPS };
        let w = often * std::f32::consts::TAU;
        // In small steps, so that a slow frame does the same.
        let n = (dt / 0.004).ceil().clamp(1.0, 60.0);
        for _ in 0..n as usize {
            let h = dt / n;
            self.v += ((to - self.u) * w * w - 2.0 * calm * w * self.v) * h;
            self.u += self.v * h;
            // Her legs are in the way of going further down.
            if self.u < 0.0 { (self.u, self.v) = (0.0, self.v.abs() * 0.25) }
            if self.u > 1.0 { (self.u, self.v) = (1.0, self.v.min(0.0)) }
        }
        if self.u < LEAST && self.v.abs() < 0.05 && to == 0.0 { *self = Up { upright: self.upright, ..Up::default() } } else { self.t += dt }
    }

    /// `upright`: how upright her hips are, 1 to -1.
    pub fn go_with(&mut self, fall: f32, upright: f32, dt: f32) {
        self.upright = upright;
        self.go(fall * soft((upright - LEANS[0]) / (LEANS[1] - LEANS[0])), dt);
    }

    pub fn is(&self) -> bool {
        self.u > LEAST
    }
}

/// One way around her: how far out the waistband is there, how high it begins to bend, how much it opens downwards as made, and
/// how long it is from there.
#[derive(Clone, Copy, Debug)]
struct Line {
    out: f32,
    high: f32,
    opens: f32,
    long: f32,
}

#[derive(Clone, Debug)]
pub struct Lift {
    middle: [f32; 2],
    lines: Vec<Line>,
    /// What its waistband hangs on: her hips.
    hips: Vec<usize>,
    from: f32,
}

/// The lines in one frame, each point with how far out, how high and how far turned.
pub struct Bent<'a> {
    of: &'a Lift,
    at: Vec<[[f32; 3]; STEPS + 1]>,
    pub hips: Aff,
}

fn soft(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn fill(of: &mut [Option<f32>]) -> Option<Vec<f32>> {
    let n = of.len();
    (0..n).map(|k| (0..n).find_map(|d| of[(k + d) % n].or(of[(k + n - d) % n]))).collect()
}

fn even(x: &[f32], times: usize) -> Vec<f32> {
    let n = x.len();
    (0..times).fold(x.to_vec(), |x, _| (0..n).map(|k| (x[(k + n - 1) % n] + 2.0 * x[k] + x[(k + 1) % n]) / 4.0).collect())
}

/// The middle of the waistband of a garment that need not go up, and how high that is. `at`: as `Lift::new` takes it.
pub fn belt(made: &[V3], mine: Range<usize>, at: Option<f32>) -> Option<([f32; 2], f32)> {
    let high = made[mine.clone()].iter().fold(f32::MIN, |a, p| a.max(p.z));
    let from = at.unwrap_or(high - BELT);
    let (sum, n) = mine.filter(|v| made[*v].z > from && made[*v].z <= from + BELT).fold((V3::ZERO, 0), |a, v| (a.0 + made[v], a.1 + 1));
    (n > 0).then(|| { let m = sum * (1.0 / n as f32); ([m.x, m.y], from) })
}

impl Lift {
    /// `made`: all clothes as made, `mine`: of this skirt, `over`: of those worn over it.
    pub fn new(made: &[V3], mine: Range<usize>, over: Range<usize>, at: Option<f32>) -> Option<Lift> {
        let all = &made[mine.clone()];
        let (low, high) = all.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.z), a.1.max(p.z)));
        // A dress hangs from her waist, a skirt from its waistband.
        let from = at.unwrap_or(high - BELT);
        let belt: Vec<usize> = mine.clone().filter(|v| made[*v].z > from && made[*v].z <= from + BELT).collect();
        if belt.is_empty() { return None }
        let m = belt.iter().fold(V3::ZERO, |a, v| a + made[*v]) * (1.0 / belt.len().max(1) as f32);
        let middle = [m.x, m.y];
        let place = |p: &V3| { let (x, y) = (p.x - middle[0], p.y - middle[1]); (x.hypot(y), y.atan2(x)) };
        let bin = |a: f32| ((a / std::f32::consts::TAU).rem_euclid(1.0) * AROUND as f32) as usize % AROUND;
        let (mut top, mut hem, mut ends) = (vec![None; AROUND], vec![None; AROUND], vec![None; AROUND]);
        let far = |s: &mut Option<f32>, v: f32| *s = Some(s.map_or(v, |o: f32| o.max(v)));
        for p in all { let (_, a) = place(p); far(&mut ends[bin(a)], -p.z) }
        let ends = fill(&mut ends)?;
        for p in all {
            let (r, a) = place(p);
            let k = bin(a);
            if (p.z - from).abs() < RIM { far(&mut top[k], r) }
            if p.z < -ends[k] + RIM { far(&mut hem[k], r) }
        }
        // A long one's slit or vent must not send its two sides different ways: the longer, the more alike all around.
        let alike = ((high - low - 0.35).max(0.0) * 70.0) as usize;
        let (top, hem, ends) = (even(&fill(&mut top)?, 3 + alike), even(&fill(&mut hem)?, 3 + alike), even(&ends, 2 + alike));
        // Longer than any skirt of hers: a whole gown is left alone.
        if from - low < 2.0 * SHORT || from - low > LONGEST { return None }
        // Under a longer top it can only bend below that one's hem.
        let mut held = vec![from; AROUND];
        for p in &made[over] {
            let (r, a) = place(p);
            let k = bin(a);
            let down = (from - p.z) / (from + ends[k]).max(0.01);
            if (0.0..1.0).contains(&down) && (r - (top[k] + (hem[k] - top[k]) * down)).abs() < OVER { for k in [k, (k + 1) % AROUND, (k + AROUND - 1) % AROUND] { held[k] = held[k].min(p.z) } }
        }
        let held = even(&held, 3);
        let lines = (0..AROUND).map(|k| {
            let (down, wider) = ((from + ends[k]).max(0.01), hem[k] - top[k]);
            let s = (from - held[k]) / down;
            Line { out: top[k] + wider * s, high: held[k], opens: wider.atan2(down), long: (1.0 - s).max(0.0) * down.hypot(wider) }
        }).collect();
        Some(Lift { middle, lines, hips: belt, from })
    }

    /// How long the part is that lifts, cm, in the middle.
    pub fn long(&self) -> f32 {
        self.lines.iter().map(|l| l.long).sum::<f32>() / AROUND as f32 * 100.0
    }

    /// The middle of its waistband, and how high that is.
    pub fn waist(&self) -> ([f32; 2], f32) {
        (self.middle, self.from)
    }

    pub fn hips(&self, hang: &[Aff]) -> Aff {
        let n = 1.0 / self.hips.len() as f32;
        let mut hips = Aff { m: [V3::ZERO; 3], t: V3::ZERO };
        for v in &self.hips {
            for k in 0..3 { hips.m[k] += hang[*v].m[k] * n }
            hips.t += hang[*v].t * n;
        }
        hips
    }

    /// How upright her hips are: 1 upright, -1 upside down.
    pub fn upright(&self, hang: &[Aff]) -> f32 {
        self.hips(hang).way(V3 { x: 0.0, y: 0.0, z: 1.0 }).normalized().z
    }

    /// `hang`: how each point of the clothes hangs in this pose.
    pub fn bend(&self, up: &Up, hang: &[Aff]) -> Bent<'_> {
        let hips = self.hips(hang);
        let at = self.lines.iter().enumerate().map(|(k, l)| {
            // Not all around alike, and never still: it is thin cloth in the wind.
            let a = k as f32 / AROUND as f32 * std::f32::consts::TAU;
            let wave = 0.07 * (3.0 * a + 1.0).sin() + 0.05 * (5.0 * a - 2.0 * up.t).sin() + 0.05 * (7.0 * a + 38.0 * up.t).sin();
            let u = (up.u * (1.0 + wave * (0.3 / l.long.max(0.3)).powi(2))).clamp(0.0, 1.0) * soft(l.long / SHORT - 1.0);
            let (most, from, bend) = (UP * u.powf(0.8), 0.6 * l.long * (1.0 - u), BEND.min(0.7 * l.long.max(0.01)));
            let mut p = [l.out, l.high, 0.0];
            let step = l.long / STEPS as f32;
            // A long or tight one has not the cloth to open into a wide ring: past this it goes up in folds instead.
            let ring = RING - (RING - LONG_RING) * ((l.long - 0.35) / 0.25).clamp(0.0, 1.0);
            let wide = ring * l.out.max(l.out + l.long * l.opens.sin());
            let mut out = [[0.0; 3]; STEPS + 1];
            for (i, o) in out.iter_mut().enumerate() {
                let turn = most * soft((i as f32 * step - from) / bend);
                if i > 0 { let (s, c) = (l.opens + (turn + p[2]) / 2.0).sin_cos(); p[0] = (p[0] + s * step).min(wide.max(p[0])); p[1] -= c * step }
                p[2] = turn;
                *o = p;
            }
            out
        }).collect();
        Bent { of: self, at, hips }
    }
}

impl Bent<'_> {
    /// Where a point as made goes on her hips, as made, and how far it is turned.
    fn goes(&self, p: V3) -> Option<(V3, f32)> {
        let l = self.of;
        let (x, y) = (p.x - l.middle[0], p.y - l.middle[1]);
        let r = x.hypot(y);
        if r < 1e-3 { return None }
        let k = (y.atan2(x) / std::f32::consts::TAU).rem_euclid(1.0) * AROUND as f32 - 0.5;
        let (i, f) = (k.floor(), k - k.floor());
        let mut to = [0.0f32; 3];
        for (k, w) in [(i.rem_euclid(AROUND as f32) as usize % AROUND, 1.0 - f), ((i + 1.0).rem_euclid(AROUND as f32) as usize % AROUND, f)] {
            let a = l.lines[k];
            let (sin, cos) = a.opens.sin_cos();
            let (dr, dz) = (r - a.out, p.z - a.high);
            // Down along the line, and out from it.
            let (s, off) = (dr * sin - dz * cos, dr * cos + dz * sin);
            if s <= 0.0 || a.long < 1e-3 { to[0] += w * r; to[1] += w * p.z; continue }
            let at = (s / a.long * STEPS as f32).min(STEPS as f32 - 1e-3);
            let (j, g) = (at as usize, at.fract());
            let (b, c) = (self.at[k][j], self.at[k][j + 1]);
            let turn = b[2] + (c[2] - b[2]) * g;
            let (sin, cos) = (a.opens + turn).sin_cos();
            let more = (s - a.long).max(0.0);
            to[0] += w * (b[0] + (c[0] - b[0]) * g + off * cos + more * sin);
            to[1] += w * (b[1] + (c[1] - b[1]) * g + off * sin - more * cos);
            to[2] += w * turn;
        }
        // Not through the middle of her.
        let out = to[0].max(r.min(0.02)) / r;
        (to[2] > 1e-3).then_some((V3 { x: l.middle[0] + x * out, y: l.middle[1] + y * out, z: to[1] }, to[2]))
    }

    /// Adds to the ways `out`, as made, of the points `made`, which hang by `hang`.
    pub fn add(&self, made: &[V3], hang: impl Fn(usize) -> Aff + Sync, out: &mut [V3]) {
        out.par_iter_mut().zip(made).enumerate().with_min_len(256).for_each(|(v, (o, p))| {
            let Some((to, turn)) = self.goes(*p) else { return };
            let a = hang(v);
            // What her legs and the swing do to it goes as it leaves them.
            let left = (a.point(*p + *o) - self.hips.point(*p)) * (1.0 - soft(turn / LEGS));
            let by = self.hips.point(to) + left - a.point(*p);
            if let Some(d) = a.undo_way(by).filter(|d| d.is_finite() && d.norm() < 2.5) { *o = d }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    fn fall(high: impl Fn(f32) -> f32, seconds: f32, dt: f32) -> (f32, Vec<f32>) {
        let (mut f, mut up, mut all) = (Falls::default(), Up::default(), Vec::new());
        for i in 0..(seconds / dt) as usize { let v = f.next(Some(high(i as f32 * dt)), dt); up.go(v, dt); all.push(up.u) }
        (all.iter().copied().fold(0.0, f32::max), all)
    }
    const G: f32 = 9.81;
    /// Stands, falls `far`, stands.
    fn drop(far: f32) -> impl Fn(f32) -> f32 { move |t| -(0.5 * G * (t - 0.5).max(0.0).powi(2)).min(far) }

    #[test]
    fn from_a_wall_all_the_way_from_a_step_hardly_and_down_again_when_she_stands() {
        for dt in [1.0 / 60.0, 1.0 / 30.0] {
            let (high, all) = fall(drop(2.5), 3.0, dt);
            assert!(high > 0.85, "{high}");
            assert!(*all.last().unwrap() < 0.02);
            println!("{dt} step {} 1 m {} jump {}", fall(drop(0.2), 2.0, dt).0, fall(drop(1.0), 2.0, dt).0, fall(|t: f32| { let t = (t - 0.5).max(0.0); (3.2 * t - 0.5 * G * t * t).max(0.0) }, 2.0, dt).0);
            assert!(fall(drop(1.0), 2.0, dt).0 > 0.85);
            assert!(fall(drop(0.2), 2.0, dt).0 < 0.15);
            // A jump where she stands: some of it.
            let jump = |t: f32| { let t = (t - 0.5).max(0.0); (3.2 * t - 0.5 * G * t * t).max(0.0) };
            let j = fall(jump, 2.0, dt).0;
            assert!((0.3..0.95).contains(&j), "{j}");
        }
    }

    #[test]
    fn stairs_a_lift_and_being_put_elsewhere_are_no_fall() {
        let dt = 1.0 / 30.0;
        assert_eq!(fall(|t| -(t / 0.3).floor() * 0.18 - 0.18 * ((t / 0.3).fract() * 1.5).min(1.0), 4.0, dt).0, 0.0);
        assert_eq!(fall(|t| { let s = (t - 1.0).max(0.0); if s < 1.0 { -2.0 * s * s } else { -2.0 - 4.0 * (s - 1.0) } }, 6.0, dt).0, 0.0);
        assert_eq!(fall(|t| if t > 1.0 { -400.0 } else { 0.0 }, 2.0, dt).0, 0.0);
        let mut f = Falls::default();
        for i in 0..30 { assert_eq!(f.next(None, i as f32 * dt), 0.0) }
    }

    fn skirt() -> Vec<V3> {
        (0..=20).flat_map(|i| (0..60).map(move |k| {
            let (a, d) = (k as f32 / 60.0 * std::f32::consts::TAU, i as f32 / 20.0);
            let r = 0.14 + 0.06 * d;
            v3(r * a.cos(), 0.8 * r * a.sin(), 0.1 - 0.32 * d)
        })).collect()
    }
    fn still() -> Aff { Aff { m: [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)], t: V3::ZERO } }

    #[test]
    fn the_hem_ends_above_the_waistband_the_length_stays_and_down_it_is_as_made() {
        let made = skirt();
        let l = Lift::new(&made, 0..made.len(), 0..0, None).unwrap();
        let hang = vec![still(); made.len()];
        for (u, hem) in [(0.0, -0.22), (0.5, -0.12), (1.0, 0.1)] {
            let mut out = vec![V3::ZERO; made.len()];
            l.bend(&Up { u, ..Up::default() }, &hang).add(&made, |_| still(), &mut out);
            let x: Vec<V3> = made.iter().zip(&out).map(|(a, b)| *a + *b).collect();
            let z = x[1200..].iter().map(|p| p.z).sum::<f32>() / 60.0;
            assert!(if u == 0.0 { (z - hem).abs() < 1e-4 } else { z > hem }, "{u}: {z}");
            for k in 0..60 {
                let long = |x: &[V3]| (0..20).map(|i| (x[(i + 1) * 60 + k] - x[i * 60 + k]).norm()).sum::<f32>();
                assert!((long(&x) / long(&made) - 1.0).abs() < 0.12, "{u}: {} {}", long(&x), long(&made));
            }
            // The waistband stays.
            assert!(out[..120].iter().all(|o| o.norm() < 1e-4));
        }
    }

    #[test]
    fn a_long_top_over_it_holds_it() {
        let mut made = skirt();
        let n = made.len();
        made.extend(skirt().into_iter().map(|p| v3(p.x * 1.05, p.y * 1.05, p.z)));
        assert!(Lift::new(&made, 0..n, n..2 * n, None).unwrap().long() < 3.0);
    }
}
