//! An untied string bikini top: while a mod wants it, its points leave her and fall as cloth, and end up lying in front of her
//! the way the floor model of the same top does, which can then take its place. All in the space of her bones, where she looks
//! along y and z is up; what she goes and turns in the world is taken back off the cloth, so it stays where it falls.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};

use ogc::math::{V3, v3};

use crate::garment::Geometry;
use crate::lid::{Words, as_made, words};
use crate::wear::Worn;
use crate::world::Goes;

/// Whether a mod wants it on the floor.
pub static WANT: AtomicBool = AtomicBool::new(false);
/// Whether she wears one that can be.
pub static HAS: AtomicBool = AtomicBool::new(false);
/// How far the floor is under her middle, mm.
pub static DOWN: AtomicI32 = AtomicI32::new(1000);

/// For Immersive Undress: `on` 1 lets the untied top fall, 0 puts it back on her, below 0 only asks. `down`: how far the
/// floor is under her middle, mm; 0 leaves it. 1 when there is a top that can fall.
#[unsafe(no_mangle)]
pub extern "system" fn ogc_cloth_drop(on: i32, down: i32) -> i32 {
    if (300..2000).contains(&down) { DOWN.store(down, Relaxed) }
    if on >= 0 { WANT.store(on > 0, Relaxed) }
    HAS.load(Relaxed) as i32
}

/// Round her from the front, farther than this is the knot at the back.
const BACK: f32 = 2.3;
const STEP: f32 = 1.0 / 120.0;
const GRAVITY: f32 = 9.81;
/// The air takes this share of the speed, a second.
const AIR: f32 = 2.5;
const ROUNDS: usize = 8;
/// How fast it comes off her, forwards.
const OFF: f32 = 0.55;
/// Where its middle comes to lie, in front of her feet, and as far above the floor as the floor model.
const AHEAD: f32 = 0.4;
const LIFT: f32 = 0.015;
/// From the fall to the shape of the floor model, seconds.
const SETTLES: [f32; 2] = [0.65, 1.05];
/// Her trunk and legs as one upright oval the cloth stays out of: half width and half depth.
const TRUNK: [f32; 2] = [0.15, 0.11];

/// The drawables of the string tops seen as the game has them. Brought to a smaller size one no longer looks like a string top.
static KNOWN: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// To be told of every garment before its size is changed.
pub fn seen(drawables: &[usize], made: &[V3], tris: &[[u32; 3]]) {
    if is_top(made, tris) && let Ok(mut known) = KNOWN.lock() {
        drawables.iter().for_each(|d| if !known.contains(d) { known.push(*d) });
    }
}

/// Whether this is a string top, at whatever size.
pub fn is_one(drawables: &[usize], made: &[V3], tris: &[[u32; 3]]) -> bool {
    KNOWN.lock().is_ok_and(|known| drawables.iter().any(|d| known.contains(d))) || is_top(made, tris)
}

/// Asked several times for each garment she wears, and it takes a while: what was found stays known by the shape.
pub fn is_top(made: &[V3], tris: &[[u32; 3]]) -> bool {
    static SEEN: Mutex<BTreeMap<u64, bool>> = Mutex::new(BTreeMap::new());
    let shape = made.iter().flat_map(|p| [p.x, p.y, p.z]).map(f32::to_bits).chain(tris.iter().flatten().copied());
    let shape = crate::recall::number(shape.map(u64::from));
    if let Some(is) = SEEN.lock().ok().and_then(|s| s.get(&shape).copied()) { return is }
    let is = looks_so(made, tris);
    if let Ok(mut seen) = SEEN.lock() {
        if seen.len() > 4096 { seen.clear() }
        seen.insert(shape, is);
    }
    is
}

fn looks_so(made: &[V3], tris: &[[u32; 3]]) -> bool {
    let points: Vec<[f32; 3]> = made.iter().map(|p| [p.x, p.y, p.z]).collect();
    crate::fit::Fit::new(&points, tris, 0.5).shrink > 0.0
}

/// Angle round her from the front, and distance, of a point as made.
fn round(p: V3, yc: f32) -> (f32, f32) {
    let ahead = -(p.y - yc);
    (p.x.atan2(ahead), p.x.hypot(ahead))
}

/// The points at the same place, as one each.
fn weld(made: &[V3]) -> Vec<usize> {
    let mut first = HashMap::new();
    made.iter().enumerate().map(|(i, p)| *first.entry([p.x, p.y, p.z].map(|v| (v * 1e4).round() as i32)).or_insert(i)).collect()
}

/// Which faces are the knot: whole pieces that are only at the back, and what reaches over from one side of the back to the
/// other. Untied, neither is there.
pub fn knot(made: &[V3], tris: &[[u32; 3]]) -> Vec<bool> {
    if made.is_empty() { return vec![false; tris.len()] }
    let (lo, hi) = made.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.y), a.1.max(p.y)));
    let angle: Vec<f32> = made.iter().map(|p| round(*p, (lo + hi) / 2.0).0).collect();
    let mut of = weld(made);
    fn root(of: &mut [usize], mut i: usize) -> usize {
        while of[i] != i { of[i] = of[of[i]]; i = of[i] }
        i
    }
    for t in tris {
        for k in 1..3 {
            let (a, b) = (root(&mut of, t[k] as usize), root(&mut of, t[0] as usize));
            of[a] = b;
        }
    }
    let roots: Vec<usize> = (0..made.len()).map(|i| root(&mut of, i)).collect();
    let front: HashSet<usize> = (0..made.len()).filter(|&i| angle[i].abs() <= BACK).map(|i| roots[i]).collect();
    tris.iter().map(|t| {
        let a = t.map(|v| angle[v as usize]);
        !front.contains(&roots[t[0] as usize]) || a.iter().fold(f32::MIN, |m, v| m.max(*v)) - a.iter().fold(f32::MAX, |m, v| m.min(*v)) > std::f32::consts::PI
    }).collect()
}

/// The knot's faces of the worn top, at every distance, to be left undrawn while it is off her. Empty without such a top.
pub fn of(worn: &Worn) -> Vec<(Geometry, Words)> {
    let mut out = Vec::new();
    for s in worn.cloth.iter().chain(&worn.skin).filter(|s| is_one(&s.drawables, &s.made, &s.tris)) {
        for (p, made) in s.parts.iter().zip(&s.places) {
            let Some(b) = crate::mem::bytes(p.at.meshlets, p.at.meshlets_len) else { continue };
            let b = as_made(p.at.meshlets, b);
            let Some(tris) = crate::wear::faces(&b, made.len()) else { continue };
            if let Some(w) = words(&b, &knot(made, &tris)).filter(|w| !w.is_empty()) { out.push((p.at.clone(), w)) }
        }
    }
    out
}

/// Where the points of the string top's meshes are.
pub fn tops(worn: &Worn) -> Vec<usize> {
    worn.cloth.iter().chain(&worn.skin).filter(|s| is_one(&s.drawables, &s.made, &s.tris)).flat_map(|s| s.parts.iter().map(|p| p.at.points)).collect()
}

pub fn has(worn: &Worn) -> bool {
    worn.cloth.iter().chain(&worn.skin).any(|s| is_one(&s.drawables, &s.made, &s.tris))
}

/// What of one top is worked out once: which points are its own, how they hang together, and where each lies in the end.
pub struct Untie {
    /// Its points among all clothes and then the skin.
    pub points: Vec<u32>,
    /// Of each near mesh that follows it: which one.
    pub near: Vec<usize>,
    /// Between its points, by number in `points`, and how stiff.
    links: Vec<(u32, u32, f32)>,
    /// How a point as made goes to the floor.
    flat: Flat,
    /// Those of `points`, laid out.
    laid: Vec<V3>,
    /// Those of `points`, as made.
    made: Vec<V3>,
}

#[derive(Clone, Copy)]
struct Flat {
    yc: f32,
    r0: f32,
    zmid: f32,
    low: f32,
}

impl Flat {
    /// Across, up her body and over the floor, as the floor model was unrolled.
    fn raw(&self, p: V3) -> V3 {
        let (a, r) = round(p, self.yc);
        let (x, y) = (self.r0 * a, p.z - self.zmid);
        let crumple = 0.004 * ((1.0 + (x * 31.0 + y * 23.0).sin()) + (1.0 + (x * 24.0 - y * 41.0 + 2.0).sin()));
        v3(x, y, (r - self.r0).max(0.0) * 0.8 + crumple)
    }

    /// Where a point as made comes to lie, from her feet.
    fn at(&self, p: V3) -> V3 {
        let q = self.raw(p);
        v3(-q.x, AHEAD - q.y, LIFT + (q.z - self.low).max(0.0))
    }
}

impl Untie {
    /// `made`: all clothes and then the skin. `tris`: the faces of the top, by those numbers. `near`: of each near mesh, the
    /// first point it follows.
    pub fn new(made: &[V3], points: Vec<u32>, tris: &[[u32; 3]], near: &[u32]) -> Option<Untie> {
        if points.is_empty() { return None }
        let own: Vec<V3> = points.iter().map(|&v| made[v as usize]).collect();
        let number: HashMap<u32, u32> = points.iter().enumerate().map(|(i, &v)| (v, i as u32)).collect();
        let tris: Vec<[u32; 3]> = tris.iter().filter_map(|t| Some([*number.get(&t[0])?, *number.get(&t[1])?, *number.get(&t[2])?])).collect();
        let cut = knot(&own, &tris);
        let (mut lo, mut hi) = (v3(f32::MAX, f32::MAX, f32::MAX), v3(f32::MIN, f32::MIN, f32::MIN));
        for p in &own {
            lo = v3(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
            hi = v3(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
        }
        let yc = (lo.y + hi.y) / 2.0;
        let mut radius: Vec<f32> = own.iter().map(|p| round(*p, yc).1).collect();
        radius.sort_unstable_by(f32::total_cmp);
        let mut flat = Flat { yc, r0: radius[radius.len() / 2], zmid: (lo.z + hi.z) / 2.0, low: 0.0 };
        flat.low = own.iter().map(|p| flat.raw(*p).z).fold(f32::MAX, f32::min);

        let same = weld(&own);
        let mut next: Vec<HashSet<u32>> = vec![HashSet::new(); own.len()];
        let mut links = HashMap::new();
        for (i, &s) in same.iter().enumerate() {
            if s != i { links.insert((s as u32, i as u32), 1.0); }
        }
        for (t, _) in tris.iter().zip(&cut).filter(|t| !*t.1) {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let (a, b) = (same[a as usize] as u32, same[b as usize] as u32);
                if a == b { continue }
                links.insert((a.min(b), a.max(b)), 1.0);
                next[a as usize].insert(b);
                next[b as usize].insert(a);
            }
        }
        // Points two edges apart keep their distance a little, or it falls into a ball.
        for around in &next {
            for &a in around {
                for &b in around {
                    if a < b { links.entry((a, b)).or_insert(0.08); }
                }
            }
        }
        let mut links: Vec<(u32, u32, f32)> = links.into_iter().map(|((a, b), s)| (a, b, s)).collect();
        links.sort_unstable_by_key(|l| (l.0, l.1));
        let near = near.iter().enumerate().filter(|n| number.contains_key(n.1)).map(|n| n.0).collect();
        let laid = own.iter().map(|p| flat.at(*p)).collect();
        Some(Untie { points, near, links, flat, laid, made: own })
    }

    /// Where a point of a near mesh, as made, comes to lie.
    pub fn laid_near(&self, p: V3) -> V3 {
        self.flat.at(p)
    }

    pub fn laid(&self) -> &[V3] {
        &self.laid
    }
}

/// A top on its way down.
pub struct Fall {
    t: f32,
    left: f32,
    at: Vec<V3>,
    was: Vec<V3>,
    rest: Vec<f32>,
    /// Where it was when it came off, and where it goes; both stay put in the world.
    from: Vec<V3>,
    to: Vec<V3>,
    /// The same of the near meshes.
    near: Vec<(Vec<V3>, Vec<V3>)>,
    floor: f32,
}

/// The turn round the upright axis that takes `made` closest to `posed`.
fn turn(made: &[V3], posed: &[V3]) -> f32 {
    let middle = |p: &[V3]| p.iter().fold(V3::ZERO, |a, p| a + *p) / p.len().max(1) as f32;
    let (a, b) = (middle(made), middle(posed));
    let (sin, cos) = made.iter().zip(posed).fold((0.0, 0.0), |s, (m, p)| {
        let (m, p) = (*m - a, *p - b);
        (s.0 + m.x * p.y - m.y * p.x, s.1 + m.x * p.x + m.y * p.y)
    });
    f32::atan2(sin, cos)
}

fn carry(p: &mut V3, goes: &Goes, dt: f32) {
    let v = goes.at(*p);
    *p = *p - v * dt;
}

impl Fall {
    /// `posed`: the top's points where they are on her. `near`: of each of `untie.near`, its points posed and laid. `feet`: the
    /// middle of her soles.
    pub fn new(untie: &Untie, posed: Vec<V3>, near: Vec<(Vec<V3>, Vec<V3>)>, feet: V3) -> Fall {
        let rest = untie.links.iter().map(|l| (posed[l.0 as usize] - posed[l.1 as usize]).norm()).collect();
        // Which way she faces, by how the top is turned against how it was made: clips turn her within her own space.
        let turned = turn(&untie.made, &posed) - std::f32::consts::PI;
        let (sin, cos) = turned.sin_cos();
        let round = |p: V3| v3(p.x * cos - p.y * sin, p.x * sin + p.y * cos, p.z);
        let to = untie.laid.iter().map(|p| round(*p) + feet).collect();
        let near = near.into_iter().map(|(from, laid)| (from, laid.into_iter().map(|p| round(p) + feet).collect())).collect();
        let was = posed.iter().map(|p| *p - round(v3(0.0, OFF * STEP, 0.0))).collect();
        Fall { t: 0.0, left: 0.0, at: posed.clone(), was, rest, from: posed, to, near, floor: feet.z + LIFT }
    }

    pub fn step(&mut self, untie: &Untie, dt: f32, goes: Goes) {
        let dt = dt.clamp(0.0, 0.1);
        self.t += dt;
        self.at.iter_mut().chain(&mut self.was).chain(&mut self.from).chain(&mut self.to).for_each(|p| carry(p, &goes, dt));
        self.near.iter_mut().flat_map(|n| n.0.iter_mut().chain(&mut n.1)).for_each(|p| carry(p, &goes, dt));
        if self.t > SETTLES[1] { return }
        self.left += dt;
        while self.left >= STEP {
            self.left -= STEP;
            let keep = 1.0 - AIR * STEP;
            for (x, was) in self.at.iter_mut().zip(&mut self.was) {
                let v = (*x - *was) * keep;
                *was = *x;
                *x = *x + v - v3(0.0, 0.0, GRAVITY * STEP * STEP);
            }
            for _ in 0..ROUNDS {
                for (l, &rest) in untie.links.iter().zip(&self.rest) {
                    let (a, b) = (l.0 as usize, l.1 as usize);
                    let d = self.at[b] - self.at[a];
                    let long = d.norm();
                    if long < 1e-6 { continue }
                    let by = d * (0.5 * l.2 * (long - rest) / long);
                    self.at[a] = self.at[a] + by;
                    self.at[b] = self.at[b] - by;
                }
            }
            for (x, was) in self.at.iter_mut().zip(&mut self.was) {
                // Out of her, and on the floor, where it does not slide far.
                let (w, d) = (x.x / TRUNK[0], x.y / TRUNK[1]);
                let r = w.hypot(d);
                if r < 1.0 && r > 1e-4 { (x.x, x.y) = (x.x / r, x.y / r) }
                if x.z < self.floor {
                    x.z = self.floor;
                    (was.x, was.y) = (x.x - (x.x - was.x) * 0.6, x.y - (x.y - was.y) * 0.6);
                }
            }
        }
    }

    fn share(&self) -> f32 {
        let t = ((self.t - SETTLES[0]) / (SETTLES[1] - SETTLES[0])).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// The top's points now.
    pub fn points(&self) -> Vec<V3> {
        let w = self.share();
        self.at.iter().zip(&self.to).map(|(a, b)| *a + (*b - *a) * w).collect()
    }

    /// Those of near mesh `i`, which follow the coarse ones by `of`, as numbers in `untie.points`.
    pub fn near(&self, i: usize, of: impl Iterator<Item = ([usize; 3], [f32; 3])>) -> Vec<V3> {
        let w = self.share();
        let (from, to) = &self.near[i];
        of.zip(from.iter().zip(to)).map(|((v, by), (from, to))| {
            let moved = (0..3).fold(V3::ZERO, |m, k| m + (self.at[v[k]] - self.from[v[k]]) * by[k]);
            let a = *from + moved;
            let mut q = a + (*to - a) * w;
            q.z = q.z.max(self.floor);
            q
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A band round her at her chest, front and back, with its knot apart behind.
    fn band() -> (Vec<V3>, Vec<[u32; 3]>) {
        let n = 24;
        let mut p = Vec::new();
        for i in 0..n {
            let a = (i as f32 / n as f32) * std::f32::consts::TAU - std::f32::consts::PI;
            for z in [0.25, 0.28] { p.push(v3(0.15 * a.sin(), -0.15 * a.cos(), z)) }
        }
        let mut t = Vec::new();
        for i in 0..n as u32 - 1 {
            let k = i * 2;
            t.push([k, k + 2, k + 1]);
            t.push([k + 1, k + 2, k + 3]);
        }
        let k = p.len() as u32;
        p.extend([v3(0.0, 0.16, 0.25), v3(0.02, 0.16, 0.25), v3(0.0, 0.16, 0.28)]);
        t.push([k, k + 1, k + 2]);
        (p, t)
    }

    #[test]
    fn the_knot_is_the_piece_behind() {
        let (p, t) = band();
        let cut = knot(&p, &t);
        assert!(cut[t.len() - 1]);
        assert!(!cut[t.len() / 2]);
    }

    #[test]
    fn it_ends_flat_in_front_of_her_and_stays_there_while_she_walks() {
        let (p, t) = band();
        let points: Vec<u32> = (0..p.len() as u32).collect();
        let untie = Untie::new(&p, points, &t, &[]).unwrap();
        let feet = v3(0.0, 0.0, -1.0);
        let posed: Vec<V3> = p.iter().map(|q| v3(-q.x, -q.y, q.z)).collect();
        // Turned right round by a clip, it lies the other way.
        let mut other = Fall::new(&untie, p.clone(), Vec::new(), feet);
        for _ in 0..90 { other.step(&untie, 1.0 / 60.0, Goes::default()) }
        let behind: f32 = other.points().iter().map(|q| q.y).sum::<f32>() / p.len() as f32;
        assert!((behind + 0.4).abs() < 0.05, "{behind}");
        let mut fall = Fall::new(&untie, posed, Vec::new(), feet);
        for _ in 0..30 { fall.step(&untie, 1.0 / 60.0, Goes::default()) }
        assert!(fall.points().iter().all(|q| q.z >= -1.0 && q.z < 0.28 && q.x.is_finite()));
        for _ in 0..60 { fall.step(&untie, 1.0 / 60.0, Goes::default()) }
        let lies = fall.points();
        assert!(lies.iter().all(|q| q.z < -0.9), "{lies:?}");
        let ahead: f32 = lies.iter().map(|q| q.y).sum::<f32>() / lies.len() as f32;
        assert!((ahead - 0.4).abs() < 0.05, "{ahead}");
        fall.step(&untie, 0.1, Goes { v: v3(0.0, 1.0, 0.0), w: 0.0 });
        assert!((fall.points()[0].y - (lies[0].y - 0.1)).abs() < 1e-4);
    }
}
