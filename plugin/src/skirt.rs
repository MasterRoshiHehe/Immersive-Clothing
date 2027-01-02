//! A skirt as one hanging tube: held at the waistband, below that it falls by its own weight, trails behind her and flares in a
//! jump, and her legs and hips push it out. It does not ride on her leg bones. The garment's points are laid onto the tube.
use std::ops::Range;

use ogc::math::V3;
use rayon::prelude::*;

use crate::cloth::{flat, middle};
use crate::world::Goes;

const COLS: usize = 40;
const ROWS: usize = 22;
const N: usize = COLS * ROWS;
const STEP: f32 = 1.0 / 90.0;
const STEPS: usize = 4;
const SETTLE: usize = 60;
const WITH: f32 = 0.6;
const CARRIED: f32 = 0.9;
const FURTHEST: f32 = 0.22;
const SOFT: f32 = 0.6;
const SHOWS: f32 = 8.0;
const ROUNDS: usize = 16;
const GRAVITY: f32 = 9.81;
/// Of its speed a point keeps this each step.
const KEEPS: f32 = 0.93;
/// Air going by pushes it this much a second, and no faster air than this counts, m/s.
const AIR: f32 = 0.8;
const BLOWS: f32 = 5.0;
/// Her own speeding up and slowing down (a jump, a landing) reaches the cloth this much, and no more than this, m/s2.
const THROWN: f32 = 0.5;
const THROWN_MOST: f32 = 6.0;
/// How much of her turning is left behind.
const LEFT_BEHIND: f32 = 0.5;
/// So much of its length below the waistband is still drawn toward where the fit has it, less and less.
const HELD: f32 = 0.25;
/// Cloth gives way to being pushed together far more than to being pulled.
const PUSH: f32 = 0.25;
const BEND: f32 = 0.08;
/// It lies this far off her.
const OFF: f32 = 0.03;
/// What is shown lies at least this far off her.
const SHOWN: f32 = 0.012;
/// Above this share of its length it is as the fit has it, and this much further down wholly as it hangs.
/// The hem this share of its made length below the waist: wholly as the fit has it, and wholly hanging.
/// In a fall the air from below holds it up and opens it by this much at most, m/s2: less than its weight, it never turns over.
const FLOATS: f32 = 8.0;
const OPENS: f32 = 4.0;
const STOOPS: f32 = 0.45;
const STANDS: f32 = 0.70;
const FITTED: f32 = 0.05;
const INTO: f32 = 0.35;

pub struct Skirt {
    /// Each point of the garment.
    of: Vec<usize>,
    made: Vec<V3>,
}

#[derive(Default)]
pub struct State {
    x: Vec<V3>,
    was: Vec<V3>,
    speed: V3,
    thrown: V3,
    /// How much of it hangs free: none sitting, crouched or lying.
    free: f32,
    legs: Legs,
    /// Where the fit had the tube a frame ago.
    fit: Vec<V3>,
    /// What of the tube's way from the fit was shown last.
    gone: Vec<V3>,
    /// The tube as made: middle, per column its top and hem, per point how far out.
    axis: V3,
    high: Vec<f32>,
    low: Vec<f32>,
    out: Vec<f32>,
    rest: Vec<V3>,
    /// The garment's points in each cell of the tube.
    cells: Vec<Vec<usize>>,
    /// Of each mesh: where on the tube each point is (column, row, further out).
    on: Vec<Vec<(f32, f32, f32)>>,
}

fn turned(axis: V3, p: V3) -> f32 {
    ((p.y - axis.y).atan2(p.x - axis.x) / std::f32::consts::TAU + 0.5) * COLS as f32
}

/// Fills what is not known from the neighbours round the ring.
fn filled(of: &[f32]) -> Vec<f32> {
    (0..of.len()).map(|c| {
        (0..of.len()).find_map(|k| {
            let near: Vec<f32> = [(c + k) % of.len(), (c + of.len() - k) % of.len()].iter().map(|i| of[*i]).filter(|v| v.is_finite()).collect();
            (!near.is_empty()).then(|| near.iter().sum::<f32>() / near.len() as f32)
        }).unwrap_or(0.0)
    }).collect()
}

impl Skirt {
    pub fn new(made: &[V3], mine: Range<usize>) -> Option<Skirt> {
        (mine.len() > COLS).then(|| Skirt { of: mine.clone().collect(), made: made[mine].to_vec() })
    }

    pub fn points(&self) -> impl Iterator<Item = usize> + '_ {
        self.of.iter().copied()
    }

    fn measure(&self, s: &mut State) {
        let e = self.made.iter().fold([f32::MAX, f32::MIN, f32::MAX, f32::MIN], |e, p| [e[0].min(p.x), e[1].max(p.x), e[2].min(p.y), e[3].max(p.y)]);
        s.axis = V3 { x: (e[0] + e[1]) * 0.5, y: (e[2] + e[3]) * 0.5, z: 0.0 };
        let col: Vec<usize> = self.made.iter().map(|p| turned(s.axis, *p).round() as usize % COLS).collect();
        let ends = |pick: fn(f32, f32) -> f32| {
            let mut all = vec![f32::NAN; COLS];
            for (p, c) in self.made.iter().zip(&col) { all[*c] = if all[*c].is_finite() { pick(all[*c], p.z) } else { p.z } }
            filled(&all)
        };
        (s.high, s.low) = (ends(f32::max), ends(f32::min));
        let mut out = vec![0.0f32; N];
        for j in 0..ROWS {
            let ring: Vec<f32> = (0..COLS).map(|c| {
                let z = s.high[c] + (s.low[c] - s.high[c]) * j as f32 / (ROWS - 1) as f32;
                let near = (s.high[c] - s.low[c]) / (ROWS - 1) as f32 + 0.01;
                self.made.iter().zip(&col).filter(|(p, k)| **k == c && (p.z - z).abs() < near).map(|(p, _)| flat(*p - s.axis)).fold(f32::NAN, f32::max)
            }).collect();
            out[j * COLS..(j + 1) * COLS].copy_from_slice(&filled(&ring));
        }
        s.out = out;
        s.rest = (0..N).map(|v| {
            let (j, c) = (v / COLS, v % COLS);
            let a = (c as f32 / COLS as f32 - 0.5) * std::f32::consts::TAU;
            let z = s.high[c] + (s.low[c] - s.high[c]) * j as f32 / (ROWS - 1) as f32;
            V3 { x: s.axis.x + a.cos() * s.out[v], y: s.axis.y + a.sin() * s.out[v], z }
        }).collect();
        s.cells = vec![Vec::new(); N];
        for (i, (p, c)) in self.made.iter().zip(&col).enumerate() {
            let t = ((s.high[*c] - p.z) / (s.high[*c] - s.low[*c]).max(1e-3)).clamp(0.0, 1.0);
            s.cells[(t * (ROWS - 1) as f32).round() as usize * COLS + c].push(i);
        }
        s.on.clear();
    }

    fn place(s: &State, p: V3) -> (f32, f32, f32) {
        let u = turned(s.axis, p);
        let (c, a) = (u.floor() as usize % COLS, u - u.floor());
        let d = (c + 1) % COLS;
        let between = |of: &[f32]| of[c] * (1.0 - a) + of[d] * a;
        let (high, low) = (between(&s.high), between(&s.low));
        let t = ((high - p.z) / (high - low).max(1e-3)).clamp(0.0, 1.0) * (ROWS - 1) as f32;
        let (j, b) = ((t as usize).min(ROWS - 2), t - (t as usize).min(ROWS - 2) as f32);
        let r = |j: usize| s.out[j * COLS + c] * (1.0 - a) + s.out[j * COLS + d] * a;
        (u, t, flat(p - s.axis) - (r(j) * (1.0 - b) + r(j + 1) * b))
    }

    /// `to`: where the fit has each point of the garment, in the pose. `near`: the meshes seen from close by, as made. `skin`:
    /// hers in the pose, `body`: the points of it that are no arm. Gives, for the garment and then each of `near`, where each
    /// point is.
    pub fn go(&self, s: &mut State, to: impl Fn(usize) -> V3, near: &[&[V3]], near_at: &[Vec<V3>], skin: impl Iterator<Item = V3> + Clone, dt: f32, goes: Goes, fall: f32) -> Vec<Vec<V3>> {
        let at: Vec<V3> = self.of.iter().map(|v| to(*v)).collect();
        let mut new = s.x.len() != N || !(0.0..0.5).contains(&dt);
        if s.cells.is_empty() { self.measure(s) }
        // Where the fit has the tube: the mean of the garment's points in each cell, and from its neighbours where there are none.
        let mut target: Vec<Option<V3>> = s.cells.iter().map(|l| (!l.is_empty()).then(|| middle(l.iter().map(|i| at[*i])))).collect();
        for _ in 0..ROWS {
            if target.iter().all(Option::is_some) { break }
            let had = target.clone();
            for v in 0..N {
                if had[v].is_some() { continue }
                let (j, c) = (v / COLS, v % COLS);
                // Carried over from a neighbour with the way between them as made.
                target[v] = [j * COLS + (c + 1) % COLS, j * COLS + (c + COLS - 1) % COLS, j.saturating_sub(1) * COLS + c, (j + 1).min(ROWS - 1) * COLS + c]
                    .into_iter().find_map(|k| had[k].map(|p| p + (s.rest[v] - s.rest[k])));
            }
        }
        let target: Vec<V3> = target.into_iter().enumerate().map(|(v, p)| p.unwrap_or(s.rest[v])).collect();
        let waist = middle(target[..COLS].iter().copied());
        // Sitting, crouched or lying the fit has its hem far less below its waist than made. There is no seat or floor here to
        // hang onto, so then it goes with her as the fit has it.
        let made_drop = (s.high.iter().sum::<f32>() - s.low.iter().sum::<f32>()) / COLS as f32;
        let drop = waist.z - middle(target[N - COLS..].iter().copied()).z;
        let free = ((drop / made_drop.max(0.05) - STOOPS) / (STANDS - STOOPS)).clamp(0.0, 1.0);
        // Moved elsewhere at once: it starts again there.
        new |= !new && (middle(s.x[..COLS].iter().copied()) - waist).norm() > 0.4;
        let dt_ = dt.clamp(1e-3, 0.1);
        s.legs.take(skin, waist, if new { f32::MAX } else { dt_ });
        let hers = std::mem::take(&mut s.legs);
        let off = |p: V3, by: f32| hers.off(p, by);
        if new {
            s.x = target.clone();
            s.was = target.clone();
            (s.speed, s.thrown, s.free) = (goes.v, V3::ZERO, free);
        }
        s.free += (free - s.free) * (dt_ * 6.0).min(1.0);
        // How she speeds up, evened out: one frame's jerk is none.
        let speeds = (goes.v - s.speed) * (1.0 / dt_);
        s.speed = goes.v;
        s.thrown = s.thrown + (speeds - s.thrown) * (dt_ * 12.0).min(1.0);
        let thrown = s.thrown * -THROWN;
        let thrown = thrown * (THROWN_MOST / thrown.norm().max(THROWN_MOST));
        let blows = goes.v * -1.0;
        let blows = blows * (BLOWS / blows.norm().max(BLOWS));
        // Every frame in equal steps that fill it: two in one frame and three in the next is a shake of its own.
        let steps = if new { SETTLE } else { ((dt_ / STEP).round() as usize).clamp(1, STEPS) };
        let h = if new { STEP } else { dt_.min(STEP * 1.5 * STEPS as f32) / steps as f32 };
        let pull = (V3 { x: 0.0, y: 0.0, z: -GRAVITY } + thrown + blows * AIR) * (h * h);
        if !new && goes.w != 0.0 {
            let (sin, cos) = (-goes.w * LEFT_BEHIND * dt_).sin_cos();
            let spun = |p: V3| V3 { x: cos * (p.x - waist.x) - sin * (p.y - waist.y) + waist.x, y: sin * (p.x - waist.x) + cos * (p.y - waist.y) + waist.y, z: p.z };
            (COLS..N).for_each(|v| (s.x[v], s.was[v]) = (spun(s.x[v]), spun(s.was[v])));
        }
        // It is carried along with most of what the fit does from one frame to the next, so a leg that swings does not kick it:
        // what is left of that is its own swing.
        if !new && s.fit.len() == N {
            for v in COLS..N {
                let by = (target[v] - s.fit[v]) * CARRIED;
                (s.x[v], s.was[v]) = (s.x[v] + by, s.was[v] + by);
            }
        }
        s.fit = target.clone();
        let far = |v: usize| { let t = (v / COLS) as f32 / (ROWS - 1) as f32; FURTHEST * t };
        let start: Vec<V3> = s.x[..COLS].to_vec();
        let len = |a: usize, b: usize| (s.rest[a] - s.rest[b]).norm();
        let mut links: Vec<(u32, u32, f32, f32, f32)> = Vec::with_capacity(N * 6);
        for v in 0..N {
            let (j, c) = (v / COLS, v % COLS);
            let at = |j: usize, c: usize| j * COLS + c % COLS;
            let mut link = |b: usize, stiff: f32, push: f32| links.push((v as u32, b as u32, len(v, b), stiff, push));
            link(at(j, c + 1), 0.7, PUSH);
            link(at(j, c + 2), BEND, 1.0);
            if j + 1 < ROWS { link(at(j + 1, c), 1.0, 0.5); link(at(j + 1, c + 1), 0.25, PUSH); link(at(j + 1, c + COLS - 1), 0.25, PUSH) }
            if j + 2 < ROWS { link(at(j + 2, c), BEND, 1.0) }
        }
        for k in 0..steps {
            let part = (k + 1) as f32 / steps as f32;
            for c in 0..COLS { s.x[c] = start[c] + (target[c] - start[c]) * part; s.was[c] = s.x[c] }
            let going: Vec<V3> = s.x.iter().zip(&s.was).map(|(x, was)| *x - *was).collect();
            for v in COLS..N {
                // A point moves with the cloth round it more than on its own.
                let (j, c) = (v / COLS, v % COLS);
                let round = (going[j * COLS + (c + 1) % COLS] + going[j * COLS + (c + COLS - 1) % COLS] + going[v - COLS] + going[(j + 1).min(ROWS - 1) * COLS + c]) * 0.25;
                let go = (going[v] * (1.0 - WITH) + round * WITH) * KEEPS;
                s.was[v] = s.x[v];
                s.x[v] = s.x[v] + go + pull;
                if fall > 0.0 {
                    let out = V3 { z: 0.0, ..s.x[v] - waist }.normalized();
                    let t = (v / COLS) as f32 / (ROWS - 1) as f32;
                    s.x[v] = s.x[v] + (V3 { x: 0.0, y: 0.0, z: FLOATS } + out * OPENS) * (fall.min(1.0) * t * h * h);
                }
                let t = (v / COLS) as f32 / (ROWS - 1) as f32;
                if t < HELD {
                    let by = (target[v] - s.x[v]) * (0.25 * (1.0 - t / HELD).powi(2));
                    s.x[v] = s.x[v] + by;
                    s.was[v] = s.was[v] + by * 0.8;
                }
            }
            for round in 0..ROUNDS {
                for &(a, b, l, stiff, push) in &links {
                    let (a, b) = (a as usize, b as usize);
                    let (wa, wb) = ((a >= COLS) as u8 as f32, (b >= COLS) as u8 as f32);
                    if wa + wb == 0.0 { continue }
                    let d = s.x[b] - s.x[a];
                    let far = d.norm().max(1e-6);
                    let by = d * ((far - l) / far * stiff * if far < l { push } else { 1.0 } / (wa + wb));
                    s.x[a] = s.x[a] + by * wa;
                    s.x[b] = s.x[b] - by * wb;
                }
                if round % 3 == 2 || round + 1 == ROUNDS {
                    for v in COLS..N {
                        if let Some(p) = off(s.x[v], OFF) {
                            // Pushed out by a leg, it takes little speed from it: else it is flung.
                            let p = s.x[v] + (p - s.x[v]) * SOFT;
                            s.was[v] = s.was[v] + (p - s.x[v]) * 0.9;
                            s.x[v] = p;
                        }
                    }
                }
            }
        }
        // Never further from where the fit has it than this, more toward the hem: however she moves it cannot come apart.
        for v in COLS..N {
            let d = s.x[v] - target[v];
            let (long, most) = (d.norm(), far(v));
            if long > most {
                let p = target[v] + d * (most / long);
                (s.was[v], s.x[v]) = (s.was[v] + (p - s.x[v]), p);
            }
        }
        if s.x.iter().any(|p| !p.is_finite()) { s.x.clear(); s.legs = hers; return Vec::new() }
        if s.on.len() != near.len() + 1 || s.on.iter().skip(1).zip(near).any(|(on, m)| on.len() != m.len()) {
            let st = &*s;
            let on: Vec<Vec<(f32, f32, f32)>> = std::iter::once(self.made.as_slice()).chain(near.iter().copied()).map(|made| made.par_iter().map(|p| Self::place(st, *p)).collect()).collect();
            s.on = on;
        }
        // Each point goes from where the fit has it as far as the tube round it has gone from there: with the tube at rest it is
        // exactly as the game shapes it, and it is never further off than the tube.
        if new || s.gone.len() != N { s.gone = vec![V3::ZERO; N] }
        let by = if new { 1.0 } else { (dt_ * SHOWS).min(1.0) };
        for ((had, x), t) in s.gone.iter_mut().zip(&s.x).zip(&target) { *had = *had + (*x - *t - *had) * by }
        let gone = &s.gone;
        let free = s.free * s.free * (3.0 - 2.0 * s.free);
        let lie = |&(u, t, _): &(f32, f32, f32)| {
            let (c, a) = (u.floor() as usize % COLS, u - u.floor());
            let (j, b) = ((t as usize).min(ROWS - 2), t - (t as usize).min(ROWS - 2) as f32);
            let p = |j: usize, c: usize| gone[j * COLS + c % COLS];
            (p(j, c) * (1.0 - a) + p(j, c + 1) * a) * (1.0 - b) + (p(j + 1, c) * (1.0 - a) + p(j + 1, c + 1) * a) * b
        };
        let shown = s.on.iter().zip(std::iter::once(&at).chain(near_at)).map(|(on, fitted)| on.par_iter().zip(fitted.par_iter()).map(|(w, own)| {
            let k = ((w.1 / (ROWS - 1) as f32 - FITTED) / INTO).clamp(0.0, 1.0);
            let k = k * k * (3.0 - 2.0 * k) * free;
            let p = *own + lie(w) * k;
            off(p, SHOWN).filter(|_| k > 0.0).map_or(p, |o| p + (o - p) * k)
        }).collect()).collect();
        s.legs = hers;
        shown
    }
}

const SLICE: f32 = 0.04;
const SLICES: usize = 36;
const AROUND: usize = 48;
/// The slices begin this far above the waist.
const ABOVE: f32 = 0.16;
/// How fast what she takes up grows and shrinks, m/s: a leg going by does not kick the cloth.
const GROWS: f32 = 2.5;
const SHRINKS: f32 = 0.5;

/// Her hips and legs as a long skirt meets them: at each height the taut line round all of her there, both legs as one, so
/// that nothing falls between them and nothing steps from one direction to the next.
#[derive(Default)]
struct Legs {
    top: f32,
    centre: Vec<[f32; 2]>,
    out: Vec<f32>,
}

/// The corners of the taut line round the points, going round.
fn around(mut p: Vec<[f32; 2]>) -> Vec<[f32; 2]> {
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    if p.len() < 3 { return Vec::new() }
    let cross = |o: [f32; 2], a: [f32; 2], b: [f32; 2]| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut hull: Vec<[f32; 2]> = Vec::new();
    for half in 0..2 {
        let from = hull.len();
        for k in 0..p.len() {
            let q = p[if half == 0 { k } else { p.len() - 1 - k }];
            while hull.len() >= from + 2 && cross(hull[hull.len() - 2], hull[hull.len() - 1], q) <= 0.0 { hull.pop(); }
            hull.push(q);
        }
        hull.pop();
    }
    hull
}

impl Legs {
    fn take(&mut self, skin: impl Iterator<Item = V3>, waist: V3, dt: f32) {
        self.top = waist.z + ABOVE;
        let mut slices = vec![Vec::new(); SLICES];
        for p in skin {
            let j = ((self.top - p.z) / SLICE).round();
            if j >= 0.0 && (j as usize) < SLICES { slices[j as usize].push([p.x, p.y]) }
        }
        let first = self.out.len() != SLICES * AROUND;
        if first { self.out = vec![0.0; SLICES * AROUND]; self.centre = vec![[waist.x, waist.y]; SLICES] }
        let mut all = vec![0.0f32; SLICES * AROUND];
        for (j, points) in slices.into_iter().enumerate() {
            let hull = around(points);
            if hull.len() < 3 { continue }
            let n = hull.len() as f32;
            let c = hull.iter().fold([0.0, 0.0], |a, p| [a[0] + p[0] / n, a[1] + p[1] / n]);
            self.centre[j] = c;
            for a in 0..AROUND {
                let t = ((a as f32 + 0.5) / AROUND as f32 - 0.5) * std::f32::consts::TAU;
                let d = [t.cos(), t.sin()];
                // Where the ray from the middle leaves the line round her.
                for k in 0..hull.len() {
                    let (p, q) = (hull[k], hull[(k + 1) % hull.len()]);
                    let (e, f) = ([q[0] - p[0], q[1] - p[1]], [p[0] - c[0], p[1] - c[1]]);
                    let den = d[0] * e[1] - d[1] * e[0];
                    if den.abs() < 1e-9 { continue }
                    let (r, u) = ((f[0] * e[1] - f[1] * e[0]) / den, (f[0] * d[1] - f[1] * d[0]) / den);
                    if r > 0.0 && (-1e-4..=1.0001).contains(&u) { all[j * AROUND + a] = all[j * AROUND + a].max(r) }
                }
            }
        }
        for j in 0..SLICES {
            for a in 0..AROUND {
                let at = |j: usize| all[j * AROUND + a];
                let want = at(j).max((at(j.saturating_sub(1)) + at((j + 1).min(SLICES - 1))) * 0.5);
                let had = &mut self.out[j * AROUND + a];
                *had = if first || dt > 1.0 { want } else { want.clamp(*had - SHRINKS * dt, *had + GROWS * dt) };
            }
        }
    }

    /// `p`, or where it goes to lie `by` off her.
    fn off(&self, p: V3, by: f32) -> Option<V3> {
        if self.out.is_empty() { return None }
        let h = ((self.top - p.z) / SLICE).clamp(0.0, (SLICES - 2) as f32);
        let (j, b) = (h as usize, h.fract());
        let centre = [0, 1].map(|k| self.centre[j][k] * (1.0 - b) + self.centre[j + 1][k] * b);
        let d = V3 { x: p.x - centre[0], y: p.y - centre[1], z: 0.0 };
        let w = ((d.y.atan2(d.x) / std::f32::consts::TAU + 0.5) * AROUND as f32 - 0.5).rem_euclid(AROUND as f32);
        let (a, c) = (w.fract(), w as usize % AROUND);
        let ring = |j: usize| self.out[j * AROUND + c] * (1.0 - a) + self.out[j * AROUND + (c + 1) % AROUND] * a;
        let (r, her) = (flat(d).max(1e-5), ring(j) * (1.0 - b) + ring(j + 1) * b);
        (her > 0.0 && r < her + by).then(|| { let k = (her + by) / r; V3 { x: centre[0] + d.x * k, y: centre[1] + d.y * k, z: p.z } })
    }
}
