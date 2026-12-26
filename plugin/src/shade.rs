//! Which way the cloth looks. The game keeps that for each point, as made, and lights the cloth by it. Where cloth was brought
//! somewhere else and still looks the old way, a face that turned away from the lamp is lit as before and then lies in the
//! cloth's own shadow: dark patches with the outline of its faces.
use ogc::math::{V3, v3};

use crate::bones::Aff;

/// The stream, and the format this is about: bits 0 to 19 the normal, two numbers of an octahedron, 20 to 29 the way of the
/// picture on it as an angle, 30 the side.
pub const SLOT: u8 = 4;
pub const FORMAT: u8 = 0x29;
/// Points closer than 0.05 mm are on the same place, and look the same way up to 45 degrees apart.
const SAME: f32 = 2e4;
const ALIKE: f32 = 0.7;
/// How often the ways of the points are evened out with those beside them.
const EVEN: usize = 2;

pub fn normal(w: u32) -> V3 {
    let f = |v: u32| (v & 1023) as f32 / 1023.0 * 2.0 - 1.0;
    let (x, y) = (f(w), f(w >> 10));
    let z = 1.0 - x.abs() - y.abs();
    let (x, y) = if z < 0.0 { ((1.0 - y.abs()).copysign(x), (1.0 - x.abs()).copysign(y)) } else { (x, y) };
    v3(x, y, z).normalized()
}

/// The two ways across a normal from which the angle counts (Duff et al. 2017).
fn axes(n: V3) -> [V3; 2] {
    let s = if n.z >= 0.0 { 1.0 } else { -1.0 };
    let q = -1.0 / (s + n.z);
    let b = n.x * n.y * q;
    [v3(1.0 + s * n.x * n.x * q, s * b, -s * n.x), v3(b, s + n.y * n.y * q, -n.y)]
}

/// The way of the picture.
pub fn tangent(w: u32) -> V3 {
    let [x, y] = axes(normal(w));
    let (sin, cos) = ((w >> 20 & 1023) as f32 / -1023.0 * std::f32::consts::TAU).sin_cos();
    x * cos + y * sin
}

/// The word for a point that looks the way `n`, its picture along `t`. The axes are others for every normal, so the angle is
/// counted anew.
fn word(old: u32, n: V3, t: V3) -> u32 {
    let n = n * (1.0 / (n.x.abs() + n.y.abs() + n.z.abs()).max(1e-12));
    let (x, y) = if n.z < 0.0 { ((1.0 - n.y.abs()).copysign(n.x), (1.0 - n.x.abs()).copysign(n.y)) } else { (n.x, n.y) };
    let f = |v: f32| ((v * 0.5 + 0.5) * 1023.0).round().clamp(0.0, 1023.0) as u32;
    let new = f(x) | f(y) << 10;
    let [a, b] = axes(normal(new));
    let turn = (t.dot(b).atan2(t.dot(a)) / -std::f32::consts::TAU).rem_euclid(1.0);
    old & 0xC000_0000 | new | ((turn * 1023.0).round() as u32).min(1023) << 20
}

/// How fast the shares of a point's bones but the first change along its picture and across it. The game bends the two ways
/// with it before it takes the normal of them, or a chest stretched to twice its size would be lit as if it were small.
pub type Slopes = [[f32; 2]; 7];

/// Stream 33: a half for the size and then pairs of bytes around 128, of which the largest is 127, times two.
pub fn slopes(b: &[u8]) -> Slopes {
    let h = u16::from_le_bytes([b[0], b[1]]);
    let (e, f) = (i32::from(h >> 10 & 31), f32::from(h & 1023));
    let size = if e == 0 { f * 2.0f32.powi(-24) } else { (1.0 + f / 1024.0) * 2.0f32.powi(e - 15) };
    let mut out = Slopes::default();
    out.iter_mut().zip(b[2..].chunks_exact(2)).for_each(|(o, c)| *o = [c[0], c[1]].map(|c| (f32::from(c) - 128.0) / 254.0 * size));
    out
}

/// What the shares of no point change by.
pub fn flat(size: usize) -> Vec<u8> {
    (0..size).map(|i| if i < 2 { 0 } else { 128 }).collect()
}

/// A normal taken along by a bone: it goes the way of the faces, which is not that of the points.
pub fn across(a: &Aff, n: V3) -> V3 {
    let [x, y, z] = a.m;
    y.cross(z) * n.x + z.cross(x) * n.y + x.cross(y) * n.z
}

/// The normal and the way of the picture as the game poses them. `m`: the bones; `a`: them all together for this point.
pub fn posed(m: &[Aff], a: &Aff, hang: &[(u16, f32); 8], slopes: &Slopes, made: V3, word: u32) -> [V3; 2] {
    let (n, t) = (normal(word), tangent(word));
    let b = n.cross(t) * if word >> 30 & 1 == 1 { 1.0 } else { -1.0 };
    let (mut x, mut y) = (a.way(t), a.way(b));
    let first = m[hang[0].0 as usize].point(made);
    for (s, h) in slopes.iter().zip(&hang[1..]).filter(|s| s.1.1 > 0.0 && *s.0 != [0.0; 2]) {
        let d = m[h.0 as usize].point(made) - first;
        x += d * s[0];
        y = y - d * s[1];
    }
    let c = x.cross(y).normalized();
    [if c.dot(a.way(n)) < 0.0 { c * -1.0 } else { c }, x]
}

/// The word with which the game, for a point whose shares change nowhere, poses the normal `n` and the picture's way `t`.
pub fn unposed(old: u32, a: &Aff, n: V3, t: V3) -> u32 {
    // The normal goes the way of the faces, not of the points.
    let n = v3(a.m[0].dot(n), a.m[1].dot(n), a.m[2].dot(n));
    let len = n.norm();
    match a.undo_way(t) {
        Some(t) if len > 1e-6 && t.is_finite() && old >> 31 == 1 => word(old, n * (1.0 / len), t),
        _ => old,
    }
}

/// `v` turned `by`: about that way, by as many radians as it is long.
pub fn turn(v: V3, by: V3) -> V3 {
    let angle = by.norm();
    if angle < 1e-5 {
        return v;
    }
    let (k, (sin, cos)) = (by * (1.0 / angle), angle.sin_cos());
    v * cos + k.cross(v) * sin + k * (k.dot(v) * (1.0 - cos))
}

/// The faces of clothes, to tell which way each point's surroundings look.
#[derive(Clone, Default)]
pub struct Faces {
    /// With a bit for each corner at which the face counts the other way round.
    tris: Vec<([u32; 3], u8)>,
    /// The first of the points on the same place that look the same way as made, as along a seam, and the ones beside that.
    one: Vec<u32>,
    next: Vec<Vec<u32>>,
    /// The way out of each point as made, not of length 1.
    pub made: Vec<V3>,
}

impl Faces {
    /// Where cloth and its lining, or its back, share their points, all of it together looks nowhere: so at each point the
    /// faces are counted the way the largest one looks.
    pub fn new(made: &[V3], tris: &[[u32; 3]]) -> Faces {
        let way = |t: &[u32; 3]| { let [a, b, c] = t.map(|v| made[v as usize]); (b - a).cross(c - a) };
        let mut largest = vec![V3::ZERO; made.len()];
        for t in tris {
            let n = way(t);
            t.iter().filter(|_| n.is_finite()).for_each(|v| if n.norm2() > largest[*v as usize].norm2() { largest[*v as usize] = n });
        }
        let tris = tris.iter().map(|t| (*t, (0..3).fold(0, |b, k| b | u8::from(way(t).dot(largest[t[k] as usize]) < 0.0) << k))).collect();
        let mut f = Faces { tris, ..Default::default() };
        f.made = f.ways(made);
        f.join(made);
        f.made = f.ways(made);
        f
    }

    /// Finds what is beside each point: points on the same place that look the same way are one there.
    fn join(&mut self, made: &[V3]) {
        let mut first = std::collections::HashMap::<[i32; 3], Vec<u32>>::new();
        let one: Vec<u32> = made.iter().zip(&self.made).enumerate().map(|(v, (p, n))| {
            let here = first.entry([p.x, p.y, p.z].map(|c| (c * SAME).round() as i32)).or_default();
            let n = n.normalized();
            here.iter().copied().find(|o| self.made[*o as usize].normalized().dot(n) > ALIKE).unwrap_or_else(|| { here.push(v as u32); v as u32 })
        }).collect();
        let mut next = vec![Vec::<u32>::new(); made.len()];
        for (t, _) in &self.tris {
            for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                let (a, b) = (one[t[a] as usize], one[t[b] as usize]);
                if a != b { next[a as usize].push(b); next[b as usize].push(a) }
            }
        }
        next.iter_mut().for_each(|n| { n.sort_unstable(); n.dedup() });
        (self.one, self.next) = (one, next);
    }

    pub fn ways(&self, x: &[V3]) -> Vec<V3> {
        let mut out = vec![V3::ZERO; x.len()];
        for (t, turned) in &self.tris {
            let [a, b, c] = t.map(|v| x[v as usize]);
            let n = (b - a).cross(c - a);
            (0..3).for_each(|k| if turned >> k & 1 == 1 { out[t[k] as usize] -= n } else { out[t[k] as usize] += n });
        }
        self.even(&mut out);
        out
    }

    /// Light runs evenly over a few points: with faces this large, a point that looks a little off to one side is seen as a corner
    /// of the faces around it. Those that look elsewhere, over a fold, count for less. The lengths stay.
    fn even(&self, out: &mut [V3]) {
        if self.one.is_empty() { return }
        let mut sum = vec![V3::ZERO; out.len()];
        out.iter().zip(&self.one).for_each(|(n, o)| sum[*o as usize] += *n);
        let unit = |n: V3| if n.norm2() > 1e-24 { n.normalized() } else { V3::ZERO };
        let mut now: Vec<V3> = sum.iter().map(|n| unit(*n)).collect();
        for _ in 0..EVEN {
            let was = now.clone();
            for ((n, w), next) in now.iter_mut().zip(&was).zip(&self.next).filter(|n| !n.1.is_empty()) {
                let (mut s, mut c) = (V3::ZERO, 1e-6);
                next.iter().for_each(|o| { let o = was[*o as usize]; let k = w.dot(o).max(0.0).powi(2); s += o * k; c += k });
                *n = unit(*w + s * (1.0 / c));
            }
        }
        out.iter_mut().zip(&self.one).for_each(|(n, o)| if *n != V3::ZERO { let to = now[*o as usize]; if to != V3::ZERO { *n = to * n.norm() } });
    }
}

/// The turn that leads the shortest way from `a` to `b`, see `turn`.
pub fn between(a: V3, b: V3) -> V3 {
    let (a, b) = (a.normalized(), b.normalized());
    let c = a.cross(b);
    let sin = c.norm();
    // Turned right round is folded over: no way is the shortest.
    if sin < 1e-4 { V3::ZERO } else { c * (sin.atan2(a.dot(b)) / sin) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_made_for_a_normal_is_posed_back_to_it() {
        // A bone that turns, leans and stretches unevenly.
        let a = Aff { m: [v3(1.8, 0.2, 0.0), v3(-0.3, 1.1, 0.4), v3(0.1, -0.5, 0.9)], t: v3(0.1, 0.2, 0.3) };
        let hang = [(0, 1.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0)];
        for i in 0..500u32 {
            let old = i.wrapping_mul(0x9E37_79B9) | 0x8000_0000;
            let (n, t) = (normal(old), tangent(old));
            assert!(n.dot(t).abs() < 1e-3 && (n.norm() - 1.0).abs() < 1e-4);
            let new = unposed(old, &a, n, t);
            assert_eq!(new >> 30, old >> 30);
            let [m, s] = posed(&[a], &a, &hang, &Slopes::default(), V3::ZERO, new);
            assert!(m.dot(n) > 0.9999, "{i}: {m:?} {n:?}");
            // The picture's way lies in the cloth, as near to the one asked for as that allows.
            assert!(s.normalized().dot(t) > 0.7, "{i}");
        }
        // Words of another kind stay.
        assert_eq!(unposed(0x1234, &a, v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)), 0x1234);
    }

    #[test]
    fn cloth_with_its_back_on_the_same_points_still_looks_somewhere() {
        let made = [v3(0.0, 0.0, 0.0), v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(1.0, 1.0, 0.0)];
        let f = Faces::new(&made, &[[0, 1, 2], [1, 3, 2], [0, 2, 1], [1, 2, 3]]);
        assert!(f.made.iter().all(|n| n.z.abs() > 1.0));
        // Turned over by a quarter: all of it looks the new way.
        let x = made.map(|p| v3(p.x, 0.0, p.y));
        for (was, is) in f.made.iter().zip(f.ways(&x)) {
            assert!((turn(was.normalized(), between(*was, is)) - is.normalized()).norm() < 1e-4 && is.y.abs() > 1.0);
        }
    }

    #[test]
    fn a_dent_in_the_light_is_evened_out_and_what_moves_as_one_is_not_turned() {
        const N: u32 = 9;
        let made: Vec<V3> = (0..N * N).map(|i| v3((i % N) as f32, (i / N) as f32, 0.0) * 0.02).collect();
        let tris: Vec<[u32; 3]> = (0..N * N).filter(|i| i % N + 1 < N && i / N + 1 < N).flat_map(|i| [[i, i + 1, i + N], [i + 1, i + N + 1, i + N]]).collect();
        let f = Faces::new(&made, &tris);
        let mut x = made.clone();
        x[40].z = 0.01;
        let raw = Faces { one: Vec::new(), next: Vec::new(), ..f.clone() };
        let most = |f: &Faces| f.ways(&x).iter().zip(&f.made).map(|(a, b)| between(*b, *a).norm()).fold(0.0, f32::max);
        assert!(most(&raw) > 0.15 && most(&f) < 0.6 * most(&raw), "{} {}", most(&f), most(&raw));
        let on_edge: Vec<V3> = made.iter().map(|p| v3(p.x, 0.0, p.y)).collect();
        assert!(f.ways(&on_edge).iter().all(|n| n.normalized().y < -0.999));
    }

    #[test]
    fn the_shortest_turn_leads_there() {
        let (a, b) = (v3(0.3, -0.8, 0.5).normalized(), v3(-0.2, -0.4, 0.9).normalized());
        assert!((turn(a, between(a, b)) - b).norm() < 1e-4);
        assert_eq!(between(a, a), V3::ZERO);
    }

    #[test]
    fn no_slope_is_read_from_flat_bytes() {
        assert_eq!(slopes(&flat(16)), Slopes::default());
        assert_eq!(slopes(&[0, 0x3C, 255, 1, 128, 128, 128, 128])[0], [0.5, -0.5]);
    }
}
