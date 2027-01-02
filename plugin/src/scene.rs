//! Skin and clothes as one problem for the solver, and the way back from its answer to the points of the game's meshes.
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ogc::contact::{Body, Cloth, Radii};
use ogc::detect::OVER;
use ogc::math::{V3, v3};
use ogc::mesh::Mesh;
use ogc::solver::{Params, Sim, Stats};
use rayon::prelude::*;

use crate::firm::Firm;
use crate::ride::{Own, hard_of, looks_of, Fine, Held, Rig, Sheets};
use crate::arms::{Arms, Sides};
use crate::bones::{Aff, Rest, Trs, joaat};
use crate::garment::BOX_WORDS;
use crate::cord::Cords;
use crate::cups::Cups;
use crate::hug::Hug;
use crate::edge::Edge;
use crate::press::Press;
use crate::shade::{self, Slopes};
use crate::open::Open;
use crate::tent::Tent;
use crate::wear::{Near, Part, Shape, Worn};

/// Points this close as made are one point.
const WELD: f32 = 2e-5;
/// A point of another level of detail follows the face nearest to it, at most this far away.
const FOLLOW: f32 = 0.03;
/// The near mesh of a piece is at most this far from the middle one.
const NEAR: f32 = 0.01;
/// A move is not taken further than this from where the game has the point.
const MOST: f32 = 0.12;
/// Points closer than this to where the game has them are not caught behind a limb.
const CAUGHT: f32 = 0.008;
/// What ends below this height (as made, the hips are at 0) is a shoe: many points, and nothing over it to cut into.
const SHIN: f32 = -0.7;
/// Made further under the skin than this, a point belongs to a lid: hidden faces that close a neck, a waist or a sleeve on
/// the inside. No cloth to be brought out from there.
const LID: f32 = 0.03;
/// The edge of a lid is hidden too when it was made this far under the skin and the cloth it hangs on is turned inwards.
/// Otherwise it is the hem itself.
const HIDDEN: f32 = 0.006;
/// Skin pushes what is less than about this far under it.
const REACH: f32 = 0.05;
/// Steps from the shape as made to the one of the moment.
const WAY: usize = 30;
/// A pose this much further than the last one, for one update, is a jump: the way there is taken in steps too, but never
/// in more than `LEAPS`. Every step takes as long as an update, and a late answer makes the next jump longer.
const JUMP: f32 = 0.10;
const LEAPS: f32 = 4.0;
/// How far one garment by itself looks for contacts. Two over each other need `Radii::between`.
const ONE_LAYER: f32 = 0.006;
/// `Radii::between` where garments only meet at a hem, as a top and a skirt: more room there presses the lower one into the skin.
const HEM: f32 = 0.007;

/// Answers for the same pose differ a little, which would be seen as trembling. While she stands still an answer is taken
/// over by a smaller share with every update, down to this one; fully once a bone moves this far in one.
const CALM: f32 = 0.2;
const LIVELY: f32 = 0.005;
/// So many updates in one pose until its answers are good.
const SETTLED: f32 = 4.0;

pub fn params(iterations: u32, parts: u32) -> Params {
    let mut p = Params { iterations, gamma_e: 0.1, ..Default::default() };
    p.radii.apart = 0.025;
    p.radii.parts = parts;
    p.radii.worn = true;
    p.radii.between = 0.010;
    p.radii.rq = 0.010;
    p
}

/// How much of the garment most covered lies over or under another one as made, as near as `Radii::between` asks: 0 to 1.
fn covered(made: &[V3], layer: &[u8]) -> f32 {
    let cell = |p: V3| [p.x, p.y, p.z].map(|v| (v / OVER).floor() as i32);
    let mut near = HashMap::<[i32; 3], Vec<usize>>::new();
    made.iter().enumerate().for_each(|(i, p)| near.entry(cell(*p)).or_default().push(i));
    let meets: Vec<bool> = (0..made.len()).into_par_iter().map(|i| {
        let [x, y, z] = cell(made[i]);
        let other = |&o: &usize| layer[o] != layer[i] && (made[o] - made[i]).norm2() < OVER * OVER;
        (0..27).any(|k| near.get(&[x + k % 3 - 1, y + k / 3 % 3 - 1, z + k / 9 - 1]).is_some_and(|c| c.iter().any(other)))
    }).collect();
    let mut count = HashMap::<u8, (f32, f32)>::new();
    for (l, m) in layer.iter().zip(meets) {
        let c = count.entry(*l).or_default();
        *c = (c.0 + m as u8 as f32, c.1 + 1.0);
    }
    count.values().map(|c| c.0 / c.1).fold(0.0, f32::max)
}

pub struct Bone {
    /// From the shape as made to the bone's own space.
    pub undo: Aff,
    pub made: Trs,
}

/// Skin this near to a tight top as made is under it.
const UNDER_TOP: f32 = 0.02;
/// The same for looser cloth.
const UNDER_CLOTH: f32 = 0.06;
/// The layer of a garment that counts as skin.
pub const SUIT: usize = usize::MAX;

/// Cloth that was turned by less than this many radians is lit as it was.
const TURNED: f32 = 0.005;

/// Sleeves lie closer to the arm than this as made.
const SLEEVE: f32 = 0.03;

const STAYS: ([u32; 3], [f32; 3]) = ([0; 3], [0.0; 3]);

pub type Hang = Vec<[(u16, f32); 8]>;

/// The points of one mesh that are ours to move: for each, the points of the scene it follows and how much, or `STAYS`.
pub struct Target {
    pub part: Part,
    pub layer: usize,
    of: Vec<([u32; 3], [f32; 3])>,
    places: Vec<V3>,
    /// The bones of its points and the slopes of their shares. Empty: it is lit as the game has it.
    hang: Hang,
    slopes: Vec<Slopes>,
    /// Its bones where they are not those of what it follows. Empty: they are, or are not known.
    apart: Hang,
}

impl Target {
    /// A point of the scene it follows.
    pub fn on(&self) -> Option<usize> {
        self.of.iter().find(|o| o.1 != [0.0; 3]).map(|o| o.0[0] as usize)
    }

    /// Whether the way its points look is ours to say.
    pub fn looks(&self) -> bool {
        !self.hang.is_empty()
    }

    /// Which way each point is to look, for slopes that are flat: as it was made to beside the cloth around it, which now looks
    /// another way.
    pub fn look(&self, (m, turns): (&[Aff], &[V3])) -> Vec<u32> {
        let Some(look) = self.part.look.as_ref().filter(|_| self.looks()) else { return Vec::new() };
        let a = bend(m, &self.hang);
        look.words.par_iter().enumerate().with_min_len(1024).map(|(k, w)| {
            let (on, share) = self.of[k];
            if self.part.loose[k] { return *w }
            let by = (0..3).filter(|i| share[*i] > 0.0).fold(V3::ZERO, |b, i| b + turns.get(on[i] as usize).copied().unwrap_or(V3::ZERO) * share[i]);
            // What nothing is known of is lit as the game does it.
            let slopes = if share == [0.0; 3] { self.slopes.get(k).copied().unwrap_or_default() } else { Slopes::default() };
            if by.norm() < TURNED && slopes == Slopes::default() { return *w }
            let [n, t] = shade::posed(m, &a[k], &self.hang[k], &slopes, self.places[k], *w).map(|v| shade::turn(v, by));
            shade::unposed(*w, &a[k], n, t)
        }).collect()
    }

    /// The slopes that go with it: flat ones, but the game's own for the points it moves itself.
    pub fn flat(&self) -> Option<Vec<u8>> {
        let (_, own) = self.part.look.as_ref().filter(|_| self.looks())?.slopes.as_ref()?;
        let size = own.len() / self.places.len();
        let flat = shade::flat(size);
        Some(own.chunks_exact(size).zip(&self.part.loose).flat_map(|(o, loose)| if *loose { o } else { &flat[..] }).copied().collect())
    }

    /// `by`: how far each point of the scene went.
    pub fn pack(&self, by: impl Fn(usize) -> V3) -> (Vec<u64>, usize) {
        self.pack_turned(by, &[], 0.0, (&[], &[]))
    }

    /// The same where cloth is turned over: a lining, a hem or a pleat that only follows would stay on the side it was made on
    /// and come through. `made`: all clothes as made, `share`: how much of that turn. `m` and `hang`: how the bones and the points of
    /// the scene stand.
    pub fn pack_turned(&self, by: impl Fn(usize) -> V3, made: &[V3], share: f32, (m, hang): (&[Aff], &[Aff])) -> (Vec<u64>, usize) {
        let mut cut = 0;
        let mut out = Vec::with_capacity(BOX_WORDS + self.of.len());
        out.extend(self.part.header[0]);
        out.extend(self.of.iter().zip(&self.places).enumerate().map(|(i, (v, p))| {
            let way = (0..3).fold(V3::ZERO, |a, k| if v.1[k] > 0.0 { a + by(v.0[k] as usize) * v.1[k] } else { a });
            let way = if share > 0.0 { way + beside(*p, v, made, &by).unwrap_or(V3::ZERO) * share } else { way };
            // The same way in the world, not as made: the sheet of cloth it follows may be turned quite otherwise than her thigh.
            let way = if let Some(h) = self.apart.get(i).filter(|_| !hang.is_empty() && way.norm2() > 1e-8) {
                let (mut on, mut own) = (Aff::ZERO, Aff::ZERO);
                (0..3).filter(|k| v.1[*k] > 0.0).for_each(|k| if let Some(a) = hang.get(v.0[k] as usize) { on.add(a, v.1[k]) });
                h.iter().filter(|h| h.1 > 0.0).for_each(|h| if let Some(a) = m.get(h.0 as usize) { own.add(a, h.1) });
                own.undo_way(on.way(way)).filter(|w| w.is_finite() && w.norm2() < 4.0 * way.norm2()).unwrap_or(V3::ZERO)
            } else { way };
            let at = *p + way;
            let (q, edge) = self.part.packing.pack([at.x, at.y, at.z].map(f64::from));
            cut += usize::from(edge);
            q
        }));
        (out, cut)
    }
}

/// What a point off the face it follows goes more than that face, for it is to stay on the same side of it.
fn beside(p: V3, (on, share): &([u32; 3], [f32; 3]), made: &[V3], by: impl Fn(usize) -> V3) -> Option<V3> {
    if on[0] == on[1] || *share == [0.0; 3] { return None }
    let was = [*made.get(on[0] as usize)?, *made.get(on[1] as usize)?, *made.get(on[2] as usize)?];
    let off = p - (was[0] * share[0] + was[1] * share[1] + was[2] * share[2]);
    if off.norm() < 5e-5 { return None }
    let is = [0, 1, 2].map(|k| was[k] + by(on[k] as usize));
    let axes = |[a, b, c]: [V3; 3]| {
        let (t, n) = (b - a, (b - a).cross(c - a));
        (t.norm() > 1e-5 && n.norm() > 1e-9).then(|| { let (t, n) = (t.normalized(), n.normalized()); [t, n, n.cross(t)] })
    };
    let (a, b) = (axes(was)?, axes(is)?);
    let turned = b[0] * off.dot(a[0]) + b[1] * off.dot(a[1]) + b[2] * off.dot(a[2]);
    turned.is_finite().then(|| turned - off)
}

#[cfg(test)]
mod beside {
    use super::*;

    #[test]
    fn a_lining_stays_on_its_side_when_the_cloth_is_turned_over() {
        let made = [v3(0.0, 0.0, 0.0), v3(0.02, 0.0, 0.0), v3(0.0, 0.0, 0.02)];
        let of = ([0, 1, 2], [0.4, 0.3, 0.3]);
        let p = v3(0.006, 0.004, 0.006);
        // Half a turn around x: up is down, and what was in front is behind.
        let by = |v: usize| V3 { z: -2.0 * made[v].z, ..V3::ZERO };
        let more = beside(p, &of, &made, by).unwrap();
        assert!((more - v3(0.0, -0.008, 0.0)).norm() < 1e-6, "{more:?}");
        assert!(beside(p, &of, &made, |_| v3(0.0, 0.0, 0.3)).unwrap().norm() < 1e-6);
        assert!(beside(p, &([0; 3], [1.0, 0.0, 0.0]), &made, by).is_none());
    }
}

pub struct Scene {
    /// Names of the bones needed, in the order poses are given.
    pub names: Vec<u32>,
    pub rig: Arc<Rig>,
    /// Points of the clothes that go with her pressed skin: the corners of the face under each, and how much with each.
    close: Vec<(u32, [u32; 3], [f32; 3])>,
    sheets: Sheets,
    body: Body,
    sim: Sim,
    pub targets: Vec<Target>,
    pose: Option<Vec<Trs>>,
    /// The skin of the last update, as made and pressed.
    skin: Vec<V3>,
    /// See `covered`.
    covered: f32,
    /// Which bones clothes hang on.
    worn: Vec<bool>,
    /// Updates since she moved.
    still: f32,
    /// Last answer, in the space of the shape as made.
    pub moved: Vec<V3>,
    pub said: Vec<String>,
    /// Points taken back from the wrong side of a limb so far.
    pub let_go: usize,
}

pub struct Welded {
    /// For each point of the shape, its number here.
    pub of: Vec<u32>,
    pub first: Vec<usize>,
    pub tris: Vec<[u32; 3]>,
}

pub fn weld(at: &[V3], tris: &[[u32; 3]]) -> Welded {
    let mut known = HashMap::<[i32; 3], u32>::with_capacity(at.len());
    let mut first = Vec::new();
    let of: Vec<u32> = at.iter().enumerate().map(|(i, p)| {
        *known.entry([p.x, p.y, p.z].map(|v| (v / WELD).round() as i32)).or_insert_with(|| { first.push(i); first.len() as u32 - 1 })
    }).collect();
    let tris = tris.iter().map(|t| t.map(|v| of[v as usize])).filter(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]).collect();
    Welded { of, first, tris }
}

/// How much wider the middle mesh is made than the near one.
const WIDER: f32 = 0.003;

/// The points of a shape once each, laid onto its near mesh. The middle one is made up to 3 mm wider, and an answer that
/// is right for it would leave the near one in the skin.
fn lay(s: &Shape, w: &Welded) -> Vec<V3> {
    let at: Vec<V3> = w.first.iter().map(|&i| s.made[i]).collect();
    let Some(Near { made: points, tris: faces, .. }) = &s.near else { return at };
    let near = weld(points, faces);
    let near = Body::new(near.first.len(), &near.tris, &near.first.iter().map(|&i| points[i]).collect::<Vec<_>>());
    let own = Body::new(at.len(), &w.tris, &at);
    at.par_iter().zip(&own.vert_n).map(|(p, n)| near.alike(*p, *n, NEAR).unwrap_or(*p)).collect()
}

/// By point of the welded shape, how much further out its near mesh is than `at`, before what the press took (`pushed`).
fn shortfall(s: &Shape, w: &Welded, at: &[V3], pushed: &[V3]) -> Vec<f32> {
    let Some(Near { made: points, tris: faces, .. }) = &s.near else { return vec![0.0; at.len()] };
    let near = weld(points, faces);
    let near = Body::new(near.first.len(), &near.tris, &near.first.iter().map(|&i| points[i]).collect::<Vec<_>>());
    let was: Vec<V3> = w.first.iter().map(|&i| s.made[i]).collect();
    let own = Body::new(was.len(), &w.tris, &was);
    at.iter().zip(pushed).zip(&was).zip(&own.vert_n).map(|(((at, by), p), n)| near.alike(*p, *n, crate::atop::MOST).map_or(0.0, |q| (q - (*at + *by)).dot(*n).max(0.0))).collect()
}

/// The points of a garment's lids. `under`: height of each point over the skin as made.
fn hidden(tris: &[[u32; 3]], at: &[V3], under: &[f32], skin: &Body) -> Vec<usize> {
    let (mut lid, mut hem) = (vec![false; at.len()], vec![false; at.len()]);
    let out: Vec<f32> = tris.par_iter().map(|t| {
        let [a, b, c] = t.map(|v| at[v as usize]);
        let n = skin.nearest((a + b + c) / 3.0, 0.2).map_or(V3::ZERO, |n| n.1);
        (b - a).cross(c - a).normalized().dot(n)
    }).collect();
    // The game draws a face from the side it is wound for, the same one for a whole mesh.
    let side = out.iter().sum::<f32>().signum();
    for (t, out) in tris.iter().zip(&out) {
        let of = if t.iter().any(|&v| under[v as usize] < -LID) { &mut lid } else if out * side > 0.0 { &mut hem } else { continue };
        t.iter().for_each(|&v| of[v as usize] = true);
    }
    let edge = |v: usize| lid[v] && under[v] >= -LID && under[v] < -HIDDEN && !hem[v];
    // A lid that hangs on the hem itself holds it open, unless the skin would push the lid out.
    let mut all: Vec<bool> = (0..at.len()).map(|v| edge(v) || lid[v] && under[v] < -LID && under[v] > -REACH).collect();
    for t in tris.iter().filter(|t| t.iter().any(|&v| edge(v as usize))) {
        t.iter().filter(|v| under[**v as usize] < -LID).for_each(|&v| all[v as usize] = true);
    }
    (0..at.len()).filter(|&v| all[v]).collect()
}

/// Order from the skin outwards: `b` before `a` when `a` lies over `b` in more places than under it.
fn order(heights: &[HashMap<u32, f32>]) -> Vec<usize> {
    let over = |a: usize, b: usize| -> i64 {
        heights[a].iter().filter_map(|(k, h)| heights[b].get(k).map(|g| if h > g { 1 } else { -1 })).sum()
    };
    let n = heights.len();
    let mut left: Vec<usize> = (0..n).collect();
    let mut out = Vec::new();
    while !left.is_empty() {
        // The one that lies over the fewest of the others.
        let next = *left.iter().min_by_key(|&&a| left.iter().filter(|&&b| a != b).map(|&b| over(a, b).max(0)).sum::<i64>()).unwrap();
        left.retain(|&k| k != next);
        out.push(next);
    }
    out
}

pub fn bend(m: &[Aff], hang: &[[(u16, f32); 8]]) -> Vec<Aff> {
    hang.par_iter().with_min_len(512).map(|h| {
        let mut a = Aff::ZERO;
        h.iter().filter(|h| h.1 > 0.0).for_each(|&(b, w)| a.add(&m[b as usize], w));
        a
    }).collect()
}

pub fn place(a: &[Aff], made: &[V3]) -> Vec<V3> {
    a.iter().zip(made).map(|(a, p)| a.point(*p)).collect()
}

/// A shape's bones by the numbers they get here.
fn renumber(names: &mut Vec<u32>, s: &Shape) -> Vec<u16> {
    s.names.iter().map(|n| {
        let i = names.iter().position(|m| m == n).unwrap_or_else(|| { names.push(*n); names.len() - 1 });
        i as u16
    }).collect()
}

/// The skin for the clothes to stay off. Under a tight top it is left out, and so is the inside of the top: a jacket that came
/// between the two would be kept off the skin there, under the top, and never find its way out.
fn outermost(made: &[V3], tris: &[[u32; 3]], cups: &[Cups]) -> Vec<[u32; 3]> {
    let mut all = tris.to_vec();
    for c in cups {
        let (top, inside) = (c.faces(true).collect::<Vec<_>>(), c.faces(false).collect::<HashSet<_>>());
        let own: HashSet<u32> = c.up.iter().copied().collect();
        let top = Body::new(made.len(), &top, made);
        // Beside the rim the nearest place on the top is not straight above or below.
        let under: Vec<bool> = made.par_iter().map(|p| top.nearest(*p, UNDER_TOP).is_some_and(|(q, n, d)| (*p - q).dot(n).abs() > 0.9 * d)).collect();
        all.retain(|t| if own.contains(&t[0]) { !inside.contains(t) } else { !t.iter().all(|v| under[*v as usize]) });
    }
    all
}

/// Which points of a mesh the game moves by itself. `parts`: those it is made up of.
fn stays(s: &Shape, w: &Welded, parts: std::ops::Range<usize>) -> Vec<bool> {
    let mut all = vec![false; w.first.len()];
    s.parts[parts].iter().flat_map(|p| &p.loose).zip(&w.of).filter(|l| *l.0).for_each(|(_, v)| all[*v as usize] = true);
    all
}

/// How the meshes of a garment follow its points, which begin at `from`. `near`: the near one has points of its own, for now
/// numbered from 0 (see `Fine`).
fn follow(s: &Shape, names: &[u32], w: &Welded, laid: &[V3], from: u32, layer: usize, near: Option<&Welded>) -> Vec<Target> {
    let (mut at, mut seen, mut close) = (0, 0, 0);
    // Bones by the numbers they have here; a mesh with one that is not known stays lit as it is.
    let known = |hang: &[[(u16, f32); 8]], its: &[u32]| -> Hang {
        let to: Vec<Option<u16>> = its.iter().map(|n| names.iter().position(|m| m == n).map(|i| i as u16)).collect();
        hang.iter().map(|h| {
            let mut out = [(0, 0.0); 8];
            for (o, h) in out.iter_mut().zip(h).filter(|h| h.1.1 > 0.0) { *o = (to[h.0 as usize]?, h.1) }
            Some(out)
        }).collect::<Option<Hang>>().unwrap_or_default()
    };
    // What only follows does so from where the game has it.
    let was: Option<Vec<V3>> = s.own.as_ref().map(|o| w.first.iter().map(|&i| o.0[i]).collect());
    let own = Body::new(w.first.len(), &w.tris, was.as_deref().unwrap_or(laid));
    s.parts.iter().zip(&s.places).enumerate().map(|(k, (part, places))| {
        let of: Vec<_> = if k < s.main {
            at += places.len();
            w.of[at - places.len()..at].iter().map(|v| ([v + from; 3], [1.0, 0.0, 0.0])).collect()
        } else if let Some(near) = near.filter(|_| s.near.as_ref().is_some_and(|n| n.parts.contains(&k))) {
            seen += places.len();
            near.of[seen - places.len()..seen].iter().map(|v| ([*v; 3], [1.0, 0.0, 0.0])).collect()
        } else {
            places.par_iter().map(|p| own.on(*p, FOLLOW).map_or(STAYS, |(t, w)| (t.map(|v| v + from), w))).collect()
        };
        let of = of.into_iter().zip(&part.loose).map(|(v, loose)| if *loose { STAYS } else { v }).collect();
        let hang = if k < s.main {
            known(&s.own.as_ref().map_or(&s.hang, |o| &o.1)[at - places.len()..at], &s.names)
        } else if let Some(near) = s.near.as_ref().filter(|n| n.parts.contains(&k)) {
            close += places.len();
            known(&near.own.as_ref().map_or(&near.hang, |o| &o.1)[close - places.len()..close], &near.names)
        } else {
            Hang::new()
        };
        let hang = if part.look.is_some() { hang } else { Hang::new() };
        let slopes = match part.look.as_ref().and_then(|l| l.slopes.as_ref()).filter(|_| !hang.is_empty()) {
            Some((_, b)) => b.chunks_exact(b.len() / places.len()).map(shade::slopes).collect(),
            None => Vec::new(),
        };
        // A mesh that hangs on other bones than what it follows: a way as made there is another one here.
        let apart: Hang = if part.hung.is_empty() || k < s.main { Hang::new() } else {
            part.hung.iter().map(|h| {
                let mut out = [(0, 0.0); 8];
                for (o, h) in out.iter_mut().zip(h).filter(|h| h.1.1 > 0.0) { *o = (names.iter().position(|m| *m == h.0)? as u16, h.1) }
                Some(out)
            }).collect::<Option<Hang>>().unwrap_or_default()
        };
        Target { part: Part { hung: Vec::new(), ..part.clone() }, layer, of, places: places.clone(), hang, slopes, apart }
    }).collect()
}

/// Of a piece in another size, what each of its points is in the game.
fn own_of((made, hang): &crate::size::Own, (to, on): (&[V3], &[[(u16, f32); 8]]), w: &Welded, from: usize, bone: impl Fn(u16) -> u16) -> Vec<Own> {
    w.first.iter().enumerate().filter(|(_, i)| made[**i] != to[**i] || hang[**i] != on[**i]).map(|(v, &i)| Own {
        v: from + v, made: made[i], to: to[i], hang: hang[i].map(|h| if h.1 > 0.0 { (bone(h.0), h.1) } else { (0, 0.0) }), look: V3::ZERO,
    }).collect()
}

impl Scene {
    /// `press`: what was in the meshes of the skin when `worn` was read.
    pub fn new(worn: &Worn, rest: &Rest, press: &Press) -> Result<Scene, String> {
        if worn.skin.is_empty() || worn.cloth.is_empty() && !worn.skin.iter().any(Shape::moves) {
            return Err("no skin or no loose clothes".into());
        }
        let mut said = Vec::new();
        let mut names = Vec::new();
        let (mut skin_made, mut skin_hang, mut skin_tris) = (Vec::new(), Hang::new(), Vec::new());
        let mut skins = Vec::new();
        // Garments among it: where their points begin, and what is needed to move them.
        let mut suits: Vec<(usize, &Shape, Welded, Vec<V3>)> = Vec::new();
        let mut trunk = Vec::new();
        // Where the mesh worked with is further in than the near one, by how much: a strap stays over the near one.
        let mut short = Vec::new();
        let take = |s: &Shape, w: &Welded, at: &[V3], names: &mut Vec<u32>, made: &mut Vec<V3>, hang: &mut Hang| {
            let mine = renumber(names, s);
            made.extend(at);
            hang.extend(w.first.iter().map(|&i| s.hang[i].map(|(b, w)| (mine[b as usize], w))));
        };
        for s in &worn.skin {
            let (w, from) = (weld(&s.made, &s.tris), skin_made.len() as u32);
            // The near mesh is pressed too: first onto it, then back to the shape without.
            let mut at = lay(s, &w);
            let mut pushed = vec![V3::ZERO; w.first.len()];
            let mut begin = 0;
            for part in s.parts.iter().take(s.main) {
                let of = &w.of[begin..begin + part.own.len()];
                begin += of.len();
                if part.at.points == press.points {
                    let by: HashMap<u32, V3> = press.by.iter().enumerate().filter_map(|(k, (v, by))| Some((*of.get(*v as usize)?, *by + press.tucked.get(k).copied().unwrap_or(V3::ZERO)))).collect();
                    by.iter().for_each(|(v, by)| {
                        // Where the skin is bent sharply by the press, the way onto the near mesh may lead far along it.
                        let (made, laid) = (s.made[w.first[*v as usize]], &mut at[*v as usize]);
                        let way = *laid - made;
                        *laid = made + way * (WIDER / way.norm().max(WIDER)) - *by;
                        pushed[*v as usize] = *by;
                    });
                    said.push(format!("{} points of the skin were pressed already", by.len()));
                }
                skins.push((part.at.points, of.iter().map(|v| v + from).collect()));
            }
            short.resize(skin_made.len(), 0.0f32);
            short.extend(shortfall(s, &w, &at, &pushed));
            take(s, &w, &at, &mut names, &mut skin_made, &mut skin_hang);
            skin_tris.extend(w.tris.iter().map(|t| t.map(|v| v + from)));
            if s.trunk {
                trunk.extend(w.tris.iter().map(|t| t.map(|v| v + from)));
            }
            if s.moves() {
                suits.push((from as usize, s, w, at));
            }
        }
        crate::drawn::of(worn, &mut names);
        // A small top goes with the skin that is pressed in or out under it, as a layer of clothes does ([`Rig::follow`]).
        let bare_trunk = Body::new(skin_made.len(), &trunk, &skin_made);
        let tucked: Vec<(u32, [u32; 3], [f32; 3])> = suits.iter().filter(|s| !s.1.with_her.is_empty()).flat_map(|(from, s, w, at)| w.first.iter().zip(at).enumerate().filter_map(|(v, (&i, p))| {
            let share = *s.with_her.get(i as usize).filter(|w| **w > 0.0)?;
            let (t, w) = bare_trunk.on(*p, 0.1)?;
            Some(((*from + v) as u32, t, w.map(|w| w * share)))
        }).collect::<Vec<_>>()).collect();
        let garments = &worn.cloth;
        let welded: Vec<Welded> = garments.iter().map(|s| weld(&s.made, &s.tris)).collect();
        let laid: Vec<Vec<V3>> = worn.cloth.iter().zip(&welded).map(|(s, w)| lay(s, w)).collect();
        // A hand that hangs beside the hip or rests on it does not lift the dress there: of the arms only what is in a sleeve
        // moves cloth.
        let arm: Vec<bool> = {
            let top = ["SKEL_L_UpperArm", "SKEL_R_UpperArm"].map(joaat);
            let arm: Vec<bool> = names.iter().map(|n| rest.below(*n, &top)).collect();
            skin_hang.iter().map(|h| h.iter().filter(|h| arm[h.0 as usize]).map(|h| h.1).sum::<f32>() > 0.5).collect()
        };
        let sleeved = |skin: &[[u32; 3]], cloth: &[(&[V3], &[[u32; 3]])]| -> Vec<[u32; 3]> {
            let cloth: Vec<Body> = cloth.iter().map(|(at, tris)| Body::new(at.len(), tris, at)).collect();
            skin.par_iter().filter(|t| !t.iter().any(|v| arm[*v as usize]) || {
                let at = t.iter().fold(V3::ZERO, |a, v| a + skin_made[*v as usize]) / 3.0;
                cloth.iter().any(|c| c.nearest(at, SLEEVE).is_some())
            }).copied().collect()
        };
        let all = skin_tris.len();
        let skin_tris = sleeved(&skin_tris, &laid.iter().zip(&welded).map(|(at, w)| (at.as_slice(), w.tris.as_slice())).collect::<Vec<_>>());
        said.push(format!("{} of {all} faces of the skin are on arms without a sleeve", all - skin_tris.len()));
        let made_body = Body::new(skin_made.len(), &skin_tris, &skin_made);

        // Height over the skin, by the face of the skin below.
        let heights: Vec<HashMap<u32, f32>> = laid.iter().map(|at| {
            let found: Vec<_> = at.par_iter().filter_map(|p| made_body.over(*p, 0.06)).collect();
            let mut m = HashMap::<u32, (f32, u32)>::new();
            found.iter().for_each(|&(t, h)| { let e = m.entry(t).or_default(); e.0 += h; e.1 += 1 });
            m.into_iter().map(|(t, (h, n))| (t, h / n as f32)).collect()
        }).collect();
        // Jewellery and helper meshes hang on clothing bones too, but do not lie on the skin.
        let mut lies = Vec::new();
        for (i, h) in heights.iter().enumerate() {
            let mut v: Vec<f32> = h.values().copied().collect();
            v.sort_by(f32::total_cmp);
            let at = |q: f32| v.get((v.len() as f32 * q) as usize).map_or(f32::NAN, |h| h * 1e3);
            let top = worn.cloth[i].made.iter().map(|p| p.z).fold(f32::MIN, f32::max);
            let on = v.len() >= 50 && (-10.0..=60.0).contains(&at(0.5)) && top > SHIN;
            said.push(format!(
                "garment {i}: height over the skin as made: 10% {:.1}, half {:.1}, 90% {:.1} mm, over {} faces{}",
                at(0.1), at(0.5), at(0.9), v.len(), if on { "" } else { "; left alone" },
            ));
            if on {
                lies.push(i);
            }
        }
        if lies.is_empty() && !worn.skin.iter().any(Shape::moves) {
            return Err("no clothes that lie on the skin".into());
        }
        let heights: Vec<_> = heights.into_iter().enumerate().filter(|h| lies.contains(&h.0)).map(|h| h.1).collect();
        let order: Vec<usize> = order(&heights).into_iter().map(|k| lies[k]).collect();
        said.push(format!("order from the skin outwards: {order:?}"));
        if order.len() > 32 {
            return Err("too many layers".into());
        }
        let (mut made, mut hang, mut tris, mut layer, mut targets) = (Vec::new(), Hang::new(), Vec::new(), Vec::new(), Vec::new());
        let mut close = Vec::new();
        // Points nothing is to push.
        let mut lids = Vec::<usize>::new();
        for (l, &g) in order.iter().enumerate() {
            let (s, w, from) = (&worn.cloth[g], &welded[g], made.len() as u32);
            take(s, w, &laid[g], &mut names, &mut made, &mut hang);
            if !s.with_her.is_empty() {
                let bare_trunk = Body::new(skin_made.len(), &trunk, &skin_made);
                close.extend(w.first.iter().zip(&laid[g]).enumerate().filter_map(|(v, (&i, p))| {
                    let share = *s.with_her.get(i as usize).filter(|w| **w > 0.0)?;
                    let (t, w) = bare_trunk.on(*p, 0.1)?;
                    Some((from + v as u32, t, w.map(|w| w * share)))
                }));
            }
            // Past the rim of the skin, where a part of it is left out, nothing is under it.
            let under: Vec<f32> = laid[g].par_iter().map(|p| made_body.nearest(*p, 0.1).map_or(0.0, |(q, n, d)| { let h = (*p - q).dot(n); if h.abs() > 0.9 * d { h } else { 0.0 } })).collect();
            lids.extend(hidden(&w.tris, &laid[g], &under, &made_body).into_iter().map(|v| v + from as usize));
            tris.extend(w.tris.iter().map(|t| t.map(|v| v + from)));
            layer.resize(made.len(), l as u8);
        }
        if made.len() > u16::MAX as usize {
            return Err(format!("{} points are too many", made.len()));
        }
        let mesh = Mesh::new(made.len(), &tris);
        if mesh.tris.len() != tris.len() {
            return Err("faces were lost".into());
        }
        let flip: Vec<f32> = tris.par_iter().map(|t| {
            let [a, b, c] = t.map(|v| made[v as usize]);
            let n = made_body.nearest((a + b + c) / 3.0, 0.5).map_or(V3::ZERO, |n| n.1);
            if (b - a).cross(c - a).dot(n) < 0.0 { -1.0 } else { 1.0 }
        }).collect();
        let mut cloth = Cloth::new(mesh, made.clone(), layer, flip);
        cloth.learn(&made_body, &Radii { stitch: 0.004, least: 0.0015, tucked: 0.015, ..Default::default() });
        // Clothes that cut into each other as made are not meant to.
        cloth.skip.fill(0);
        lids.iter().for_each(|&v| (cloth.body_r[v], cloth.skip[v]) = (0.0, !0));
        said.push(format!(
            "{} points of clothes, {} of skin, {} bones, {} holds between sheets, {} points in folds as made, {} of lids",
            made.len(), skin_made.len(), names.len(), cloth.stitches.len(), cloth.crossed.iter().filter(|c| **c).count(), lids.len(),
        ));
        // The clothes are looked at from the front of the ribcage.
        let ribs = joaat("SKEL_Spine3");
        if rest.0.contains_key(&ribs) && !names.contains(&ribs) {
            names.push(ribs);
        }
        // What her arms do is told by their joints, on which her skin may not hang.
        for b in crate::arms::PARTS.iter().flatten().map(|n| joaat(n)) {
            if !names.contains(&b) && rest.whole(b).is_some() { names.push(b) }
        }
        // The near mesh may hang on bones the one worked with does without.
        for s in worn.cloth.iter().chain(&worn.skin).filter(|s| s.across.is_some() || s.chest) {
            for (b, _) in s.near.iter().flat_map(|n| n.own.as_ref().map_or(&n.hang, |o| &o.1).iter().flatten().filter(|h| h.1 > 0.0).map(|h| (n.names[h.0 as usize], h.1))) {
                if !names.contains(&b) && rest.whole(b).is_some() { names.push(b) }
            }
        }
        // And those for a distance on others altogether.
        for b in worn.cloth.iter().chain(worn.skin.iter().filter(|s| s.moves())).flat_map(|s| &s.parts[s.main..]).flat_map(|p| p.hung.iter().flatten()).filter(|h| h.1 > 0.0).map(|h| h.0) {
            if !names.contains(&b) && rest.whole(b).is_some() { names.push(b) }
        }
        let chest_at = names.iter().position(|n| *n == ribs);
        let bones = names.iter().map(|n| {
            let a = rest.whole(*n).ok_or_else(|| format!("bone {n:08x} is not known"))?;
            Ok(Bone { undo: a.inverse().ok_or("a flat bone")?, made: Trs::of(&a) })
        }).collect::<Result<Vec<_>, String>>()?;
        let covered = covered(&made, &cloth.layer);
        said.push(format!("{:.0}% of a garment lies over or under another", covered * 100.0));
        let sheets = Sheets::new(&cloth, &made);
        let ring = cloth.mesh.v_nbr.clone();
        let chest = names.iter().position(|n| *n == joaat("BM_Spine4"));
        let from: Vec<usize> = (0..=order.len()).map(|l| cloth.layer.iter().filter(|k| (**k as usize) < l).count()).collect();
        let at_chest: Vec<std::ops::Range<usize>> = order.iter().enumerate().filter(|(_, g)| worn.cloth[**g].chest).map(|(l, _)| from[l]..from[l + 1]).collect();
        let n = made.len();
        let (mut all_made, mut all_tris) = (made.clone(), tris.clone());
        all_made.extend(&skin_made);
        // Garments that may run straight across the gap between the breasts, and with what they are seen from close by.
        let arms = Arms::new(&skin_made, &arm, |n| { let b = names.iter().position(|m| *m == joaat(n))?; Some((b, bones[b].made.t)) });
        let on_arm = |hang: &[(u16, f32); 8]| -> f32 { let top = ["SKEL_L_UpperArm", "SKEL_R_UpperArm"].map(joaat); hang.iter().filter(|h| h.1 > 0.0 && rest.below(names[h.0 as usize], &top)).map(|h| h.1).sum() };
        let bare_trunk: Vec<[u32; 3]> = trunk.iter().filter(|t| !t.iter().any(|v| arm[*v as usize])).copied().collect();
        let bare_trunk = Body::new(skin_made.len(), &bare_trunk, &skin_made);
        let sheet = |l: usize| -> Vec<Body> { (0..order.len()).filter(|k| *k < l).map(|k| Body::new(n, &tris.iter().filter(|t| cloth.layer[t[0] as usize] as usize == k).copied().collect::<Vec<_>>(), &made)).collect() };
        let on_top = |l: usize| !suits.is_empty() || order.iter().take(l).any(|g| worn.cloth[*g].chest);
        let mut sides = vec![order.iter().enumerate().map(|(l, &g)| {
            let mine: Vec<_> = tris.iter().filter(|t| (from[l]..from[l + 1]).contains(&(t[0] as usize))).copied().collect();
            let still = stays(&worn.cloth[g], &welded[g], 0..worn.cloth[g].main);
            arms.sides(&made, &mine, |v| on_arm(&hang[v]), |v| !(from[l]..from[l + 1]).contains(&v) || still[v - from[l]], &bare_trunk, &sheet(l))
        }).fold(Default::default(), Sides::join)];
        let (mut pieces, mut of, mut cups, mut fine) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let (mut firm, mut opens, mut pieces_so_far) = (Vec::new(), Vec::new(), 0);
        let mut cords = Vec::new();
        let mut total = n + skin_made.len();
        // What looser cloth is kept off: her skin, and a tight top in place of the skin under it.
        for (at, _, w, laid) in suits.iter().filter(|s| s.1.cups) {
            cups.extend(Cups::new(&skin_made, &sleeved(&trunk, &[(laid, &w.tris)]), &w.tris.iter().map(|t| t.map(|v| v + *at as u32)).collect::<Vec<_>>(), true));
        }
        let tops = suits.iter().filter(|s| s.1.cups).flat_map(|(at, _, w, _)| w.tris.iter().map(|t| t.map(|v| v + *at as u32)));
        let upper = outermost(&skin_made, &trunk.iter().copied().chain(tops).collect::<Vec<_>>(), &cups);
        // For what is worn over other garments, those count too, in place of the skin under them: their faces, by layer.
        let faces: Vec<[u32; 3]> = tris.clone();
        let over_all = |l: usize| -> Vec<[u32; 3]> {
            let mut all = upper.clone();
            for k in 0..l {
                let mine: Vec<[u32; 3]> = faces.par_iter().filter(|t| cloth.layer[t[0] as usize] as usize == k).filter(|t| {
                    let [a, b, c] = t.map(|v| made[v as usize]);
                    made_body.nearest((a + b + c) / 3.0, UNDER_CLOTH).is_some_and(|s| (b - a).cross(c - a).dot(s.1) > 0.0)
                }).copied().collect();
                let top = Body::new(n, &mine, &made);
                let all_made: Vec<V3> = [skin_made.as_slice(), &made].concat();
                let under: Vec<bool> = all_made.par_iter().map(|p| top.nearest(*p, UNDER_CLOTH).is_some_and(|(q, n, d)| (*p - q).dot(n) < -0.9 * d)).collect();
                all.retain(|t| !t.iter().all(|v| under[*v as usize]));
                all.extend(mine.iter().map(|t| t.map(|v| v + skin_made.len() as u32)));
            }
            all
        };
        // Of the tops whose near mesh is worked out too: where they lie above, and the faces of that mesh.
        let (mut near_done, mut near_tops): (Vec<std::ops::Range<usize>>, Vec<[u32; 3]>) = (Vec::new(), Vec::new());
        let mut across = |s: &Shape, range: std::ops::Range<usize>, tris: &[[u32; 3]], laid: &[V3], layer: usize, w: &Welded, of: &mut Vec<_>, targets: &mut Vec<Target>| {
            let near = s.near.as_ref().filter(|_| s.across.is_some() || s.chest).map(|near| (near, weld(&near.made, &near.tris)));
            let mut all = follow(s, &names, w, laid, range.start as u32, layer, near.as_ref().map(|n| &n.1));
            if let Some(a) = s.across {
                of.push((range.clone(), pieces.len()));
                pieces.push((s.drawables.clone(), a));
            }
            if let Some((near, own)) = near {
                let made: Vec<V3> = own.first.iter().map(|&i| near.made[i]).collect();
                let base = Body::new(laid.len(), tris, laid);
                let of: Vec<_> = made.par_iter().map(|p| base.on(*p, FOLLOW).map_or(STAYS, |(t, w)| (t.map(|v| v + range.start as u32), w))).collect();
                let hang = own.first.iter().map(|&i| near.hang[i].map(|(b, w)| (names.iter().position(|n| *n == near.names[b as usize]).map_or(u16::MAX, |b| b as u16), w))).collect::<Hang>();
                // A bone only the near one has: it goes with the others as before.
                let known = hang.iter().flatten().all(|h| h.1 == 0.0 || h.0 != u16::MAX);
                let hang: Hang = hang.iter().map(|h| h.map(|h| if h.0 == u16::MAX { (0, 0.0) } else { h })).collect();
                let tent = chest_at.filter(|_| known && s.across.is_some()).map(|c| Tent::new(c, &made, &own.tris, &[(0..made.len(), pieces.len() - 1)]));
                for (k, t) in all.iter_mut().enumerate().filter(|t| near.parts.contains(&t.0)) {
                    let _ = k;
                    t.of.iter_mut().filter(|v| v.1 != STAYS.1).for_each(|v| v.0 = v.0.map(|v| v + total as u32));
                }
                total += made.len();
                // Looser cloth is brought out of the skin less often, together with its sharp lines.
                let guard = |below: &[&[V3]], faces: &[[u32; 3]], tight: bool| {
                    let below = below.concat();
                    Cups::new(&[below.as_slice(), &made].concat(), faces, &own.tris.iter().map(|t| t.map(|v| v + below.len() as u32)).collect::<Vec<_>>(), tight)
                };
                let near_arm = |all: &[[u32; 3]]| {
                    let (skin, cloth): (Vec<_>, Vec<_>) = all.iter().copied().partition(|t| (t[0] as usize) < skin_made.len());
                    [sleeved(&skin, &[(&made, &own.tris)]), cloth].concat()
                };
                let (keep, guard) = if !known { (None, None) } else if s.cups {
                    (guard(&[&skin_made], &near_arm(&trunk), true), None)
                } else if layer == SUIT {
                    (None, guard(&[&skin_made, &all_made[..n]], &near_arm(&trunk), false))
                } else {
                    let g = guard(&[&skin_made, &all_made[..n]], &near_arm(&over_all(layer)), false);
                    (None, if layer == 0 && cups.is_empty() { g } else { g.map(Cups::over_top) })
                };
                let from_own = near.own.as_ref().filter(|_| known).map_or(Vec::new(), |own_| own_of(own_, (&near.made, &near.hang), &own, 0, |b| names.iter().position(|n| *n == near.names[b as usize]).unwrap_or(0) as u16));
                let still = stays(s, &own, near.parts.clone());
                sides.push(if layer == SUIT || !known { Default::default() } else { arms.sides(&made, &own.tris, |v| on_arm(&hang[v]), |v| still.get(v).copied().unwrap_or(false), &bare_trunk, &sheet(layer)) });
                let open = chest_at.filter(|_| known && layer != SUIT && s.across == Some(false)).and_then(|c| {
                    Open::new((c, pieces.len() - 1), &made, &own.tris, 0..made.len(), |v| still.get(v).copied().unwrap_or(false), (&[skin_made.as_slice(), &all_made[..n]].concat(), &over_all(layer))).map(|o| o.on_top(on_top(layer)))
                });
                let cords = if s.cups && s.across != Some(true) && known { let still = stays(s, &own, near.parts.clone()); Cords::new(&made, &own.tris, |v| still.get(v).copied().unwrap_or(false), &skin_made, &trunk) } else { Cords::default() };
                if s.chest {
                    // `total` has these points behind it already.
                    let from = (total - made.len()) as u32;
                    near_done.push(range.clone());
                    near_tops.extend(own.tris.iter().map(|t| t.map(|v| v + from)));
                }
                // What is worn over another top lies on that, not on her.
                let hug = if s.high && known && layer == 0 && cups.is_empty() { Hug::new(&made, &own.tris, &skin_made, &trunk) } else { Hug::default() };
                fine.push(Fine::new(made, &own.tris, &made_body, stays(s, &own, near.parts.clone()), hang, of, tent, keep, guard).with_open(open).with_hug(hug).with_own(from_own, &own.tris).with_cords(cords, s.across.map(|_| pieces.len() - 1)));
            }
            targets.extend(all);
        };
        for (l, &g) in order.iter().enumerate() {
            let (s, w) = (&worn.cloth[g], &welded[g]);
            firm.push(Firm::new(&all_made, &tris[..].iter().filter(|t| (from[l]..from[l + 1]).contains(&(t[0] as usize))).copied().collect::<Vec<_>>(), &made_body, [vec![false; from[l]], stays(s, w, 0..s.main)].concat()));
            if let (Some(c), None | Some(false)) = (chest_at, s.across) {
                let still = stays(s, w, 0..s.main);
                opens.extend(Open::new((c, if s.across.is_some() { pieces_so_far } else { usize::MAX }), &made, &tris, from[l]..from[l + 1], |v| still[v - from[l]], (&[skin_made.as_slice(), &made].concat(), &over_all(l))).map(|o| o.on_top(on_top(l))));
            }
            pieces_so_far += usize::from(s.across.is_some());
            across(s, from[l]..from[l + 1], &w.tris, &laid[g], l, w, &mut of, &mut targets);
        }
        for (at, s, w, laid) in &suits {
            let from = n + at;
            all_tris.extend(w.tris.iter().map(|t| t.map(|v| v + from as u32)));
            firm.push(Firm::new(&all_made, &w.tris.iter().map(|t| t.map(|v| v + from as u32)).collect::<Vec<_>>(), &made_body, [vec![false; from], stays(s, w, 0..s.main)].concat()));
            if s.cups && s.across != Some(true) {
                let still = stays(s, w, 0..s.main);
                let c = Cords::new(&all_made, &w.tris.iter().map(|t| t.map(|v| v + from as u32)).collect::<Vec<_>>(), |v| !(from..from + laid.len()).contains(&v) || still[v - from], &skin_made, &trunk);
                if !c.is_empty() {
                    said.push(format!("a string between two cups goes straight, points {:?}", c.count()));
                    cords.push((c, s.across.map(|_| pieces_so_far)));
                }
            }
            pieces_so_far += usize::from(s.across.is_some());
            across(s, from..from + laid.len(), &w.tris, laid, SUIT, w, &mut of, &mut targets);
        }
        // Open jackets and shirts hang as they like. What lies over the breasts and what is worn on the skin lies on.
        let mut held = vec![false; all_made.len()];
        firm.iter().for_each(|f: &Firm| f.stay_put().for_each(|v| held[v] = true));
        let edges = if cfg!(not(windows)) && std::env::var("NOEDGE").is_ok() { Vec::new() } else { of.iter().zip(&pieces).filter(|(o, p)| p.1 || o.0.start >= n).filter_map(|((range, piece), _)| {
            let tris: Vec<[u32; 3]> = all_tris.iter().filter(|t| range.contains(&(t[0] as usize))).copied().collect();
            Edge::new(&all_made, &tris, n, &sleeved(&trunk, &[(&all_made, &tris)]), Some(*piece), range.start >= n, &held)
        }).collect() };
        let tent = chest_at.map(|c| Tent::new(c, &all_made, &all_tris, &of));
        let mut worn = vec![false; bones.len()];
        hang.iter().flatten().filter(|h| h.1 > 0.0).for_each(|h| worn[h.0 as usize] = true);
        let mut own = Vec::new();
        for (l, &g) in order.iter().enumerate() {
            let s = &garments[g];
            let mine = renumber(&mut names, s);
            if let Some(o) = &s.own { own.extend(own_of(o, (&s.made, &s.hang), &welded[g], from[l], |b| mine[b as usize])) }
        }
        for (at, s, w, _) in &suits {
            let mine = renumber(&mut names, s);
            if let Some(o) = &s.own { own.extend(own_of(o, (&s.made, &s.hang), w, n + at, |b| mine[b as usize])) }
        }
        looks_of(&mut own, &all_made, &all_tris);
        let sways: Vec<crate::sway::Sway> = order.iter().enumerate().filter_map(|(l, &g)| {
            let kind = crate::sway::kind(&garments[g])?;
            let top = ["SKEL_L_UpperArm", "SKEL_R_UpperArm"].map(joaat);
            let arm: Vec<bool> = names.iter().map(|n| rest.below(*n, &top)).collect();
            let tied = |v: usize| if held[v] { 1.0 } else { hang[v].iter().filter(|h| arm.get(h.0 as usize).is_some_and(|a| *a)).map(|h| h.1).sum::<f32>() };
            let k = skin_made.len() as u32;
            let under: Vec<[u32; 3]> = skin_tris.iter().copied().chain(all_tris.iter().filter(|t| (t[0] as usize) < from[l]).map(|t| t.map(|v| v + k))).collect();
            // A jacket has the top below it to stay off, a skirt nothing but her.
            let hers: Vec<[u32; 3]> = if kind.whole || kind.legs { skin_tris.iter().filter(|t| !t.iter().any(|v| skin_hang[*v as usize].iter().any(|h| h.1 > 0.0 && arm.get(h.0 as usize).is_some_and(|a| *a)))).copied().collect() } else { Vec::new() };
            // Not those of a tight top, which counts as part of her: its points are not among these.
            let clothes: Vec<[u32; 3]> = all_tris.iter().filter(|t| t.iter().all(|v| (*v as usize) < made.len())).copied().collect();
            let s = crate::sway::Sway::new(kind, &made, from[l]..from[l + 1], tied, &Body::new(k as usize + made.len(), &under, &[skin_made.as_slice(), &made].concat())).map(|s| s.over(&skin_made, &hers, &made, &clothes, fine.iter().map(Fine::sheet))).map(|s| s.simulated(&made, from[l]..from[l + 1], || { let ours = |v: u32| { let p = skin_made[v as usize]; (p.x.abs() < 0.25 || p.z > 0.2) && skin_hang[v as usize].iter().filter(|h| arm.get(h.0 as usize).is_some_and(|a| *a)).map(|h| h.1).sum::<f32>() < 0.3 }; skin_tris.iter().filter(|t| t.iter().all(|v| ours(*v))).copied().collect() }));
            if let Some((n, room)) = s.as_ref().map(crate::sway::Sway::count) { said.push(format!("garment {g} swings: {n} points, {room:.1} cm of room under its hem{}, {kind:?}", s.as_ref().and_then(|s| s.lifts()).map_or(String::new(), |l| format!(", {l:.0} cm of it go up in a fall")))) }
            s
        }).collect();
        let slides: Vec<_> = {
            let ranges: Vec<std::ops::Range<usize>> = suits.iter().map(|(at, _, w, _)| *at..*at + w.first.len()).collect();
            // Her legs and hips, not what she wears as part of her skin.
            let hers: Vec<u32> = skin_tris.iter().filter(|t| !ranges.iter().any(|r| r.contains(&(t[0] as usize)))).flatten().copied().collect();
            suits.iter().zip(&ranges).filter_map(|((_, s, _, _), r)| {
                let kind = crate::sway::kind(s).filter(|k| k.legs)?;
                let (middle, from) = crate::lift::belt(&skin_made, r.clone(), kind.from)?;
                let slide = crate::slide::Slide::new(&skin_made, hers.iter().copied(), middle, from)?.legs(&skin_made, hers.iter().copied(), &skin_made[r.clone()]);
                said.push(format!("shorts of {} points hang on her like skin and can be slid down", r.len()));
                Some((r.clone(), slide))
            }).collect()
        };
        // Every top over her breasts can be pulled down; which one is, the mod says.
        let lowered: Vec<(std::ops::Range<usize>, Vec<usize>, crate::slide::Slide)> = {
            let ranges: Vec<std::ops::Range<usize>> = suits.iter().map(|(at, _, w, _)| *at..*at + w.first.len()).collect();
            let arms = ["SKEL_L_UpperArm", "SKEL_R_UpperArm"].map(joaat);
            let arm: Vec<bool> = names.iter().map(|n| rest.below(*n, &arms)).collect();
            let hers: Vec<u32> = skin_tris.iter().filter(|t| !ranges.iter().any(|r| r.contains(&(t[0] as usize)))).flatten().copied()
                .filter(|v| skin_hang[*v as usize].iter().filter(|h| arm.get(h.0 as usize).is_some_and(|a| *a)).map(|h| h.1).sum::<f32>() < 0.3).collect();
            let cloth = order.iter().enumerate().map(|(l, &g)| (&garments[g], from[l]..from[l + 1], None));
            let worn = suits.iter().zip(&ranges).map(|((_, s, _, _), r)| (*s, made.len() + r.start..made.len() + r.end, Some(made.len())));
            cloth.chain(worn).filter(|(s, _, _)| s.cups).filter_map(|(s, r, base)| {
                let mine: Vec<[u32; 3]> = all_tris.iter().filter(|t| r.contains(&(t[0] as usize))).map(|t| t.map(|v| v - r.start as u32)).collect();
                // Which of the two is said outright: with no loose clothing at all her skin's clothes also begin at 0.
                let points = match base { None => &made[r.clone()], Some(b) => &skin_made[r.start - b..r.end - b] };
                let way = crate::lower::way(&skin_made, hers.iter().copied(), points, &mine)?;
                Some((r, s.drawables.clone(), way))
            }).collect()
        };
        // Which of her bottoms can slide: the mod's hands take one at a time.
        crate::slide::bottoms().now_worn(order.iter().enumerate().filter_map(|(l, _)| sways.iter().find_map(|s| s.slides_from(&made).filter(|_| s.starts() == from[l])).map(|low| { let s = &garments[order[l]]; (from[l + 1] - from[l], crate::physics::layer([s.made.len(), s.tris.len()]), true, low) }))
            .chain(slides.iter().map(|s| (s.0.len(), suits.iter().find(|u| u.0 == s.0.start).map_or(2, |u| crate::physics::layer([u.1.made.len(), u.1.tris.len()])), false, s.0.clone().fold(f32::MAX, |a, v| a.min(skin_made[v].z))))).collect());
        let hard = hard_of(&own, &made, &all_tris.iter().filter(|t| (t[0] as usize) < n).copied().collect::<Vec<_>>(), |v| held[v]);
        // Every top over her breasts, whether it is worked as cloth or goes with her skin, as its near mesh draws it: the
        // innermost is found over each point. One without a near mesh of its own counts by the mesh it is worked on.
        let k = n as u32;
        let seen_coarse = |t: &[u32; 3]| !near_done.iter().any(|r| r.contains(&(t[0] as usize)));
        let tops: Vec<[u32; 3]> = suits.iter().filter(|s| s.1.cups).filter(|s| !near_done.iter().any(|r| r.contains(&(n + s.0))))
            .flat_map(|(from, _, w, _)| w.tris.iter().map(move |t| t.map(|v| v + *from as u32 + k)))
            .chain(tris.iter().filter(|t| at_chest.iter().any(|r| r.contains(&(t[0] as usize)))).filter(|t| seen_coarse(t)).copied())
            .chain(near_tops).collect();
        let wall_made = [made.as_slice(), &skin_made].concat();
        let all: Vec<V3> = wall_made.iter().copied().chain(fine.iter().flat_map(|f| f.made.iter().copied())).collect();
        let wall = crate::wall::Wall::new(&all, &trunk.iter().map(|t| t.map(|v| v + k)).collect::<Vec<_>>(), &tops);
        if wall.count() > 0 { said.push(format!("{} points of her skin lie under a top at the chest, its room is told to vi_body", wall.count())) }
        let body = Body::new(skin_made.len(), &outermost(&skin_made, &skin_tris, &cups), &skin_made);
        let sim = Sim::new(cloth, &made);
        // A string bikini top, whether it is worked as cloth or goes with her skin.
        let untie = {
            let clothes = order.iter().enumerate().find(|(_, g)| crate::drop::is_one(&garments[**g].drawables, &garments[**g].made, &garments[**g].tris)).map(|(l, _)| {
                let range = from[l]..from[l + 1];
                let points: Vec<u32> = range.clone().map(|v| v as u32).collect();
                let tris: Vec<[u32; 3]> = all_tris.iter().filter(|t| range.contains(&(t[0] as usize))).copied().collect();
                (points, tris)
            });
            let suit = suits.iter().find(|s| crate::drop::is_one(&s.1.drawables, &s.1.made, &s.1.tris)).map(|(at, _, w, _)| {
                let at = (made.len() + at) as u32;
                ((0..w.first.len() as u32).map(|v| v + at).collect::<Vec<u32>>(), w.tris.iter().map(|t| t.map(|v| v + at)).collect())
            });
            let first: Vec<u32> = fine.iter().map(Fine::first).collect();
            let posed = [made.as_slice(), &skin_made].concat();
            clothes.or(suit).and_then(|(points, tris)| crate::drop::Untie::new(&posed, points, &tris, &first))
        };
        if let Some(u) = &untie { said.push(format!("a string bikini top can be untied: {} points, {} near meshes", u.points.len(), u.near.len())) }
        Ok(Scene {
            names, close, moved: vec![V3::ZERO; made.len()], sheets, skin: skin_made.clone(), rig: Arc::new(Rig { skin_short: { short.resize(skin_made.len(), 0.0); short }, wall, wall_made, follow: tucked, bones, skin_made, skin_hang, skins, made, hang, ring, from, chest, chest_at, tent, cords, opens, cups, edges, pieces, untie, fine, arms, sides, firm, hard, own, sways, slides, tops: lowered, faces: shade::Faces::new(&all_made, &all_tris) }), body, sim, targets,
            pose: None, covered, worn, still: 0.0, said, let_go: 0,
        })
    }

    pub fn points(&self) -> usize {
        self.rig.made.len()
    }

    /// Farthest any bone that clothes hang on went from `a` to `b`. A foot that swings is no reason for more steps.
    fn far(&self, a: &[Trs], b: &[Trs]) -> f32 {
        a.iter().zip(b).zip(&self.worn).filter(|b| *b.1).map(|((a, b), _)| (a.t - b.t).norm()).fold(0.0, f32::max)
    }

    /// One update for the bones as they are now.
    pub fn step(&mut self, pose: &[Trs], press: &Press, p: &Params) -> Stats {
        assert_eq!(pose.len(), self.rig.bones.len());
        let mut p = *p;
        if self.covered == 0.0 {
            (p.radii.rq, p.radii.between) = (ONE_LAYER, p.radii.r);
        } else if self.covered < 0.5 {
            (p.radii.rq, p.radii.between) = (p.radii.rq.min(HEM), p.radii.between.min(HEM));
        }
        let first = self.pose.is_none();
        let skin = self.rig.skin(press).into_owned();
        let pressed = skin.iter().zip(&self.skin).map(|(a, b)| (*a - *b).norm()).fold(0.0, f32::max);
        self.skin = skin;
        let (from, steps) = match self.pose.take() {
            Some(last) => {
                // Walking through the world moves nothing here: places are in the person's own space.
                let n = (self.far(&last, pose) / JUMP).ceil().clamp(1.0, LEAPS) as usize;
                (last, n)
            }
            None => {
                // The figure as made may stand elsewhere: start from it, but where it is now.
                let all: Vec<Trs> = self.rig.bones.iter().map(|b| b.made).collect();
                let by = pose[0].matrix().after(&self.rig.bones[0].undo);
                let stiff = Trs::of(&by);
                let by = Trs { s: v3(1.0, 1.0, 1.0), ..stiff }.matrix();
                (all.iter().map(|b| Trs::of(&by.after(&b.matrix()))).collect(), WAY)
            }
        };
        let lively = if first { 1.0 } else { (self.far(&from, pose).max(pressed) / LIVELY).min(1.0) };
        self.still = (self.still + 1.0) * (1.0 - lively);
        let share = (SETTLED / self.still.max(SETTLED)).max(CALM).max(lively);
        let mut stats = Stats::default();
        for k in 1..=steps {
            let at: Vec<Trs> = if k == steps { pose.to_vec() } else { from.iter().zip(pose).map(|(a, b)| a.toward(b, k as f32 / steps as f32)).collect() };
            let m: Vec<Aff> = at.iter().zip(&self.rig.bones).map(|(t, b)| t.matrix().after(&b.undo)).collect();
            let hang = bend(&m, &self.rig.hang);
            let mut skin = place(&bend(&m, &self.rig.skin_hang), &self.skin);
            self.rig.cups.iter().for_each(|c| c.keep(&mut skin));
            self.body.set(&skin);
            if k == 1 && first {
                // From here on the cloth is taken along.
                let start: Vec<V3> = { let m: Vec<Aff> = from.iter().zip(&self.rig.bones).map(|(t, b)| t.matrix().after(&b.undo)).collect(); place(&bend(&m, &self.rig.hang), &self.rig.made) };
                self.sim.set_target(&start);
                self.sim.x = start;
            }
            self.sim.follow(&place(&hang, &self.close_to_her()));
            self.let_go(&m, &skin);
            self.sim.vel.fill(V3::ZERO);
            stats = self.sim.step(Some(&self.body), &p);
            if k == steps {
                self.take_back(&hang, share);
            }
        }
        self.pose = Some(pose.to_vec());
        stats
    }

    /// The clothes as made, where a small top is taken in with the skin that is pressed in under it, or out.
    fn close_to_her(&self) -> Vec<V3> {
        let mut made = self.rig.made.clone();
        self.close.iter().for_each(|(v, t, w)| t.iter().zip(w).for_each(|(s, w)| made[*v as usize] += (self.skin[*s as usize] - self.rig.skin_made[*s as usize]) * *w));
        made
    }

    /// A limb that moves through cloth takes it along on the wrong side. Where the game has a point clear of the skin, and
    /// skin lies between there and where the point is, it goes back at once. So does the side of a top on the far side of an
    /// arm: where her breast is in her arm, the game has no point clear of it.
    fn let_go(&mut self, m: &[Aff], skin: &[V3]) {
        let (body, at) = (&self.body, self.sim.target());
        let mut back: Vec<u32> = (0..at.len() as u32).into_par_iter().with_min_len(256).filter(|&v| {
            let (x, t) = (self.sim.x[v as usize], at[v as usize]);
            (x - t).norm2() > CAUGHT * CAUGHT && body.between(t, x) && body.height(t, 0.05).is_none_or(|h| h > 0.0)
        }).collect();
        back.extend(self.rig.sides.first().into_iter().flat_map(|s| self.rig.arms.beyond(s, m, skin, at, &self.sim.x)));
        self.let_go += back.len();
        back.iter().for_each(|&v| self.sim.x[v as usize] = self.sim.target()[v as usize]);
    }

    /// The answer in the space of the shape as made: it stays right while the bones move on. `share` of the way to it.
    fn take_back(&mut self, hang: &[Aff], share: f32) {
        self.moved = hang.par_iter().zip(&self.rig.made).zip(&self.sim.x).zip(&self.moved).with_min_len(512).map(|(((a, m), x), last)| {
            let by = *x - a.point(*m);
            let len = by.norm();
            let by = if len > MOST { by * (MOST / len) } else { by };
            let new = a.undo_way(by).filter(|b| b.is_finite() && b.norm() < 2.0 * MOST).unwrap_or(V3::ZERO);
            *last + (new - *last) * share
        }).collect();
    }

    /// Where the clothes are after the last update, and where the game has them.
    pub fn shapes(&self) -> (&[V3], &Body, &Cloth) {
        (&self.sim.x, &self.body, &self.sim.cloth)
    }

    /// The layer of the mesh with its points there.
    pub fn layer_of(&self, points: usize) -> Option<usize> {
        self.targets.iter().find(|t| t.part.at.points == points).map(|t| t.layer)
    }

    pub fn made(&self, v: usize) -> V3 {
        self.rig.made[v]
    }

    /// Where the game has the points of `shapes`.
    pub fn target(&self) -> &[V3] {
        self.sim.target()
    }

    /// The last answer with what holds in it, for the rider.
    pub fn held(&mut self) -> Held {
        let pose = self.pose.clone().unwrap_or_else(|| self.rig.bones.iter().map(|b| b.made).collect());
        self.rig.held(&mut self.sheets, self.moved.clone(), &pose, &self.body)
    }

    /// What a mesh is to hold from `garment::BOX` on: its box and its points for the last answer. The second value counts
    /// points at the edge of the box.
    pub fn pack(&self, target: &Target) -> (Vec<u64>, usize) {
        target.pack(|v| self.moved.get(v).copied().unwrap_or(V3::ZERO))
    }

    /// The same for the shape as made.
    pub fn unmoved(target: &Target) -> Vec<u64> {
        let points = target.places.iter().map(|p| target.part.packing.pack([p.x, p.y, p.z].map(f64::from)).0);
        target.part.header[0].into_iter().chain(points).collect()
    }
}
