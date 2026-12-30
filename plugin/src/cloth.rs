//! A towel as one hanging sheet: held only at its top edge, which lies level round her chest. From there it goes out over her
//! breasts and falls from where they are widest, lies on what stands out further down and swings when she moves. The garment's
//! own points are laid onto the sheet, so nothing of how the game or the fit shaped it is left.

use crate::bones::Aff;
use ogc::math::V3;
use std::ops::Range;

const STEP: f32 = 1.0 / 90.0;
/// At most this many steps a frame, and so many to settle at the start.
const STEPS: usize = 3;
const SETTLE: usize = 60;
const ROUNDS: usize = 8;
const KEEPS: f32 = 0.98;
const GRAVITY: f32 = 9.81;
/// Cloth gives way to being pushed together far more than to being pulled.
const PUSH: f32 = 0.15;
const BEND: f32 = 0.04;
const OFF: f32 = 0.01;
/// The hem gets this far round from where the top is, rad.
const TWIST: f32 = 0.35;
/// The wrap's layers lie no further apart than this.
const LAYER: f32 = 0.005;
/// Her body, seen round her upright middle line: so many directions, so high a slice.
const AROUND: usize = 48;
const SLICE: f32 = 0.025;
const SLICES: usize = 80;
const COLS: usize = 48;
const ROWS: usize = 32;

pub struct Cloth {
    /// Each point of the garment.
    of: Vec<usize>,
    made: Vec<V3>,
    /// Her skin that is no arm: what the cloth lies on.
    body: Vec<u32>,
}

#[derive(Default)]
pub struct State {
    /// The sheet: rows from the top edge down to the hem, each a closed ring.
    x: Vec<V3>,
    was: Vec<V3>,
    /// Lengths across and down.
    across: Vec<f32>,
    down: Vec<f32>,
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
}

/// Her as the sheet meets it: by slice, its middle and how far out she is in each direction.
struct Hers {
    low: f32,
    centre: Vec<V3>,
    out: Vec<f32>,
}

impl Hers {
    fn slice(&self, z: f32) -> usize {
        (((z - self.low) / SLICE) as isize).clamp(0, SLICES as isize - 1) as usize
    }

    fn of(skin: impl Iterator<Item = V3> + Clone, mid: V3) -> Hers {
        let low = mid.z - SLICE * SLICES as f32 * 0.75;
        let mut h = Hers { low, centre: Vec::new(), out: vec![0.0; AROUND * SLICES] };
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
                    for (i, k) in [(j, a + 1), (j, a + AROUND - 1), (j.saturating_sub(1), a), ((j + 1).min(SLICES - 1), a)] {
                        h.out[j * AROUND + a] = h.out[j * AROUND + a].max(had[i * AROUND + k % AROUND])
                    }
                }
            }
        }
        h
    }

    /// How far out she is toward `dir` at height `z`, and the point as far out as that and `off` more.
    fn at(&self, z: f32, dir: V3, off: f32) -> (f32, V3) {
        let j = self.slice(z);
        let r = self.out[j * AROUND + direction(dir)];
        (r, V3 { x: self.centre[j].x + dir.x * (r + off), y: self.centre[j].y + dir.y * (r + off), z })
    }
}

impl Cloth {
    pub fn new(made: &[V3], mine: Range<usize>, body: Vec<u32>) -> Option<Cloth> {
        (!mine.is_empty()).then(|| Cloth { of: mine.clone().collect(), made: made[mine].to_vec(), body })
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
    fn place(&self, s: &State, p: V3) -> (f32, f32, f32) {
        let turn = turned(s.axis, p);
        let u = turn - 0.5;
        let (c, a) = ((u.floor() as isize).rem_euclid(COLS as isize) as usize, u - u.floor());
        let between = |of: &[f32]| of[c] * (1.0 - a) + of[(c + 1) % COLS] * a;
        let (high, low) = (between(&s.high), between(&s.hem));
        let t = ((high - p.z) / (high - low).max(1e-3)).clamp(0.0, 1.0) * (ROWS - 1) as f32;
        let out = s.reach[(t.round() as usize) * COLS + turn as usize % COLS];
        // Outer layer or one under it, nothing in between: every small step would show as a crease.
        (u, t, if out.is_finite() && out - flat(p - s.axis) > 2.0 * LAYER { -LAYER } else { 0.0 })
    }

    /// The top edge in this pose: level, and in each direction on her. With it, which way each column looks and where the fit
    /// has the hem of each.
    fn ring(&self, s: &State, at: &[V3], hers: &Hers) -> (Vec<V3>, Vec<V3>, Vec<f32>) {
        let of = |list: &[usize]| { let (mut all, n) = (V3::ZERO, list.len() as f32); list.iter().for_each(|v| all = all + at[*v]); (n > 0.0).then(|| all * (1.0 / n)) };
        let around = |all: Vec<Option<V3>>| -> Vec<V3> { (0..COLS).map(|c| (0..COLS).find_map(|k| all[(c + k) % COLS].or(all[(c + COLS - k) % COLS])).unwrap_or(V3::ZERO)).collect() };
        let top = around(s.top.iter().map(|l| of(l)).collect());
        let foot = around(s.foot.iter().map(|l| of(l)).collect());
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
        let mut r: Vec<f32> = dir.iter().zip(&top).map(|(d, p)| { let r = hers.at(z, *d, 0.0).0; if r > 0.0 { r + OFF } else { flat(*p - centre) } }).collect();
        for _ in 0..3 {
            let had = r.clone();
            (0..COLS).for_each(|c| r[c] = had[c].max((had[(c + COLS - 1) % COLS] + 2.0 * had[c] + had[(c + 1) % COLS]) * 0.25));
        }
        let ring = dir.iter().zip(&r).map(|(d, r)| V3 { x: centre.x + d.x * r, y: centre.y + d.y * r, z }).collect();
        let mut hem: Vec<f32> = foot.iter().map(|p| p.z).collect();
        for _ in 0..3 {
            let had = hem.clone();
            (0..COLS).for_each(|c| hem[c] = (had[(c + COLS - 1) % COLS] + 2.0 * had[c] + had[(c + 1) % COLS]) * 0.25);
        }
        (ring, dir, hem)
    }

    /// Lays the sheet out as it comes to rest: out over what stands out, and never back in below it.
    fn start(&self, s: &mut State, ring: &[V3], dir: &[V3], hem: &[f32], hers: &Hers) {
        let top = ring[0].z;
        let mut x = ring.to_vec();
        let mut far: Vec<f32> = ring.iter().map(|p| flat(*p - hers.centre[hers.slice(top)])).collect();
        for j in 1..ROWS {
            let row: Vec<(f32, f32)> = (0..COLS).map(|c| {
                let z = top + (hem[c] - top) * j as f32 / (ROWS - 1) as f32;
                let her = hers.at(z, dir[c], 0.0).0;
                far[c] = far[c].max(her + OFF);
                (z, far[c])
            }).collect();
            for c in 0..COLS {
                let (z, r) = row[c];
                let smooth = r.max((row[(c + COLS - 1) % COLS].1 + 2.0 * r + row[(c + 1) % COLS].1) * 0.25);
                let centre = hers.centre[hers.slice(z)];
                x.push(V3 { x: centre.x + dir[c].x * smooth, y: centre.y + dir[c].y * smooth, z });
            }
        }
        // No ring is shorter than the one above: the cloth has nothing that draws it in.
        s.across = Vec::with_capacity(ROWS * COLS);
        for j in 0..ROWS {
            for c in 0..COLS {
                let here = flat(x[j * COLS + (c + 1) % COLS] - x[j * COLS + c]);
                s.across.push(if j == 0 { here } else { here.max(s.across[(j - 1) * COLS + c]) });
            }
        }
        s.down = (0..(ROWS - 1) * COLS).map(|v| (x[v + COLS] - x[v]).norm()).collect();
        s.was = x.clone();
        s.x = x;
        s.left = 0.0;
    }

    /// `to`: where the fit has each point of the garment, in the pose. `near`: the meshes seen from close by, as made. `skin`:
    /// hers in the pose. `turn` and `wind`: how she turns and the air goes by. Gives, for the garment and then each of those,
    /// where each point is.
    pub fn go(&self, s: &mut State, to: impl Fn(usize) -> V3, near: &[&[V3]], skin: &[V3], dt: f32, (turn, wind): (f32, V3)) -> Vec<Vec<V3>> {
        let at: Vec<V3> = self.of.iter().map(|v| to(*v)).collect();
        let new = s.x.len() != ROWS * COLS || !(0.0..0.5).contains(&dt);
        if new { self.measure(s) }
        let mid = middle(s.top.iter().flatten().map(|v| at[*v]));
        let hers = Hers::of(self.body.iter().filter_map(|v| skin.get(*v as usize).copied()), mid);
        let (ring, dir, hem) = self.ring(s, &at, &hers);
        if new {
            self.start(s, &ring, &dir, &hem, &hers);
            // A towel is as long as it is: what it takes to go out over her is missing at the hem.
            let lifted: Vec<f32> = (0..COLS).map(|c| {
                let path: f32 = (0..ROWS - 1).map(|j| s.down[j * COLS + c]).sum();
                (hem[c] + (path - (s.high[c] - s.hem[c])).max(0.0)).min(ring[c].z - 0.1)
            }).collect();
            self.start(s, &ring, &dir, &lifted, &hers);
        }
        let n = ROWS * COLS;
        let (sin, cos) = (-turn * dt.min(0.1)).sin_cos();
        let spun = |p: V3| V3 { x: cos * p.x - sin * p.y, y: sin * p.x + cos * p.y, z: p.z };
        if !new && turn != 0.0 { (COLS..n).for_each(|v| (s.x[v], s.was[v]) = (spun(s.x[v]), spun(s.was[v]))) }
        s.left = (s.left + dt).min(STEP * STEPS as f32);
        let steps = if new { SETTLE } else { (s.left / STEP) as usize };
        if !new { s.left -= steps as f32 * STEP }
        let pull = (V3 { x: 0.0, y: 0.0, z: -GRAVITY } + wind) * (STEP * STEP);
        let start: Vec<V3> = s.x[..COLS].to_vec();
        for k in 0..steps {
            let part = (k + 1) as f32 / steps as f32;
            for c in 0..COLS { s.x[c] = start[c] + (ring[c] - start[c]) * part; s.was[c] = s.x[c] }
            for v in COLS..n {
                let go = (s.x[v] - s.was[v]) * KEEPS;
                s.was[v] = s.x[v];
                s.x[v] = s.x[v] + go + pull;
            }
            for _ in 0..ROUNDS {
                let keep = |x: &mut [V3], a: usize, b: usize, l: f32, stiff: f32, push: f32| {
                    let (wa, wb) = ((a >= COLS) as u8 as f32, (b >= COLS) as u8 as f32);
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
                // It is wrapped round her: she turns and it comes with her, never winding round. And nothing into her.
                for v in COLS..n {
                    let (j, c) = (v / COLS, v % COLS);
                    let centre = hers.centre[hers.slice(s.x[v].z)];
                    let d = s.x[v] - centre;
                    let most = TWIST * j as f32 / (ROWS - 1) as f32;
                    let off = (d.y.atan2(d.x) - dir[c].y.atan2(dir[c].x) + 3.0 * std::f32::consts::PI) % std::f32::consts::TAU - std::f32::consts::PI;
                    if off.abs() > most {
                        let (sin, cos) = (off.clamp(-most, most) - off).sin_cos();
                        let by = V3 { x: cos * d.x - sin * d.y - d.x, y: sin * d.x + cos * d.y - d.y, z: 0.0 };
                        (s.x[v], s.was[v]) = (s.x[v] + by, s.was[v] + by);
                    }
                    let d = s.x[v] - centre;
                    let (r, under) = (flat(d).max(1e-5), hers.out[hers.slice(s.x[v].z) * AROUND + direction(d)]);
                    if under > 0.0 && r < under + OFF {
                        let k = (under + OFF) / r;
                        s.x[v] = V3 { x: centre.x + d.x * k, y: centre.y + d.y * k, z: s.x[v].z };
                        // It does not slide freely where it lies on her.
                        s.was[v] = s.was[v] + (s.x[v] - s.was[v]) * 0.5;
                    }
                }
            }
        }
        if s.x.iter().any(|p| !p.is_finite()) { s.x.clear(); return Vec::new() }
        if s.on.len() != near.len() + 1 || s.on.iter().skip(1).zip(near).any(|(on, m)| on.len() != m.len()) {
            s.on = std::iter::once(self.made.as_slice()).chain(near.iter().copied()).map(|made| made.iter().map(|p| self.place(s, *p)).collect()).collect();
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
        for p in &mut sheet[COLS..] {
            let centre = hers.centre[hers.slice(p.z)];
            let d = *p - centre;
            let (r, under) = (flat(d).max(1e-5), hers.out[hers.slice(p.z) * AROUND + direction(d)]);
            if under > 0.0 && r < under + OFF { let k = (under + OFF) / r; *p = V3 { x: centre.x + d.x * k, y: centre.y + d.y * k, z: p.z } }
        }
        let lie = |&(u, t, off): &(f32, f32, f32)| {
            let (c, a) = ((u.floor() as isize).rem_euclid(COLS as isize) as usize, u - u.floor());
            let (j, b) = ((t as usize).min(ROWS - 2), t - (t as usize).min(ROWS - 2) as f32);
            let p = |j: usize, c: usize| sheet[j * COLS + c % COLS];
            let here = (p(j, c) * (1.0 - a) + p(j, c + 1) * a) * (1.0 - b) + (p(j + 1, c) * (1.0 - a) + p(j + 1, c + 1) * a) * b;
            here + V3 { z: 0.0, ..here - hers.centre[hers.slice(here.z)] }.normalized() * off
        };
        s.on.iter().map(|on| on.iter().map(lie).collect()).collect()
    }
}

fn turned(axis: V3, p: V3) -> f32 {
    ((p.y - axis.y).atan2(p.x - axis.x) / std::f32::consts::TAU + 0.5) * COLS as f32
}

fn flat(d: V3) -> f32 { d.x.hypot(d.y) }

fn direction(d: V3) -> usize {
    (((d.y.atan2(d.x) / std::f32::consts::TAU + 0.5) * AROUND as f32) as usize).min(AROUND - 1)
}

fn middle(p: impl Iterator<Item = V3>) -> V3 {
    let (mut all, mut n) = (V3::ZERO, 0.0);
    p.for_each(|p| { all = all + p; n += 1.0 });
    all * (1.0 / f32::max(n, 1.0))
}

/// How far a point moves as made, to be where the simulation has it.
pub fn back(hang: &Aff, made: V3, to: V3) -> Option<V3> {
    hang.undo_way(to - hang.point(made)).filter(|d| d.is_finite() && d.norm() < 1.0)
}
