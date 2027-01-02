//! A towel as one hanging sheet: held only at its top edge, which lies level round her chest. From there it goes out over her
//! breasts and falls from where they are widest, lies on what stands out further down and swings when she moves. The garment's
//! own points are laid onto the sheet, so nothing of how the game or the fit shaped it is left.

use crate::bones::Aff;
use ogc::contact::Body;
use ogc::math::V3;
use rayon::prelude::*;
use std::ops::Range;

const STEP: f32 = 1.0 / 90.0;
/// At most this many steps a frame, and so many to settle at the start.
const STEPS: usize = 3;
const SETTLE: usize = 16;
const ROUNDS: usize = 8;
/// Wrapped round her it turns with her: only this much of her turning is left behind.
const GOES_ROUND: f32 = 0.15;
const KEEPS: f32 = 0.97;
/// Terry is thick and heavy: a point moves with the cloth round it more than on its own, and air does little to it.
const WITH: f32 = 0.6;
const AIR: f32 = 0.25;
/// How much of its way in or out a point loses each step, so the towel does not spring about.
const SETTLES: f32 = 0.2;
const GRAVITY: f32 = 9.81;
/// Cloth gives way to being pushed together far more than to being pulled.
const PUSH: f32 = 0.4;
const BEND: f32 = 0.2;
const OFF: f32 = 0.006;
/// The top edge lies this close on her.
const SNUG: f32 = 0.006;
/// Below what stands out the towel comes back in toward her by at most this much per metre down: it follows her curves and
/// never tucks in under anything.
const IN: f32 = 0.35;
/// How much of the way back to its wrapped shape a point is drawn each step.
const HOLD: f32 = 0.025;
/// A point of the towel is held off her by the nearest of her skin this near, and is put back out when no deeper in than this.
const NEAR: f32 = 0.08;
/// So many rows from the top are stuck on her, round her breasts; all below is loose.
const STUCK: usize = 9;
/// The top edge lies this far off her, and this much of the way into her hollows.
const EDGE: f32 = 0.004;
const HUG: f32 = 0.75;
/// A towel is shorter on her than it was made by what going out over her takes.
const BUST: f32 = 0.1;
/// How much of the way to its shape on her as she is now the towel goes each frame, so no moment stays with it.
const RENEW: f32 = 0.08;
/// So much of the way to what the sheet now is does what is shown go in one frame.
const CALM: f32 = 0.3;
const CLEAR: f32 = 0.005;
const COVERED: f32 = 0.0025;
const UNDER: f32 = 0.006;
/// Once in so many frames: it costs more than the swinging, and she changes slowly.
const EVERY: usize = 6;
/// The hem gets this far round from where the top is, rad.
const TWIST: f32 = 0.35;
/// The wrap's layers lie no further apart than this.
const LAYER: f32 = 0.005;
/// A layer under another is shown this far in: more reads as a black slit along the edge.
/// The towel is two walls. The inner one this far in from the outer: on the same place the two show through each other, black.
const LINING: f32 = 0.018;
/// Her skin under the stuck rows stays this far inside the sheet's faces, not only its points.
const COVER: f32 = 0.008;
/// Her body, seen round her upright middle line: so many directions, so high a slice.
pub(crate) const AROUND: usize = 48;
pub(crate) const SLICE: f32 = 0.025;
pub(crate) const SLICES: usize = 80;
const COLS: usize = 48;
const ROWS: usize = 32;

pub struct Cloth {
    /// Each point of the garment.
    of: Vec<usize>,
    made: Vec<V3>,
    /// Her skin that is no arm: what the cloth lies on, its points and faces.
    body: Vec<u32>,
    faces: Vec<[u32; 3]>,
}

#[derive(Default)]
pub struct State {
    /// The sheet: rows from the top edge down to the hem, each a closed ring.
    x: Vec<V3>,
    was: Vec<V3>,
    /// Lengths across and down.
    across: Vec<f32>,
    down: Vec<f32>,
    /// Where each point lies when the towel is at rest round her, as seen from her chest. The first ring is the top edge.
    rest: Vec<V3>,
    /// The skin under each point of the stuck band, and where that skin was from her chest when `rest` was taken.
    hold: Vec<usize>,
    base: Vec<V3>,
    /// Where `rest` and `base` are on their way to: taken now and then, gone to a little each frame, so it never jumps.
    aim: Vec<V3>,
    next: Vec<V3>,
    /// What was shown of the sheet, as seen from her chest: what is shown next moves there gently, so it never twitches.
    seen: Vec<V3>,
    /// The garment as made, as a tube: its middle, and how high and low each column goes and how far out it is.
    axis: V3,
    high: Vec<f32>,
    hem: Vec<f32>,
    reach: Vec<f32>,
    /// The points of the top edge and of the hem, by column.
    top: Vec<Vec<usize>>,
    foot: Vec<Vec<usize>>,
    /// Of each mesh, the garment's own and then those seen from close by: where on the sheet each point is.
    on: Vec<Vec<(f32, f32, f32)>>,
    left: f32,
    frames: usize,
    /// Her skin as a surface, moved to each pose.
    hers: Option<Body>,
}

/// Her as the sheet meets it: by slice, its middle and how far out she is in each direction.
pub(crate) struct Hers {
    pub(crate) low: f32,
    pub(crate) centre: Vec<V3>,
    pub(crate) out: Vec<f32>,
    /// The same without what the slices above and below add.
    close: Vec<f32>,
    skin: Vec<V3>,
}

impl Hers {
    pub(crate) fn slice(&self, z: f32) -> usize {
        (((z - self.low) / SLICE) as isize).clamp(0, SLICES as isize - 1) as usize
    }

    pub(crate) fn of(skin: impl Iterator<Item = V3> + Clone, mid: V3) -> Hers {
        let low = mid.z - SLICE * SLICES as f32 * 0.75;
        let mut h = Hers { low, centre: Vec::new(), out: vec![0.0; AROUND * SLICES], close: Vec::new(), skin: skin.clone().collect() };
        let skin = skin.filter(|p| p.z >= low && p.z < low + SLICE * SLICES as f32);
        // Each slice of her is seen round its own middle: her breasts and seat lie far to one side of any one line.
        let mut ends = vec![[f32::MAX, f32::MIN, f32::MAX, f32::MIN]; SLICES];
        skin.clone().for_each(|p| { let e = &mut ends[h.slice(p.z)]; *e = [e[0].min(p.x), e[1].max(p.x), e[2].min(p.y), e[3].max(p.y)] });
        h.centre = ends.iter().map(|e| if e[0] <= e[1] { V3 { x: (e[0] + e[1]) * 0.5, y: (e[2] + e[3]) * 0.5, z: 0.0 } } else { mid }).collect();
        for p in skin {
            let j = h.slice(p.z);
            let d = p - h.centre[j];
            let c = &mut h.out[j * AROUND + direction(d)];
            *c = c.max(flat(d));
        }
        // Her skin's points lie apart, and the sheet is coarser than she is: what stands out next to a place counts for it too.
        {
            let had = h.out.clone();
            for j in 0..SLICES {
                for a in 0..AROUND {
                    for k in [a + 1, a + AROUND - 1] {
                        h.out[j * AROUND + a] = h.out[j * AROUND + a].max(had[j * AROUND + k % AROUND])
                    }
                }
            }
            h.close = h.out.clone();
            let had = h.out.clone();
            for j in 0..SLICES {
                for a in 0..AROUND {
                    for (i, k) in [(j.saturating_sub(1), a), ((j + 1).min(SLICES - 1), a)] {
                        h.out[j * AROUND + a] = h.out[j * AROUND + a].max(had[i * AROUND + k % AROUND])
                    }
                }
            }
        }
        h
    }

    /// `p`, or as far out round her middle as all of her in that direction and a little more.
    fn outside(&self, p: V3) -> V3 {
        let j = self.slice(p.z);
        let d = V3 { z: 0.0, ..p - self.centre[j] };
        let (r, her) = (flat(d).max(1e-5), self.out[j * AROUND + direction(d)]);
        if her > 0.0 && r < her + OFF { let k = (her + OFF) / r; V3 { x: self.centre[j].x + d.x * k, y: self.centre[j].y + d.y * k, z: p.z } } else { p }
    }

    /// How far out she is just at height `z`, by direction: what a top edge there lies on. One look at her for a whole ring.
    fn just(&self, z: f32) -> [f32; AROUND] {
        let centre = self.centre[self.slice(z)];
        let mut all = [0.0f32; AROUND];
        for p in self.skin.iter().filter(|p| (p.z - z).abs() < 0.012) {
            let d = V3 { z: 0.0, ..*p - centre };
            let a = direction(d);
            all[a] = all[a].max(flat(d));
        }
        // Only a direction none of her points fell in takes its neighbours': widening every one held the edge off her.
        std::array::from_fn(|a| if all[a] > 0.0 { all[a] } else { all[(a + 1) % AROUND].max(all[(a + AROUND - 1) % AROUND]) })
    }

    /// How far out she is toward `dir` at height `z`, and the point as far out as that and `off` more.
    fn at(&self, z: f32, dir: V3, off: f32) -> (f32, V3) {
        let j = self.slice(z);
        let r = self.out[j * AROUND + direction(dir)];
        (r, V3 { x: self.centre[j].x + dir.x * (r + off), y: self.centre[j].y + dir.y * (r + off), z })
    }
}

impl Cloth {
    pub fn new(made: &[V3], mine: Range<usize>, faces: Vec<[u32; 3]>) -> Option<Cloth> {
        let mut body: Vec<u32> = faces.iter().flatten().copied().collect();
        body.sort_unstable();
        body.dedup();
        (!mine.is_empty()).then(|| Cloth { of: mine.clone().collect(), made: made[mine].to_vec(), body, faces })
    }

    /// The points this is about.
    pub fn points(&self) -> impl Iterator<Item = usize> + '_ {
        self.of.iter().copied()
    }

    /// The garment as made, taken as a tube.
    fn measure(&self, s: &mut State) {
        let e = self.made.iter().fold([f32::MAX, f32::MIN, f32::MAX, f32::MIN], |e, p| [e[0].min(p.x), e[1].max(p.x), e[2].min(p.y), e[3].max(p.y)]);
        s.axis = V3 { x: (e[0] + e[1]) * 0.5, y: (e[2] + e[3]) * 0.5, z: 0.0 };
        let col: Vec<usize> = self.made.iter().map(|p| turned(s.axis, *p) as usize % COLS).collect();
        let ends = |pick: fn(f32, f32) -> f32| {
            let mut all = [f32::NAN; COLS];
            for (p, c) in self.made.iter().zip(&col) { all[*c] = if all[*c].is_finite() { pick(all[*c], p.z) } else { p.z } }
            let had = all;
            (0..COLS).map(|c| { let near: Vec<f32> = (0..5).map(|k| had[(c + COLS + k - 2) % COLS]).filter(|z| z.is_finite()).collect(); near.iter().copied().reduce(pick).unwrap_or(0.0) }).collect::<Vec<f32>>()
        };
        (s.high, s.hem) = (ends(f32::max), ends(f32::min));
        let edge = |of: &[f32]| (0..COLS).map(|c| (0..self.made.len()).filter(|v| col[*v] == c && (self.made[*v].z - of[c]).abs() < 0.015).collect()).collect();
        (s.top, s.foot) = (edge(&s.high), edge(&s.hem));
        s.reach = (0..ROWS * COLS).map(|n| {
            let (j, c) = (n / COLS, n % COLS);
            let z = s.high[c] + (s.hem[c] - s.high[c]) * j as f32 / (ROWS - 1) as f32;
            self.made.iter().zip(&col).filter(|(p, k)| **k == c && (p.z - z).abs() < 0.03).map(|(p, _)| flat(*p - s.axis)).fold(f32::NAN, f32::max)
        }).collect();
        s.on.clear();
    }

    /// Where on the sheet a point lies that is made at `p`: column, row, how far in from the outside.
    fn place(&self, s: &State, p: V3, way: V3, made: &[V3], ways: &[V3]) -> (f32, f32, f32) {
        let turn = turned(s.axis, p);
        let u = turn - 0.5;
        let (c, a) = ((u.floor() as isize).rem_euclid(COLS as isize) as usize, u - u.floor());
        let between = |of: &[f32]| of[c] * (1.0 - a) + of[(c + 1) % COLS] * a;
        let (high, low) = (between(&s.high), between(&s.hem));
        let t = ((high - p.z) / (high - low).max(1e-3)).clamp(0.0, 1.0) * (ROWS - 1) as f32;
        // Outer layer or one under it, nothing in between: every small step would show as a crease.
        // Under: right over this point lies another facing the same way. Both brought onto one place show through each other, black.
        let n = way.normalized();
        let covered = made.iter().zip(ways).any(|(q, w)| {
            let d = *q - p;
            let over = d.dot(n);
            over > COVERED && over < 0.03 && (d - n * over).norm() < 0.012 && w.dot(n) > 0.7 * w.norm()
        });
        let under = if covered { -UNDER } else { 0.0 };
        let radial = V3 { z: 0.0, ..p - s.axis };
        (u, t, under - if way.dot(radial) < 0.4 * way.norm() * radial.norm() { LINING } else { 0.0 })
    }

    /// The top edge in this pose: level, and in each direction on her. With it, which way each column looks and where the fit
    /// has the hem of each.
    fn ring(&self, s: &State, at: &[V3], hers: &Hers) -> (Vec<V3>, Vec<V3>, Vec<f32>) {
        let of = |list: &[usize]| { let (mut all, n) = (V3::ZERO, list.len() as f32); list.iter().for_each(|v| all = all + at[*v]); (n > 0.0).then(|| all * (1.0 / n)) };
        let around = |all: Vec<Option<V3>>| -> Vec<V3> { (0..COLS).map(|c| (0..COLS).find_map(|k| all[(c + k) % COLS].or(all[(c + COLS - k) % COLS])).unwrap_or(V3::ZERO)).collect() };
        let top = around(s.top.iter().map(|l| of(l)).collect());
                // Level: at the height it has in front, where it shows.
        let mut heights: Vec<f32> = top.iter().map(|p| p.z).collect();
        heights.sort_by(f32::total_cmp);
        let z = heights[COLS / 2];
        let centre = hers.centre[hers.slice(z)];
        let mut dir: Vec<V3> = top.iter().map(|p| V3 { z: 0.0, ..*p - centre }.normalized()).collect();
        for _ in 0..3 {
            let had = dir.clone();
            (0..COLS).for_each(|c| dir[c] = (had[(c + COLS - 1) % COLS] + had[c] * 2.0 + had[(c + 1) % COLS]).normalized());
        }
        let band = hers.just(z);
        let mut r: Vec<f32> = dir.iter().zip(&top).map(|(d, p)| { let r = band[direction(*d)]; if r > 0.0 { r + EDGE } else { flat(*p - centre) } }).collect();
        for _ in 0..3 {
            let had = r.clone();
            (0..COLS).for_each(|c| r[c] = had[c].max((had[(c + COLS - 1) % COLS] + 2.0 * had[c] + had[(c + 1) % COLS]) * 0.25));
        }
        wrap(&mut r, &dir, 1.0);
        let ring = dir.iter().zip(&r).map(|(d, r)| V3 { x: centre.x + d.x * r, y: centre.y + d.y * r, z }).collect();
        // Its length is its own: not what she or the pose makes of it. Level like the top.
        let mut long: Vec<f32> = s.high.iter().zip(&s.hem).map(|(a, b)| a - b).collect();
        long.sort_by(f32::total_cmp);
        let hem = vec![z - (long[COLS / 2] - BUST).max(0.15); COLS];
        (ring, dir, hem)
    }

    /// The sheet as it lies at rest on her: out over what stands out, and below that back in only little by little.
    fn shape(&self, ring: &[V3], dir: &[V3], hem: &[f32], hers: &Hers) -> Vec<V3> {
        let top = ring[0].z;
        let mut x = ring.to_vec();
        let mut far: Vec<f32> = ring.iter().map(|p| flat(*p - hers.centre[hers.slice(top)])).collect();
        for j in 1..ROWS {
            let z: Vec<f32> = (0..COLS).map(|c| top + (hem[c] - top) * j as f32 / (ROWS - 1) as f32).collect();
            let band = (j < STUCK).then(|| hers.just(z[0]));
            for c in 0..COLS {
                let her = if let Some(band) = &band { band[direction(dir[c])] + EDGE } else { hers.at(z[c], dir[c], 0.0).0 + OFF };
                // In front it hangs from her breasts and does not go back in under them.
                let front = (1.0 - ((c as f32 - (COLS * 3 / 4) as f32).abs() - 4.0) / 4.0).clamp(0.0, 1.0);
                far[c] = her.max(far[c] - IN * (1.0 - 0.9 * front) * (x[(j - 1) * COLS + c].z - z[c]));
            }
            // Wrapped tight round her: straight across every hollow.
            // Down the stuck rows it goes from hugging her to hanging straight across.
            wrap(&mut far, dir, (1.0 - (j as f32 / STUCK as f32)).clamp(0.0, 1.0));
            for c in 0..COLS {
                let centre = hers.centre[hers.slice(z[c])];
                x.push(V3 { x: centre.x + dir[c].x * far[c], y: centre.y + dir[c].y * far[c], z: z[c] });
            }
        }
        // Evened out, outward only: single points of her skin make it uneven.
        for _ in 0..2 {
            let had = x.clone();
            for j in 1..ROWS - 1 {
                for c in 0..COLS {
                    let v = j * COLS + c;
                    let even = (had[v - COLS] + had[v + COLS] + had[j * COLS + (c + 1) % COLS] + had[j * COLS + (c + COLS - 1) % COLS]) * 0.25;
                    let centre = hers.centre[hers.slice(had[v].z)];
                    if flat(even - centre) > flat(had[v] - centre) { x[v] = V3 { z: had[v].z, ..even } }
                }
            }
        }
        cover(&mut x, ring[0].z, hem, dir, hers);
        x
    }

    fn start(&self, s: &mut State, at: &[V3], ring: &[V3], dir: &[V3], hem: &[f32], hers: &Hers, skin: &[V3]) {
        let x = self.shape(ring, dir, hem, hers);
        s.across = (0..ROWS * COLS).map(|v| flat(x[v / COLS * COLS + (v + 1) % COLS] - x[v])).collect();
        s.down = (0..(ROWS - 1) * COLS).map(|v| (x[v + COLS] - x[v]).norm()).collect();
        s.was = x.clone();
        s.x = x;
        let chest = Frame::of(&s.top, at);
        s.rest = s.x.iter().map(|p| chest.from(*p)).collect();
        s.hold = s.x[..STUCK * COLS].par_iter().map(|p| {
            self.body.iter().map(|v| *v as usize).filter(|v| *v < skin.len()).min_by(|a, b| (skin[*a] - *p).norm().total_cmp(&(skin[*b] - *p).norm())).unwrap_or(0)
        }).collect();
        s.base = s.hold.iter().map(|v| chest.from(skin.get(*v).copied().unwrap_or(V3::ZERO))).collect();
        s.aim.clear();
        s.seen.clear();
        s.left = 0.0;
    }

    /// `to`: where the fit has each point of the garment, in the pose. `near`: the meshes seen from close by, as made. `skin`:
    /// hers in the pose. `turn` and `wind`: how she turns and the air goes by. Gives, for the garment and then each of those,
    /// where each point is.
    pub fn go(&self, s: &mut State, to: impl Fn(usize) -> V3, near: &[&[V3]], ways: &[Vec<V3>], skin: &[V3], dt: f32, (turn, wind): (f32, V3)) -> Vec<Vec<V3>> {
        let at: Vec<V3> = self.of.iter().map(|v| to(*v)).collect();
        let new = s.x.len() != ROWS * COLS || !(0.0..0.5).contains(&dt);
        if new { self.measure(s) }
        let mid = middle(s.top.iter().flatten().map(|v| at[*v]));
        let hers = Hers::of(self.body.iter().filter_map(|v| skin.get(*v as usize).copied()), mid);
        let (ring, dir, hem) = self.ring(s, &at, &hers);
        if new { self.start(s, &at, &ring, &dir, &hem, &hers, skin) }
        // The top edge goes with her chest, however she bends: below it the towel falls.
        let chest = Frame::of(&s.top, &at);
        // While she is about upright its shape is taken from her as she is now, little by little: size, breasts and pose change.
        // Her chest at rest already reads a little tipped: a tight limit here left the towel as the shower's animation made it.
        s.frames += 1;
        // Where the skin under the band has got to: her breasts move, and what lies on them moves with them.
        let under: Vec<V3> = s.hold.iter().map(|v| chest.from(skin.get(*v).copied().unwrap_or(V3::ZERO))).collect();
        if !new && chest.up.z > 0.9 && (s.aim.is_empty() || s.frames % EVERY == 0) {
            s.aim = self.shape(&ring, &dir, &hem, &hers).iter().map(|p| chest.from(*p)).collect();
            s.next = under.clone();
        }
        if !new && !s.aim.is_empty() {
            for (rest, p) in s.rest.iter_mut().zip(&s.aim) { *rest = *rest + (*p - *rest) * RENEW }
            for (base, p) in s.base.iter_mut().zip(&s.next) { *base = *base + (*p - *base) * RENEW }
            for v in 0..ROWS * COLS {
                let next = v / COLS * COLS + (v + 1) % COLS;
                s.across[v] = flat(s.rest[next] - s.rest[v]);
                if v + COLS < ROWS * COLS { s.down[v] = (s.rest[v + COLS] - s.rest[v]).norm() }
            }
        }
        // Evened over its neighbours, so no single point of skin makes a spike.
        let mut moved: Vec<V3> = under.iter().zip(&s.base).map(|(now, was)| *now - *was).collect();
        for _ in 0..3 {
            let had = moved.clone();
            for v in 0..moved.len() {
                let (j, c) = (v / COLS, v % COLS);
                let sum = had[j * COLS + (c + 1) % COLS] + had[j * COLS + (c + COLS - 1) % COLS] + had[j.saturating_sub(1) * COLS + c] + had[(j + 1).min(STUCK - 1) * COLS + c];
                moved[v] = (had[v] * 2.0 + sum) * (1.0 / 6.0);
            }
        }
        // And a little off her: between these points her nipples come through, the more as they move.
        let stuck: Vec<V3> = (0..moved.len()).map(|v| {
            let p = chest.to(s.rest[v] + moved[v]);
            p + V3 { z: 0.0, ..p - hers.centre[hers.slice(p.z)] }.normalized() * CLEAR
        }).collect();
        let ring: Vec<V3> = stuck[..COLS].to_vec();
        // How far she is from upright: the lower part is then left to hang.
        let lean = ((chest.up.z - 0.7) / 0.25).clamp(0.0, 1.0);
        match &mut s.hers {
            Some(b) if !new => b.set(&self.body.iter().map(|v| skin.get(*v as usize).copied().unwrap_or(V3::ZERO)).collect::<Vec<_>>()),
            had => *had = body_of(skin, &self.body, &self.faces),
        }
        let Some(body) = &s.hers else { return Vec::new() };
        let her = Surface { body, mid: &hers };
        // Bent over she creases, and the cloth's flat faces need more room over that.
        let room = 0.012 * (1.0 - chest.up.z.clamp(0.0, 1.0).powi(4));
        let n = ROWS * COLS;
        let (sin, cos) = (-turn * GOES_ROUND * dt.min(0.1)).sin_cos();
        let spun = |p: V3| V3 { x: cos * p.x - sin * p.y, y: sin * p.x + cos * p.y, z: p.z };
        if !new && turn != 0.0 { (COLS..n).for_each(|v| (s.x[v], s.was[v]) = (spun(s.x[v]), spun(s.was[v]))) }
        s.left = (s.left + dt).min(STEP * STEPS as f32);
        let steps = if new { SETTLE } else { (s.left / STEP) as usize };
        if !new { s.left -= steps as f32 * STEP }
        let pull = (V3 { x: 0.0, y: 0.0, z: -GRAVITY } + wind * AIR) * (STEP * STEP);
        let start: Vec<V3> = s.x[..COLS].to_vec();
        let quad = |v: usize| { let (j, c) = (v / COLS, (v + 1) % COLS); [v, j * COLS + c, v + COLS, j * COLS + c + COLS] };
        // Where she is nearest is looked up once a frame, not once a step: a slow frame would else make the next one slower.
        let (by, faces): (Vec<Option<(V3, V3)>>, Vec<Option<(V3, V3)>>) = if steps == 0 { (Vec::new(), Vec::new()) } else {
            let x = &s.x;
            (x.par_iter().with_min_len(64).map(|p| her.near(*p)).collect(),
             (0..n - COLS).into_par_iter().with_min_len(64).map(|v| (v >= (STUCK - 1) * COLS).then(|| her.near(quad(v).iter().fold(V3::ZERO, |a, &k| a + x[k]) * 0.25)).flatten()).collect())
        };
        for k in 0..steps {
            let part = (k + 1) as f32 / steps as f32;
            for c in 0..COLS { s.x[c] = start[c] + (ring[c] - start[c]) * part; s.was[c] = s.x[c] }
            for v in COLS..STUCK * COLS { s.x[v] = stuck[v]; s.was[v] = s.x[v] }
            let going: Vec<V3> = s.x.iter().zip(&s.was).map(|(x, was)| *x - *was).collect();
            for v in STUCK * COLS..n {
                let (j, c) = (v / COLS, v % COLS);
                let round = (going[j * COLS + (c + 1) % COLS] + going[j * COLS + (c + COLS - 1) % COLS] + going[v - COLS] + going[(v + COLS).min(n - COLS + c)]) * 0.25;
                let go = (going[v] * (1.0 - WITH) + round * WITH) * KEEPS;
                s.was[v] = s.x[v];
                s.x[v] = s.x[v] + go + pull;
                let target = chest.to(s.rest[v]);
                let d = target - s.x[v];
                let by = d - chest.up * d.dot(chest.up);
                let far = by.norm();
                if far > 1e-5 {
                    let out = by * (1.0 / far);
                    s.was[v] = s.was[v] + out * ((s.x[v] - s.was[v]).dot(out) * SETTLES);
                    let held = HOLD * if j < STUCK + 4 { 1.0 } else { lean };
                    s.x[v] = s.x[v] + by * held;
                    s.was[v] = s.was[v] + by * held;
                }
            }
            for _ in 0..ROUNDS {
                let keep = |x: &mut [V3], a: usize, b: usize, l: f32, stiff: f32, push: f32| {
                    let (wa, wb) = ((a >= STUCK * COLS) as u8 as f32, (b >= STUCK * COLS) as u8 as f32);
                    if wa + wb == 0.0 { return }
                    let d = x[b] - x[a];
                    let far = d.norm().max(1e-6);
                    let by = d * ((far - l) / far * stiff * if far < l { push } else { 1.0 } / (wa + wb));
                    x[a] = x[a] + by * wa;
                    x[b] = x[b] - by * wb;
                };
                for j in 0..ROWS {
                    for c in 0..COLS {
                        let (v, next) = (j * COLS + c, j * COLS + (c + 1) % COLS);
                        keep(&mut s.x, v, next, s.across[v], 0.6, PUSH);
                        keep(&mut s.x, v, j * COLS + (c + 2) % COLS, s.across[v] + s.across[next], BEND, 1.0);
                        if j + 1 < ROWS { keep(&mut s.x, v, v + COLS, s.down[v], 1.0, 0.5) }
                        if j + 2 < ROWS { keep(&mut s.x, v, v + 2 * COLS, s.down[v] + s.down[v + COLS], BEND, 1.0) }
                    }
                }
                // Nothing into her, whichever way she is bent.
                for (v, face) in faces.iter().enumerate() {
                    let Some((p, out)) = face else { continue };
                    let corners = quad(v);
                    let depth = (corners.iter().fold(V3::ZERO, |a, &k| a + s.x[k]) * 0.25 - *p).dot(*out) - OFF - room;
                    if depth < 0.0 { corners.iter().filter(|k| **k >= STUCK * COLS).for_each(|&k| s.x[k] = s.x[k] - *out * depth) }
                }
                for v in STUCK * COLS..n {
                    let Some((p, out)) = by[v] else { continue };
                    let depth = (s.x[v] - p).dot(out) - OFF - room;
                    if depth < 0.0 {
                        s.x[v] = s.x[v] - out * depth;
                        // It does not slide freely where it lies on her.
                        s.was[v] = s.was[v] + (s.x[v] - s.was[v]) * 0.5;
                    }
                }
            }
            // And round all of her, whatever a leg does in one step: a wrapped towel has both legs inside it. A leg that has
            // swung through the sheet finds no face to push it back by.
            if chest.up.z > 0.9 {
                for v in STUCK * COLS..n {
                    let p = hers.outside(s.x[v]);
                    (s.x[v], s.was[v]) = (p, s.was[v] + (p - s.x[v]) * 0.7);
                }
            }
        }
        if s.x.iter().any(|p| !p.is_finite()) { s.x.clear(); return Vec::new() }
        if s.on.len() != near.len() + 1 || s.on.iter().skip(1).zip(near).any(|(on, m)| on.len() != m.len()) {
            // `ways`: out of each point as made, of the garment and then of each mesh seen from close by.
            s.on = std::iter::once(self.made.as_slice()).chain(near.iter().copied()).zip(ways).map(|(made, ways)| made.par_iter().zip(ways.par_iter()).map(|(p, w)| self.place(s, *p, *w, made, ways)).collect()).collect();
        }
        // What is shown is evened out: the sheet's little buckles are none of the towel's.
        let mut sheet = s.x.clone();
        for _ in 0..3 {
            let had = sheet.clone();
            for j in 1..ROWS {
                for c in 0..COLS {
                    let side = (had[j * COLS + (c + 1) % COLS] + had[j * COLS + (c + COLS - 1) % COLS]) * 0.25;
                    let tall = if j + 1 < ROWS { (had[(j - 1) * COLS + c] + had[(j + 1) * COLS + c]) * 0.5 } else { had[j * COLS + c] };
                    sheet[j * COLS + c] = had[j * COLS + c] * 0.25 + side * 1.0 + tall * 0.25;
                }
            }
        }
        sheet[STUCK * COLS..].par_iter_mut().with_min_len(64).for_each(|p| *p = her.off(*p, OFF + room));
        if chest.up.z > 0.9 { round(&mut sheet, &hers) }
        if s.seen.len() == sheet.len() {
            for (p, had) in sheet.iter_mut().zip(&s.seen) { let had = chest.to(*had); *p = had + (*p - had) * CALM }
        }
        s.seen = sheet.iter().map(|p| chest.from(*p)).collect();
        // The band on her breasts is not calmed: it goes as she goes.
        sheet[..STUCK * COLS].copy_from_slice(&stuck);
        let lie = |&(u, t, off): &(f32, f32, f32)| {
            let (c, a) = ((u.floor() as isize).rem_euclid(COLS as isize) as usize, u - u.floor());
            let (j, b) = ((t as usize).min(ROWS - 2), t - (t as usize).min(ROWS - 2) as f32);
            let p = |j: usize, c: usize| sheet[j * COLS + c % COLS];
            let here = (p(j, c) * (1.0 - a) + p(j, c + 1) * a) * (1.0 - b) + (p(j + 1, c) * (1.0 - a) + p(j + 1, c + 1) * a) * b;
            let here = here + V3 { z: 0.0, ..here - hers.centre[hers.slice(here.z)] }.normalized() * off;
            // The garment's faces are flat between their points, she is round: no point lies closer on her than this.
            // Where it is stuck on her its shape is already clear of her: moving single points there makes spikes.
            let _ = t;
            here
        };
        s.on.iter().map(|on| on.iter().map(lie).collect()).collect()
    }
}

/// Her chest as the towel's top edge has it: a middle and three ways.
struct Frame { mid: V3, right: V3, front: V3, up: V3 }

impl Frame {
    fn of(top: &[Vec<usize>], at: &[V3]) -> Frame {
        let of = |from: usize| middle((from..from + COLS / 4).flat_map(|c| top[c % COLS].iter().map(|v| at[*v])));
        // Columns count round from her right side by the angle, a quarter each way.
        let e = COLS / 8;
        let (a, b, c, d) = (of(COLS - e), of(COLS / 4 - e), of(COLS / 2 - e), of(COLS * 3 / 4 - e));
        let mid = (a + b + c + d) * 0.25;
        let right = (c - a).normalized();
        let front = d - b;
        let front = (front - right * front.dot(right)).normalized();
        let up = right.cross(front).normalized();
        Frame { mid, right, front, up }
    }
    fn from(&self, p: V3) -> V3 { let d = p - self.mid; V3 { x: d.dot(self.right), y: d.dot(self.front), z: d.dot(self.up) } }
    fn to(&self, p: V3) -> V3 { self.mid + self.right * p.x + self.front * p.y + self.up * p.z }
}

/// Her skin in this pose, as a surface: what the cloth is kept off. As for the skirt, the nearest place on a face and the way
/// out there, not the nearest point, and only skin that looks the way the cloth does: the other leg does not take it.
struct Surface<'a> { body: &'a Body, mid: &'a Hers }

impl Surface<'_> {
    /// The place on her nearest `p` and the way out there, when cloth at `p` is nearer than `by` or inside.
    fn near(&self, p: V3) -> Option<(V3, V3)> {
        let (q, n, d) = self.body.nearest(p, NEAR)?;
        let way = V3 { z: 0.0, ..p - self.mid.centre[self.mid.slice(p.z)] }.normalized();
        let h = (p - q).dot(n);
        (n.dot(way) > -0.2 && (h > -1e-3 || h < -0.6 * d)).then_some((q, n))
    }

    /// `p`, or where it has to go to lie `by` off her.
    fn off(&self, p: V3, by: f32) -> V3 {
        let Some((q, n)) = self.near(p) else { return p };
        let h = (p - q).dot(n);
        if h < by { p + n * (by - h) } else { p }
    }
}

/// Her faces, on their own points and wound so that they look out of her.
fn body_of(skin: &[V3], points: &[u32], faces: &[[u32; 3]]) -> Option<Body> {
    let at: Vec<V3> = points.iter().map(|v| skin.get(*v as usize).copied().unwrap_or(V3::ZERO)).collect();
    let mut tris: Vec<[u32; 3]> = faces.iter().filter_map(|f| { let t = f.map(|v| points.binary_search(&v)); Some([t[0].ok()? as u32, t[1].ok()? as u32, t[2].ok()? as u32]) }).collect();
    if tris.is_empty() { return None }
    let mid = middle(at.iter().copied());
    let volume: f32 = tris.iter().map(|t| { let [a, b, c] = t.map(|v| at[v as usize] - mid); a.dot(b.cross(c)) }).sum();
    if volume < 0.0 { tris.iter_mut().for_each(|t| t.swap(1, 2)) }
    Some(Body::new(at.len(), &tris, &at))
}

/// Draws a ring tight: where it would dip in between its neighbours it goes straight across.
fn taut(r: &mut [f32], dir: &[V3]) {
    let cross = |a: V3, b: V3| a.x * b.y - a.y * b.x;
    for _ in 0..40 {
        for c in 0..COLS {
            let (i, k) = ((c + COLS - 1) % COLS, (c + 1) % COLS);
            let a = dir[i] * r[i];
            let e = dir[k] * r[k] - a;
            let by = cross(dir[c], e);
            if by.abs() > 1e-6 { let t = cross(a, e) / by; if t > r[c] && t < r[c] + 0.3 { r[c] = t } }
        }
    }
}

/// Straight across the cleavage, and elsewhere `hug` of the way into her hollows: a towel pulled tight presses in beside the
/// breasts, and held straight from them to her sides it stands a hand's breadth off her. Columns count round from her right,
/// her front at three quarters.
fn wrap(r: &mut [f32], dir: &[V3], hug: f32) {
    let own = r.to_vec();
    taut(r, dir);
    for c in 0..COLS {
        let from_front = (c as f32 - (COLS * 3 / 4) as f32).abs();
        let straight = (1.0 - (from_front - 3.0) / 4.0).clamp(0.0, 1.0);
        let keep = 1.0 - HUG * hug * (1.0 - straight);
        r[c] = own[c] + (r[c] - own[c]) * keep;
    }
}
/// Raises the stuck rows wherever a point of her skin would come through a face between their points.
fn cover(x: &mut [V3], top: f32, hem: &[f32], dir: &[V3], hers: &Hers) {
    const DOWN: usize = STUCK + 2;
    let angle = |d: V3| d.y.atan2(d.x);
    let from: Vec<f32> = dir.iter().map(|d| angle(*d)).collect();
    let turn = |a: f32, b: f32| (b - a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    let long = (top - hem[0]).max(0.1) / (ROWS - 1) as f32;
    let r: Vec<f32> = x.iter().take(DOWN * COLS).map(|p| flat(*p - hers.centre[hers.slice(p.z)])).collect();
    let mut need = vec![0.0f32; DOWN * COLS];
    for p in hers.skin.iter().filter(|p| p.z <= top + 0.005 && p.z > top - long * (DOWN - 1) as f32) {
        let d = V3 { z: 0.0, ..*p - hers.centre[hers.slice(p.z)] };
        let a = angle(d);
        let Some((c, k, share)) = (0..COLS).find_map(|c| {
            let k = (c + 1) % COLS;
            let (wide, into) = (turn(from[c], from[k]), turn(from[c], a));
            (wide.abs() > 1e-4 && into * wide >= 0.0 && into.abs() <= wide.abs()).then(|| (c, k, into / wide))
        }) else { continue };
        let t = ((top - p.z) / long).clamp(0.0, (DOWN - 1) as f32 - 1e-3);
        let (j, b) = (t as usize, t.fract());
        let at = [j * COLS + c, j * COLS + k, (j + 1) * COLS + c, (j + 1) * COLS + k];
        let sheet = (r[at[0]] * (1.0 - share) + r[at[1]] * share) * (1.0 - b) + (r[at[2]] * (1.0 - share) + r[at[3]] * share) * b;
        let short = flat(d) + COVER - sheet;
        // Far outside it is not hers to hold: an arm, or a point seen from a middle far off.
        if short > 0.0 && short < 0.05 { at.iter().for_each(|v| need[*v] = need[*v].max(short)) }
    }
    for (v, by) in need.iter().enumerate().filter(|n| *n.1 > 0.0) {
        let out = V3 { z: 0.0, ..x[v] - hers.centre[hers.slice(x[v].z)] }.normalized();
        x[v] = x[v] + out * *by;
    }
}
/// The free rows out round all of her, as a swell and not point by point: single points pushed out stood as dents outward.
fn round(sheet: &mut [V3], hers: &Hers) {
    let n = ROWS * COLS;
    let need: Vec<f32> = sheet.iter().enumerate().map(|(v, p)| if v < STUCK * COLS { 0.0 } else { (hers.outside(*p) - *p).norm() }).collect();
    // Widened to its neighbourhood first and then averaged: a point's push grown straight out of the sheet stays a point.
    let mut push = need.clone();
    let pass = |push: &mut Vec<f32>, of: fn(&[f32]) -> f32| {
        let had = push.clone();
        for v in STUCK * COLS..n {
            let (j, c) = (v / COLS, v % COLS);
            let at = |j: usize, c: usize| had[j * COLS + c % COLS];
            let (up, down) = (j - 1, (j + 1).min(ROWS - 1));
            push[v] = of(&[at(j, c), at(j, c + 1), at(j, c + COLS - 1), at(up, c), at(down, c)]);
        }
    };
    for _ in 0..4 { pass(&mut push, |a| a.iter().copied().fold(0.0, f32::max)) }
    for _ in 0..16 { pass(&mut push, |a| a.iter().sum::<f32>() / a.len() as f32) }
    // What the averaging took below a point's own need is little, and the free rows have room for it.
    for (v, p) in sheet.iter_mut().enumerate().skip(STUCK * COLS).filter(|x| push[x.0] > 0.0) {
        let out = V3 { z: 0.0, ..*p - hers.centre[hers.slice(p.z)] }.normalized();
        *p = *p + out * push[v];
    }
}
fn turned(axis: V3, p: V3) -> f32 {
    ((p.y - axis.y).atan2(p.x - axis.x) / std::f32::consts::TAU + 0.5) * COLS as f32
}

pub(crate) fn flat(d: V3) -> f32 { d.x.hypot(d.y) }

pub(crate) fn direction(d: V3) -> usize {
    (((d.y.atan2(d.x) / std::f32::consts::TAU + 0.5) * AROUND as f32) as usize).min(AROUND - 1)
}

pub(crate) fn middle(p: impl Iterator<Item = V3>) -> V3 {
    let (mut all, mut n) = (V3::ZERO, 0.0);
    p.for_each(|p| { all = all + p; n += 1.0 });
    all * (1.0 / f32::max(n, 1.0))
}

/// How far a point moves as made, to be where the simulation has it.
pub fn back(hang: &Aff, made: V3, to: V3) -> Option<V3> {
    hang.undo_way(to - hang.point(made)).filter(|d| d.is_finite() && d.norm() < 1.0)
}
