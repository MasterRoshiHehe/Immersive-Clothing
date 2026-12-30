//! Cloth that is held only at its top, round her breasts and ribs, and below that is simulated: it falls, keeps its lengths,
//! lies on her where she stands out and swings when she moves.

use crate::bones::Aff;
use ogc::math::V3;
use std::ops::Range;

/// Towels and such are made with their breasts above this height.
const BUST_FROM: f32 = 0.17;
const STEP: f32 = 1.0 / 90.0;
/// At most this many steps a frame, and so many to settle at the start.
const STEPS: usize = 3;
const SETTLE: usize = 60;
const ROUNDS: usize = 8;
const KEEPS: f32 = 0.98;
const GRAVITY: f32 = 9.81;
const COLS: usize = 48;
const ROWS: usize = 24;
/// Just below the bust the cloth goes over from where it is held to where the sheet has it, over this far.
const BLEND: f32 = 0.03;
/// Cloth gives way to being pushed together far more than to being pulled.
const PUSH: f32 = 0.15;
const BEND: f32 = 0.04;
const OFF: f32 = 0.014;
/// The hem gets this far round from where the top is, rad.
const TWIST: f32 = 0.35;
/// The wrap's layers lie no further apart than this.
const LAYER: f32 = 0.005;
/// Her body, seen round her upright middle line: so many directions, so high a slice.
const AROUND: usize = 48;
const SLICE: f32 = 0.025;
const SLICES: usize = 80;

pub struct Cloth {
    /// Each point of the garment.
    of: Vec<usize>,
    made: Vec<V3>,
    /// Her skin that is no arm: what the cloth lies on.
    body: Vec<u32>,
}

#[derive(Default)]
pub struct State {
    /// The sheet that is simulated in its stead: rows from the bust down to the hem, each a closed ring.
    x: Vec<V3>,
    was: Vec<V3>,
    /// Lengths across and down, and how long each column is.
    across: Vec<f32>,
    down: Vec<f32>,
    /// The garment as made, as a tube: its middle, the height of the bust, how low each column goes, how far out it is.
    axis: V3,
    bust: f32,
    hem: Vec<f32>,
    reach: Vec<f32>,
    /// Of each mesh, the garment's own and then those seen from close by: where on the sheet each point is.
    on: Vec<Vec<Option<(f32, f32, f32, f32)>>>,
    /// The points that hold the top ring, by column, with their shares.
    top: Vec<Vec<(usize, f32)>>,
    left: f32,
}

impl Cloth {
    pub fn new(made: &[V3], mine: Range<usize>, body: Vec<u32>) -> Option<Cloth> {
        (!mine.is_empty()).then(|| Cloth { of: mine.clone().collect(), made: made[mine].to_vec(), body })
    }

    /// The points this is about.
    pub fn points(&self) -> impl Iterator<Item = usize> + '_ {
        self.of.iter().copied()
    }

    /// Lays the sheet out: its top ring where the garment goes round her bust, straight down from there.
    fn start(&self, s: &mut State, at: &[V3]) {
        // The widest of the bust, as made: all from there up is held.
        let front = |p: &V3| p.y < 0.0 && p.x.abs() < 0.12 && p.z > BUST_FROM;
        let mid = middle(at.iter().zip(&self.made).filter(|p| p.1.z > BUST_FROM).map(|p| *p.0));
        let bust = at.iter().zip(&self.made).filter(|p| front(p.1)).max_by(|a, b| flat(*a.0 - mid).total_cmp(&flat(*b.0 - mid))).map_or(BUST_FROM, |p| p.1.z);
        let ends = |it: &mut dyn Iterator<Item = V3>| { let e = it.fold([f32::MAX, f32::MIN, f32::MAX, f32::MIN], |e, p| [e[0].min(p.x), e[1].max(p.x), e[2].min(p.y), e[3].max(p.y)]); V3 { x: (e[0] + e[1]) * 0.5, y: (e[2] + e[3]) * 0.5, z: 0.0 } };
        // The garment as made, as a tube: the angle round its middle, and in each direction how far out and how low it goes.
        let axis = ends(&mut self.made.iter().copied());
        let turn = |p: V3| turned(axis, p);
        let mut hem = [f32::NAN; COLS];
        for p in &self.made { let c = turn(*p) as usize % COLS; if !(hem[c] <= p.z) { hem[c] = p.z } }
        let had = hem;
        for c in 0..COLS { hem[c] = (0..5).filter_map(|k| Some(had[(c + COLS + k - 2) % COLS]).filter(|h| h.is_finite())).fold(f32::INFINITY, f32::min).min(bust - 0.05) }
        // The top ring: what holds it, around the bust.
        s.top = (0..COLS).map(|c| {
            let near: Vec<(usize, f32)> = self.made.iter().enumerate().filter(|(_, p)| (p.z - bust).abs() < 0.03).filter_map(|(v, p)| {
                let by = ((turn(*p) - c as f32 + 1.5 * COLS as f32) % COLS as f32 - 0.5 * COLS as f32).abs();
                (by < 1.5).then(|| (v, (1.5 - by) * (1.0 - (p.z - bust).abs() / 0.03)))
            }).collect();
            near
        }).collect();
        let ring = self.ring(s, at);
        // Each row is as wide as the top, or as made where that is wider.
        let made_radius = |c: usize, z: f32| self.made.iter().filter(|p| turn(**p) as usize % COLS == c && (p.z - z).abs() < 0.03).map(|p| flat(*p - axis)).fold(f32::NAN, f32::max);
        let around: f32 = (0..COLS).map(|c| flat(ring[(c + 1) % COLS] - ring[c])).sum();
        s.across = Vec::with_capacity(ROWS * COLS);
        for j in 0..ROWS {
            let t = j as f32 / (ROWS - 1) as f32;
            let row: Vec<f32> = (0..COLS).map(|c| made_radius(c, bust + (hem[c] - bust) * t)).collect();
            let made_around: f32 = (0..COLS).map(|c| row[c]).filter(|r| r.is_finite()).sum::<f32>() * std::f32::consts::TAU / row.iter().filter(|r| r.is_finite()).count().max(1) as f32;
            let wider = (made_around / around).clamp(1.0, 1.3);
            (0..COLS).for_each(|c| s.across.push(flat(ring[(c + 1) % COLS] - ring[c]) * wider));
        }
        s.down = (0..COLS).map(|c| (bust - hem[c]) / (ROWS - 1) as f32).collect();
        s.x = (0..ROWS).flat_map(|j| (0..COLS).map(move |c| (j, c))).map(|(j, c)| ring[c] - V3 { x: 0.0, y: 0.0, z: j as f32 * s.down[c] }).collect();
        s.was = s.x.clone();
        let reach: Vec<f32> = (0..ROWS).flat_map(|j| (0..COLS).map(move |c| (j, c))).map(|(j, c)| made_radius(c, bust + (hem[c] - bust) * j as f32 / (ROWS - 1) as f32)).collect();
        (s.axis, s.bust, s.hem, s.reach) = (axis, bust, hem.to_vec(), reach);
        s.on.clear();
        s.left = 0.0;
    }

    /// Where on the sheet a point lies that is made at `p`, below the bust: column, row, how far in from the outside, and how
    /// much of the sheet it takes.
    fn place(&self, s: &State, p: V3) -> Option<(f32, f32, f32, f32)> {
        if p.z >= s.bust { return None }
        let turn = turned(s.axis, p);
        let u = turn - 0.5;
        let (c, a) = ((u.floor() as isize).rem_euclid(COLS as isize) as usize, u - u.floor());
        let low = s.hem[c] * (1.0 - a) + s.hem[(c + 1) % COLS] * a;
        let t = ((s.bust - p.z) / (s.bust - low)).clamp(0.0, 1.0) * (ROWS - 1) as f32;
        let out = s.reach[(t.round() as usize) * COLS + turn as usize % COLS];
        let off = if out.is_finite() { (flat(p - s.axis) - out).clamp(-LAYER, 0.0) } else { 0.0 };
        let w = ((s.bust - p.z) / BLEND).clamp(0.0, 1.0);
        Some((u, t, off, w * w * (3.0 - 2.0 * w)))
    }

    /// Where the top ring of the sheet is now.
    fn ring(&self, s: &State, at: &[V3]) -> Vec<V3> {
        let mid = middle(s.top.iter().flatten().map(|o| at[o.0]));
        let mut ring: Vec<V3> = s.top.iter().map(|near| {
            // The outermost of what is there: under it lies the other layer of the wrap, and its lid through her.
            let far = near.iter().map(|o| flat(at[o.0] - mid)).fold(0.0, f32::max);
            let (mut all, mut n) = (V3::ZERO, 0.0);
            near.iter().filter(|o| flat(at[o.0] - mid) > far - 0.03).for_each(|o| { all = all + at[o.0] * o.1; n += o.1 });
            if n > 0.0 { all * (1.0 / n) } else { V3 { x: f32::NAN, y: 0.0, z: 0.0 } }
        }).collect();
        let had = ring.clone();
        for c in 0..COLS {
            if !had[c].x.is_finite() { ring[c] = (1..COLS).find_map(|k| [had[(c + k) % COLS], had[(c + COLS - k) % COLS]].into_iter().find(|p| p.x.is_finite())).unwrap_or(mid) }
        }
        for _ in 0..2 {
            let had = ring.clone();
            (0..COLS).for_each(|c| ring[c] = (had[(c + COLS - 1) % COLS] + had[c] * 2.0 + had[(c + 1) % COLS]) * 0.25);
        }
        ring
    }

    /// `to`: where the fit has each point of the garment, in the pose. `near`: the meshes seen from close by, as made and where
    /// the fit has them. `skin`: hers in the pose. `turn` and `wind`: how she turns and the air goes by. Gives, for the garment and
    /// then each of those, where each point below the bust is.
    pub fn go(&self, s: &mut State, to: impl Fn(usize) -> V3, near: &[(&[V3], Vec<V3>)], skin: &[V3], dt: f32, (turn, wind): (f32, V3)) -> Vec<Vec<(usize, V3)>> {
        let at: Vec<V3> = self.of.iter().map(|v| to(*v)).collect();
        let new = s.x.len() != ROWS * COLS || !(0.0..0.5).contains(&dt);
        if new { self.start(s, &at) }
        let ring = self.ring(s, &at);
        let mid = middle(ring.iter().copied());
        let low = mid.z - SLICE * SLICES as f32 * 0.75;
        let slice = |z: f32| (((z - low) / SLICE) as isize).clamp(0, SLICES as isize - 1) as usize;
        let hers = || self.body.iter().filter_map(|v| skin.get(*v as usize).copied()).filter(|p| (p.z - low) >= 0.0 && (p.z - low) < SLICE * SLICES as f32);
        // Each slice of her is seen round its own middle: her breasts and seat lie far to one side of any one line.
        let mut ends = vec![[f32::MAX, f32::MIN, f32::MAX, f32::MIN]; SLICES];
        hers().for_each(|p| { let e = &mut ends[slice(p.z)]; *e = [e[0].min(p.x), e[1].max(p.x), e[2].min(p.y), e[3].max(p.y)] });
        let centre: Vec<V3> = ends.iter().map(|e| if e[0] <= e[1] { V3 { x: (e[0] + e[1]) * 0.5, y: (e[2] + e[3]) * 0.5, z: 0.0 } } else { mid }).collect();
        let mut body = vec![0.0f32; AROUND * SLICES];
        for p in hers() {
            let j = slice(p.z);
            let d = p - centre[j];
            let c = &mut body[j * AROUND + direction(d)];
            *c = c.max(flat(d));
        }
        // Her skin's points lie apart: what is between two counts too.
        let had = body.clone();
        for j in 0..SLICES {
            for a in 0..AROUND {
                let near = |a: usize, j: usize| had[j * AROUND + a % AROUND];
                let fill = near(a + 1, j).min(near(a + AROUND - 1, j)).max(near(a, j.saturating_sub(1)).min(near(a, (j + 1).min(SLICES - 1))));
                body[j * AROUND + a] = body[j * AROUND + a].max(fill);
            }
        }
        // The sheet is coarser than she is: what stands out next to a place counts for it too.
        let had = body.clone();
        for j in 0..SLICES {
            for a in 0..AROUND {
                for (i, k) in [(j, a + 1), (j, a + AROUND - 1), (j.saturating_sub(1), a), ((j + 1).min(SLICES - 1), a)] {
                    body[j * AROUND + a] = body[j * AROUND + a].max(had[i * AROUND + k % AROUND]);
                }
            }
        }
        let had = body.clone();
        for j in 1..SLICES - 1 {
            for a in 0..AROUND { body[j * AROUND + a] = had[j * AROUND + a].max((had[(j - 1) * AROUND + a] + 2.0 * had[j * AROUND + a] + had[(j + 1) * AROUND + a]) * 0.25) }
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
                        if j + 1 < ROWS { keep(&mut s.x, v, v + COLS, s.down[c], 1.0, 0.5) }
                        if j + 2 < ROWS { keep(&mut s.x, v, v + 2 * COLS, 2.0 * s.down[c], BEND, 1.0) }
                    }
                }
                // It is wrapped round her: she turns and it comes with her, never winding round.
                for v in COLS..n {
                    let (j, c) = (v / COLS, v % COLS);
                    let d = s.x[v] - centre[slice(s.x[v].z)];
                    let top = ring[c] - mid;
                    let most = TWIST * j as f32 / (ROWS - 1) as f32;
                    let off = (d.y.atan2(d.x) - top.y.atan2(top.x) + 3.0 * std::f32::consts::PI) % std::f32::consts::TAU - std::f32::consts::PI;
                    if off.abs() > most {
                        let back = off.clamp(-most, most) - off;
                        let (sin, cos) = back.sin_cos();
                        let by = V3 { x: cos * d.x - sin * d.y - d.x, y: sin * d.x + cos * d.y - d.y, z: 0.0 };
                        s.x[v] = s.x[v] + by;
                        s.was[v] = s.was[v] + by;
                    }
                }
                // Nothing into her.
                for v in COLS..n {
                    let j = slice(s.x[v].z);
                    let d = s.x[v] - centre[j];
                    let (r, under) = (flat(d).max(1e-5), body[j * AROUND + direction(d)]);
                    if under > 0.0 && r < under + OFF {
                        let k = (under + OFF) / r;
                        s.x[v] = V3 { x: centre[j].x + d.x * k, y: centre[j].y + d.y * k, z: s.x[v].z };
                        // It does not slide freely where it lies on her.
                        s.was[v] = s.was[v] + (s.x[v] - s.was[v]) * 0.5;
                    }
                }
            }
        }
        if s.x.iter().any(|p| !p.is_finite()) { s.x.clear(); return Vec::new() }
        if s.on.len() != near.len() + 1 || s.on.iter().skip(1).zip(near).any(|(on, m)| on.len() != m.0.len()) {
            s.on = std::iter::once(self.made.as_slice()).chain(near.iter().map(|m| m.0)).map(|made| made.iter().map(|p| self.place(s, *p)).collect()).collect();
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
        let lie = |on: &(f32, f32, f32, f32), at: V3| {
            let (u, t, off, w) = *on;
            let (c, a) = ((u.floor() as isize).rem_euclid(COLS as isize) as usize, u - u.floor());
            let (j, b) = ((t as usize).min(ROWS - 2), t - (t as usize).min(ROWS - 2) as f32);
            let p = |j: usize, c: usize| sheet[j * COLS + c % COLS];
            let here = (p(j, c) * (1.0 - a) + p(j, c + 1) * a) * (1.0 - b) + (p(j + 1, c) * (1.0 - a) + p(j + 1, c + 1) * a) * b;
            let out = V3 { z: 0.0, ..here - centre[slice(here.z)] }.normalized();
            at + (here + out * off - at) * w
        };
        let mine = self.of.iter().zip(&s.on[0]).zip(&at).filter_map(|((v, on), at)| Some((*v, lie(on.as_ref()?, *at)))).collect();
        std::iter::once(mine).chain(near.iter().zip(&s.on[1..]).map(|(m, on)| on.iter().zip(&m.1).enumerate().filter_map(|(v, (on, at))| Some((v, lie(on.as_ref()?, *at)))).collect())).collect()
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
