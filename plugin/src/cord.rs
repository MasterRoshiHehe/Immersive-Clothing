//! The string between the two cups of a bikini top is taut: it goes straight from one to the other, and only skin in front of that
//! line holds it out. In the game it hangs on the skin's bones and follows her down between the breasts instead. Found by shape
//! alone: cut upright, the garment is narrow in the middle, stays so to both sides, and then gets wide at a cup.
use ogc::math::V3;

use crate::bones::Aff;
use crate::straps::{Cut, cuts, middle};

/// As made: cut every so many metres from the middle on, no further out than that.
const STEP: f32 = 0.004;
const OUT: usize = 25;
/// How high its middle is.
const UP: [f32; 2] = [0.12, 0.36];
/// Wider than this in the middle it is no string. A cut so many times as wide, and a little more, is one of a cup.
const WIDE: f32 = 0.020;
const CUP: [f32; 2] = [1.6, 0.003];
/// From one cut to the next it goes up or down no more than this.
const ASIDE: f32 = 0.012;
/// So many cuts at least.
const LEAST: usize = 5;
/// Its points are this near to its middle, over half of its width.
const NEXT: f32 = 0.002;
/// Its middle stays this far in front of the skin.
const OVER: f32 = 0.004;
/// Within this from a cup it goes over from the shape it has there to the one it was made in.
const SOFT: f32 = 0.010;
const FARTHEST: f32 = 0.16;
/// The skin that may be in its way, as made: so far to the sides, and how high.
const SKIN: ([f32; 2], f32, f32) = ([0.06, 0.44], 0.20, 0.05);

/// One string: its cuts from her right to her left, how far along each is from 0 to 1, their middles as made; its points, where
/// among the cuts each is, and how it was made to lie to the middle there.
struct Cord { cuts: Vec<Vec<(u32, u32, f32)>>, along: Vec<f32>, mid: Vec<V3>, points: Vec<(u32, f32, V3)> }

#[derive(Default)]
pub struct Cords {
    all: Vec<Cord>,
    /// By point, whether it is one of them.
    of: Vec<bool>,
    /// The faces of the skin in front.
    skin: Vec<[u32; 3]>,
}

/// To her left becomes up, so that level cuts are upright ones.
fn turned(p: V3) -> V3 {
    V3 { x: p.z, y: p.y, z: p.x }
}

/// `v` turned the way that takes `from` to `to`, both of length 1.
fn turn(v: V3, from: V3, to: V3) -> V3 {
    let (axis, c) = (from.cross(to), from.dot(to));
    if c < -0.5 { return v }
    v * c + axis.cross(v) + axis * (axis.dot(v) / (1.0 + c))
}

/// Of places from `0` to `1` the way over all of them that a taut string takes, held at both ends.
fn taut(at: &[f32], up: &[f32]) -> Vec<f32> {
    let mut line: Vec<usize> = Vec::new();
    for i in 0..at.len() {
        while let [.., a, b] = line[..] {
            if (up[b] - up[a]) * (at[i] - at[a]) <= (up[i] - up[a]) * (at[b] - at[a]) { line.pop(); } else { break }
        }
        line.push(i);
    }
    let mut out = up.to_vec();
    for w in line.windows(2) {
        (w[0]..=w[1]).for_each(|i| out[i] = up[w[0]] + (up[w[1]] - up[w[0]]) * (at[i] - at[w[0]]) / (at[w[1]] - at[w[0]]).max(1e-6));
    }
    out
}

impl Cord {
    fn new(made: &[V3], side: &[V3], tris: &[[u32; 3]], stays: &impl Fn(usize) -> bool) -> Vec<Cord> {
        let at = |k: i32| cuts(side, tris, k as f32 * STEP + 1e-5);
        at(0).into_iter().filter(|c| c.wide < WIDE && c.wide > 5e-4 && (UP[0]..UP[1]).contains(&c.mid.x)).filter_map(|first| {
            let most = first.wide * CUP[0] + CUP[1];
            // To one side, until there is a cup.
            let go = |way: i32| -> Option<Vec<Cut>> {
                let (mut out, mut last) = (Vec::new(), (first.mid, first.wide));
                for k in 1..=OUT as i32 {
                    let near: Vec<Cut> = at(k * way).into_iter().filter(|c| (c.mid.x - last.0.x).hypot(c.mid.y - last.0.y) < ASIDE + if c.wide > most { 0.5 * c.wide } else { 0.0 }).collect();
                    if near.iter().any(|c| c.wide > most) { return Some(out) }
                    let c = near.into_iter().min_by(|a, b| (a.mid - last.0).norm().total_cmp(&(b.mid - last.0).norm()))?;
                    last = (c.mid, c.wide);
                    out.push(c);
                }
                None
            };
            let (mut all, left) = (go(-1)?, go(1)?);
            all.reverse();
            let (from, wide) = (-(all.len() as f32), all.iter().chain(&left).map(|c| c.wide).fold(first.wide, f32::max));
            all.push(Cut { at: first.at.clone(), ..first });
            all.extend(left);
            if all.len() < LEAST { return None }
            let mid: Vec<V3> = all.iter().map(|c| middle(made, &c.at)).collect();
            let mut along = vec![0.0];
            mid.windows(2).for_each(|w| along.push(along[along.len() - 1] + (w[1] - w[0]).norm()));
            let long = along[along.len() - 1].max(1e-6);
            along.iter_mut().for_each(|a| *a /= long);
            let points = (0..made.len()).filter(|v| !stays(*v)).filter_map(|v| {
                let k = (made[v].x - 1e-5) / STEP - from;
                if !(0.0..=(mid.len() - 1) as f32).contains(&k) { return None }
                let i = (k as usize).min(mid.len() - 2);
                let f = k - i as f32;
                let d = made[v] - (mid[i] * (1.0 - f) + mid[i + 1] * f);
                (d.y.hypot(d.z) < 0.5 * wide + NEXT).then_some((v as u32, k, d))
            }).collect();
            Some(Cord { cuts: all.into_iter().map(|c| c.at).collect(), along, mid, points })
        }).collect()
    }

    /// Where the middles go, seen from the ribcage. `x`: the garment, `front`: how far back the foremost skin is at a place.
    fn way(&self, was: &[V3], front: impl Fn(f32, f32) -> Option<f32>) -> Vec<V3> {
        let (a, b) = (was[0], was[was.len() - 1]);
        let mut to: Vec<V3> = self.along.iter().map(|t| a + (b - a) * *t).collect();
        let last = to.len() - 1;
        let need: Vec<f32> = to.iter().enumerate().map(|(i, p)| if i == 0 || i == last { -p.y } else { front(p.x, p.z).map_or(-p.y, |y| (OVER - y).max(-p.y)) }).collect();
        to.iter_mut().zip(taut(&self.along, &need)).for_each(|(p, y)| p.y = -y);
        to
    }
}

/// Which way a line of places goes at each of them.
fn ways(p: &[V3]) -> Vec<V3> {
    (0..p.len()).map(|i| (p[(i + 1).min(p.len() - 1)] - p[i.saturating_sub(1)]).normalized()).collect()
}

impl Cords {
    /// `made`, `tris`: the garment. `stays`: what the game moves by itself. `skin`, `faces`: her trunk.
    pub fn new(made: &[V3], tris: &[[u32; 3]], stays: impl Fn(usize) -> bool, skin: &[V3], faces: &[[u32; 3]]) -> Cords {
        let all = Cord::new(made, &made.iter().map(|p| turned(*p)).collect::<Vec<_>>(), tris, &stays);
        let (up, aside, back) = SKIN;
        let near = |v: &u32| { let p = skin[*v as usize]; p.x.abs() < aside && p.y < back && (up[0]..up[1]).contains(&p.z) };
        let skin = if all.is_empty() { Vec::new() } else { faces.iter().filter(|t| t.iter().all(near)).copied().collect() };
        let mut of = vec![false; if all.is_empty() { 0 } else { made.len() }];
        all.iter().flat_map(|c| &c.points).for_each(|p| of[p.0 as usize] = true);
        Cords { all, of, skin }
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// How many points each has.
    pub fn count(&self) -> Vec<usize> {
        self.all.iter().map(|c| c.points.len()).collect()
    }

    /// Whether a point is one of a string.
    pub fn has(&self, v: usize) -> bool {
        self.of.get(v).copied().unwrap_or(false)
    }

    /// `chest`: from the shape as made to the pose, of the ribcage. `x`: the garment in the pose. `skin`: a point of the skin there.
    pub fn pull(&self, chest: &Aff, x: &mut [V3], skin: impl Fn(usize) -> V3) {
        let Some(back) = chest.inverse().filter(|_| !self.all.is_empty()) else { return };
        let faces: Vec<[V3; 3]> = self.skin.iter().map(|t| t.map(|v| back.point(skin(v as usize)))).collect();
        // The foremost place of the skin there.
        let front = |px: f32, pz: f32| faces.iter().filter_map(|[a, b, c]| {
            if px < a.x.min(b.x).min(c.x) || px > a.x.max(b.x).max(c.x) || pz < a.z.min(b.z).min(c.z) || pz > a.z.max(b.z).max(c.z) { return None }
            let area = (b.x - a.x) * (c.z - a.z) - (b.z - a.z) * (c.x - a.x);
            if area.abs() < 1e-10 { return None }
            let v = ((px - a.x) * (c.z - a.z) - (pz - a.z) * (c.x - a.x)) / area;
            let w = ((b.x - a.x) * (pz - a.z) - (b.z - a.z) * (px - a.x)) / area;
            (v >= -1e-4 && w >= -1e-4 && v + w <= 1.0002).then(|| a.y + (b.y - a.y) * v + (c.y - a.y) * w)
        }).reduce(f32::min);
        for c in &self.all {
            let was: Vec<V3> = c.cuts.iter().map(|k| back.point(middle(x, k))).collect();
            let to = c.way(&was, front);
            if to.iter().chain(&was).any(|p| !p.is_finite()) { continue }
            let (from_way, to_way, last) = (ways(&c.mid), ways(&to), to.len() - 1);
            let new: Vec<V3> = c.points.iter().map(|&(v, k, d)| {
                let i = (k as usize).min(last - 1);
                let f = k - i as f32;
                let p = back.point(x[v as usize]);
                let mix = |all: &[V3]| all[i] * (1.0 - f) + all[i + 1] * f;
                let by = mix(&to) - mix(&was);
                let clean = mix(&to) + turn(d, from_way[i], to_way[i]) * (1.0 - f) + turn(d, from_way[i + 1], to_way[i + 1]) * f;
                let s = (k.min(last as f32 - k) * STEP / SOFT).clamp(0.0, 1.0);
                let s = s * s * (3.0 - 2.0 * s);
                let by = (p + by) * (1.0 - s) + clean * s - p;
                p + by * (FARTHEST / by.norm().max(FARTHEST))
            }).collect();
            c.points.iter().zip(new).filter(|n| n.1.is_finite()).for_each(|(p, new)| x[p.0 as usize] = chest.point(new));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    const STILL: Aff = Aff { m: [V3 { x: 1.0, y: 0.0, z: 0.0 }, V3 { x: 0.0, y: 1.0, z: 0.0 }, V3 { x: 0.0, y: 0.0, z: 1.0 }], t: V3 { x: 0.0, y: 0.0, z: 0.0 } };

    /// Two triangles with a string of 6 mm between their lower inner corners, 4 cm to each side of the middle.
    fn bikini(string: bool, deep: impl Fn(f32) -> f32) -> (Vec<V3>, Vec<[u32; 3]>) {
        let (mut p, mut t) = (Vec::new(), Vec::new());
        for i in -50..=50i32 {
            let x = i as f32 * 0.002;
            let a = x.abs();
            let high = if a <= 0.04 { 0.006 } else { 0.006 + 1.5 * (a - 0.04) };
            for h in [0.0, 1.0] { p.push(v3(x, deep(x), 0.20 + h * high)) }
        }
        for i in 0..100u32 {
            if !string && (40..60).contains(&i) { continue }
            t.extend([[2 * i, 2 * i + 2, 2 * i + 1], [2 * i + 2, 2 * i + 3, 2 * i + 1]]);
        }
        (p, t)
    }

    /// Skin between the breasts, `deep` at each place.
    fn skin(deep: impl Fn(f32) -> f32) -> (Vec<V3>, Vec<[u32; 3]>) {
        let p = (0..31).flat_map(|i| (0..21).map(move |j| (i, j))).map(|(i, j)| { let x = -0.15 + 0.01 * i as f32; v3(x, deep(x), 0.10 + 0.01 * j as f32) }).collect();
        let t = (0..30u32).flat_map(|i| (0..20u32).flat_map(move |j| { let a = i * 21 + j; [[a, a + 21, a + 1], [a + 21, a + 22, a + 1]] })).collect();
        (p, t)
    }

    /// Breasts at 6 cm to both sides, and a gap 5 cm deep.
    fn gap(x: f32) -> f32 {
        -0.10 - 0.05 * (x.abs() / 0.06).min(1.0).powi(2)
    }

    #[test]
    fn a_string_that_followed_the_skin_goes_straight() {
        let ((made, tris), (s, faces)) = (bikini(true, |_| -0.12), skin(gap));
        let c = Cords::new(&made, &tris, |_| false, &s, &faces);
        assert_eq!(c.all.len(), 1);
        // In the pose it lies on the skin, and goes up in the middle.
        let mut x: Vec<V3> = made.iter().map(|p| v3(p.x, gap(p.x) - 0.003, p.z + 0.03 * (1.0 - p.x.abs() / 0.04).max(0.0))).collect();
        let was = x.clone();
        c.pull(&STILL, &mut x, |v| s[v]);
        // The first cut that is wider belongs to the cup, a little past its corner.
        let edge = gap(0.044) - 0.003;
        for (v, p) in made.iter().enumerate() {
            if p.x.abs() < 0.025 {
                assert!((x[v].y - edge).abs() < 0.004 && (x[v].z - p.z).abs() < 0.004, "{p:?} at {:?}", x[v]);
            }
            if p.x.abs() > 0.045 { assert_eq!(x[v], was[v], "the cups stay") }
        }
        // No step where it meets a cup.
        for i in 0..100 { assert!((x[2 * i + 2] - x[2 * i]).norm() < 1.5 * (was[2 * i + 2] - was[2 * i]).norm().max(0.002), "torn at {i}") }
    }

    #[test]
    fn skin_in_front_holds_it_out() {
        let ((made, tris), (s, faces)) = (bikini(true, |_| -0.12), skin(|x| -0.14 + 2.0 * x * x));
        let c = Cords::new(&made, &tris, |_| false, &s, &faces);
        let mut x = made.clone();
        c.pull(&STILL, &mut x, |v| s[v]);
        assert!(made.iter().zip(&x).filter(|p| p.0.x.abs() < 0.025).all(|(p, x)| x.y < -0.14 + 2.0 * p.x * p.x - 0.001 && x.y > -0.15));
    }

    #[test]
    fn only_a_string_between_two_cups_is_one() {
        let (s, faces) = skin(gap);
        let n = |g: &(Vec<V3>, Vec<[u32; 3]>)| Cords::new(&g.0, &g.1, |_| false, &s, &faces).all.len();
        assert_eq!(n(&bikini(false, gap)), 0, "open in the middle");
        // A band as wide all around, and a bandeau.
        for high in [0.006, 0.08] {
            let mut band = bikini(true, gap);
            (0..101).for_each(|i| band.0[2 * i + 1].z = 0.20 + high);
            assert_eq!(n(&band), 0, "{high}");
        }
    }

    #[test]
    fn it_turns_with_her() {
        let ((made, tris), (s, faces)) = (bikini(true, |_| -0.12), skin(gap));
        let c = Cords::new(&made, &tris, |_| false, &s, &faces);
        let her = Aff { m: [v3(0.0, 1.0, 0.0), v3(-1.0, 0.0, 0.0), v3(0.0, 0.0, 1.0)], t: v3(5.0, 6.0, 7.0) };
        let pose = |p: &V3| v3(p.x, gap(p.x), p.z);
        let mut x: Vec<V3> = made.iter().map(pose).collect();
        let mut y: Vec<V3> = made.iter().map(|p| her.point(pose(p))).collect();
        c.pull(&STILL, &mut x, |v| s[v]);
        c.pull(&her, &mut y, |v| her.point(s[v]));
        assert!(x.iter().zip(&y).all(|(x, y)| (her.point(*x) - *y).norm() < 1e-4));
    }
}
