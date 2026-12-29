//! What is worn over another garment. Its size makes it tighter or looser, but never tighter than what lies under it, and
//! where it was made inside of that it comes out. The inner garment alone says how her skin is pressed.
//!
//! Around her, by angle and height, one way for all of its cloth: a lining keeps its distance from the outside, over seams
//! and levels of detail alike.
use ogc::math::V3;

use crate::wear::Shape;

/// The middle of her trunk, towards her back.
const MIDDLE: f32 = 0.0;
/// Heights looked at, and the places around her and up.
const UP: [f32; 2] = [-0.16, 0.44];
const A: usize = 64;
const Z: usize = 44;
/// The trunk ends here to the side; from the first on it is less and less of it. The same for its height.
const SIDE: [f32; 2] = [0.110, 0.190];
const NECK: [f32; 2] = [0.33, 0.41];
/// Cloth further to the side than this is on its way into a sleeve.
const WIDTH: f32 = 0.155;
/// This far off what is under it, it does not go through.
const GAP: f32 = 0.004;
/// What is made deeper in there than this is no cloth to be brought out.
const LID: f32 = 0.030;
/// How much of the room under it is gone at the smallest size, and how much there is more at the biggest.
const TIGHTER: f32 = 0.65;
const LOOSER: f32 = 0.010;
/// It lies further out than another one by this much at least, half of it.
const OVER: f32 = 0.001;
/// The way out of what is under it that is given as made; more than that the solver finds, place by place.
const OUT: f32 = 0.006;
/// From one place of the grid to the next, 14 mm, it comes in by this much at most, so many places far.
const STEEP: f32 = 0.003;
const SPANS: usize = 8;
/// Faces that lie flatter than this close a garment inside and say nothing about its width.
const FLAT: f32 = 0.85;
/// Never moved further than this.
const MOST: f32 = 0.030;

fn soft(from: f32, to: f32, x: f32) -> f32 {
    let x = ((x - from) / (to - from)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Angle and height as a place in the grid, and how far from the middle.
fn at(p: V3) -> (f32, f32, f32) {
    let (x, y) = (p.x, p.y - MIDDLE);
    ((x.atan2(-y) / std::f32::consts::TAU + 0.5) * A as f32, (p.z - UP[0]) / (UP[1] - UP[0]) * (Z - 1) as f32, x.hypot(y))
}

/// How much of a place belongs to the trunk.
fn trunk(p: V3) -> f32 {
    (1.0 - soft(SIDE[0], SIDE[1], p.x.abs())) * (1.0 - soft(NECK[0], NECK[1], p.z))
}

struct Grid(Vec<f32>);

impl Grid {
    fn new() -> Grid { Grid(vec![f32::NAN; A * Z]) }

    fn put(&mut self, p: V3, value: impl Fn(f32) -> Option<f32>, best: fn(f32, f32) -> f32) {
        let (a, z, r) = at(p);
        if p.x.abs() > SIDE[1] || !(0.0..=(Z - 1) as f32).contains(&z) { return }
        let Some(v) = value(r) else { return };
        let at = &mut self.0[z.round() as usize * A + a.round() as usize % A];
        *at = if at.is_nan() { v } else { best(*at, v) };
    }

    fn cloth(&mut self, made: &[V3], tris: &[[u32; 3]], value: impl Fn(V3, f32) -> Option<f32>, best: fn(f32, f32) -> f32) {
        for t in tris {
            let [a, b, c] = t.map(|v| made[v as usize]);
            if (b - a).cross(c - a).z.abs() > FLAT * (b - a).cross(c - a).norm() { continue }
            // As fine as the grid.
            let n = ((a - b).norm().max((b - c).norm()).max((c - a).norm()) / 0.008).ceil().clamp(1.0, 12.0) as usize;
            for i in 0..=n { for j in 0..=n - i {
                let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
                let p = a * u + b * v + c * (1.0 - u - v);
                self.put(p, |r| value(p, r), best);
            } }
        }
    }

    fn near(&self, i: usize, reach: isize) -> impl Iterator<Item = f32> + '_ {
        let (a, z) = ((i % A) as isize, (i / A) as isize);
        (-reach..=reach).flat_map(move |dz| (-reach..=reach).map(move |da| (z + dz, (a + da).rem_euclid(A as isize)))).filter(|p| (0..Z as isize).contains(&p.0)).map(|(z, a)| self.0[z as usize * A + a as usize]).filter(|v| !v.is_nan())
    }

    /// Places without a value take that of the ones beside them, as often as that.
    fn fill(&mut self, times: usize) {
        for _ in 0..times {
            self.0 = (0..A * Z).map(|i| if self.0[i].is_nan() { let (s, n) = self.near(i, 1).fold((0.0, 0), |a, v| (a.0 + v, a.1 + 1)); if n > 0 { s / n as f32 } else { f32::NAN } } else { self.0[i] }).collect();
        }
    }

    fn even(&mut self, times: usize) {
        for _ in 0..times {
            self.0 = (0..A * Z).map(|i| if self.0[i].is_nan() { f32::NAN } else { let (s, n) = self.near(i, 1).fold((0.0, 0), |a, v| (a.0 + v, a.1 + 1)); s / n as f32 }).collect();
        }
    }

    fn get(&self, p: V3) -> Option<f32> {
        let (a, z, _) = at(p);
        let z = z.clamp(0.0, (Z - 1) as f32 - 1e-3);
        let (i, j) = (a.floor() as usize, z.floor() as usize);
        let (u, v) = (a - a.floor(), z - z.floor());
        let one = |i: usize, j: usize| Some(self.0[j * A + i % A]).filter(|v| !v.is_nan());
        Some((one(i, j)? * (1.0 - u) + one(i + 1, j)? * u) * (1.0 - v) + (one(i, j + 1)? * (1.0 - u) + one(i + 1, j + 1)? * u) * v)
    }
}

/// How far out all cloth of a garment goes, by place.
pub struct Way(Grid);

impl Way {
    /// `under`: all that it lies over, in its size, her skin among it.
    pub fn new<'a>(outer: &Shape, size: f32, under: impl Iterator<Item = &'a Shape>) -> Way {
        let (mut below, mut her) = (Grid::new(), Grid::new());
        under.for_each(|s| if s.trunk { &mut her } else { &mut below }.cloth(&s.made, &s.tris, |_, r| Some(r), f32::max));
        // Under a garment her skin is pressed into it; as she was made she would push all of it out.
        below.fill(1);
        below.0.iter_mut().zip(&her.0).filter(|b| b.0.is_nan()).for_each(|(b, h)| *b = *h);
        below.fill(3);
        let mut room = Grid::new();
        // Sleeves and the collar say nothing about it either.
        room.cloth(&outer.made, &outer.tris, |p, r| below.get(p).filter(|_| p.x.abs() < WIDTH && p.z < NECK[0]).map(|b| r - b).filter(|d| *d > -LID), f32::min);
        // A single pocket or button does not decide for its surroundings.
        room.0 = (0..A * Z).map(|i| if room.0[i].is_nan() { f32::NAN } else { let mut n: Vec<f32> = room.near(i, 1).collect(); n.sort_by(f32::total_cmp); n[n.len() / 3] }).collect();
        let mut way = Grid(room.0.iter().map(|d| {
            let (less, more) = (((1.0 - size) / 0.5).clamp(0.0, 1.0), ((size - 1.0) / 0.3).clamp(0.0, 1.0));
            (if *d < GAP { (GAP - *d).min(OUT) } else { -(*d - GAP) * TIGHTER * less } + LOOSER * more).clamp(-MOST, MOST)
        }).collect());
        // Beside a place that has to come out by much the cloth comes along: the most of what is near, then evened out.
        way.fill(4);
        // No ledge where what is under it ends: it spans from there.
        for _ in 0..SPANS { way.0 = (0..A * Z).map(|i| way.near(i, 1).fold(way.0[i], |a, v| a.max(v - STEEP))).collect() }
        way.even(3);
        Way(way)
    }

    pub fn moved(&self, p: V3) -> V3 {
        let (_, z, r) = at(p);
        let share = trunk(p);
        if share <= 0.0 || r < 0.02 || z < 0.0 { return p }
        let Some(by) = self.0.get(p) else { return p };
        let k = by * share / r;
        V3 { x: p.x + p.x * k, y: p.y + (p.y - MIDDLE) * k, z: p.z }
    }
}

/// The garments over her chest from the skin outwards, as made, and whether each lies over another one.
pub fn order(all: &[&Shape]) -> Vec<(usize, bool)> {
    let chest: Vec<usize> = (0..all.len()).filter(|i| all[*i].chest).collect();
    // Nobody wears an open one under a closed one, and its few points in front of her chest may lie deeper than the other's.
    let open: Vec<bool> = (0..all.len()).map(|i| chest.len() > 1 && chest.contains(&i) && crate::open::is_open(&all[i].made, &all[i].tris)).collect();
    let over = |a: usize, b: usize| if open[a] != open[b] { open[a] } else { crate::tent::further_out((&all[a].made, &all[a].tris), (&all[b].made, &all[b].tris)).is_some_and(|by| by > OVER) };
    let mut out: Vec<(usize, usize)> = chest.iter().map(|&a| (chest.iter().filter(|&&b| b != a && over(a, b)).count(), a)).collect();
    out.sort();
    out.into_iter().map(|(n, i)| (i, n > 0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    /// A pipe around her, open in front when `gap` is not 0.
    fn pipe(r: f32, gap: f32) -> Shape {
        let (n, m) = (60, 30);
        let p = |i: usize, j: usize| { let a = gap + (std::f32::consts::TAU - 2.0 * gap) * i as f32 / n as f32; v3(r * a.sin(), -r * a.cos(), -0.1 + 0.4 * j as f32 / m as f32) };
        let made = (0..=m).flat_map(|j| (0..=n).map(move |i| p(i, j))).collect();
        let v = |i: usize, j: usize| (j * (n + 1) + i) as u32;
        let tris = (0..m).flat_map(|j| (0..n).flat_map(move |i| [[v(i, j), v(i + 1, j), v(i, j + 1)], [v(i + 1, j), v(i + 1, j + 1), v(i, j + 1)]])).collect();
        Shape { made, tris, chest: true, ..Default::default() }
    }

    fn off(s: &Shape, w: &Way) -> (f32, f32) {
        let r: Vec<f32> = s.made.iter().filter(|p| p.x.abs() < 0.1).map(|p| w.moved(*p)).map(|p| p.x.hypot(p.y)).collect();
        (r.iter().copied().fold(f32::MAX, f32::min), r.iter().copied().fold(0.0, f32::max))
    }

    #[test]
    fn a_jacket_gets_tighter_or_looser_but_not_through_what_is_under_it() {
        let (top, jacket) = (pipe(0.13, 0.0), pipe(0.15, 0.4));
        let at = |size: f32| off(&jacket, &Way::new(&jacket, size, [&top].into_iter()));
        let (a, b) = at(1.0);
        assert!((a - 0.15).abs() < 1e-3 && (b - 0.15).abs() < 1e-3, "as made it stays: {a} {b}");
        let (a, b) = at(0.5);
        assert!(a > 0.133 && b < 0.142, "tight: {a} {b}");
        let (a, _) = at(1.3);
        assert!(a > 0.159, "loose: {a}");
    }

    #[test]
    fn one_made_inside_of_the_other_comes_out_with_its_lining() {
        let (top, shell, inside) = (pipe(0.14, 0.0), pipe(0.137, 0.4), pipe(0.133, 0.4));
        let mut jacket = shell.clone();
        jacket.tris.extend(inside.tris.iter().map(|t| t.map(|v| v + shell.made.len() as u32)));
        jacket.made.extend(&inside.made);
        let w = Way::new(&jacket, 0.5, [&top].into_iter());
        let ((a, _), (b, _)) = (off(&inside, &w), off(&shell, &w));
        assert!(a > 0.1385 && (b - a - 0.004).abs() < 1.5e-3, "{a} {b}");
    }
}
