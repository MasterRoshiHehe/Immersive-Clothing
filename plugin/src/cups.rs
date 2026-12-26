//! The cups of a bra or a bikini top hang on bones of their own, and those are placed by a table that takes only a part of how
//! far a big breast hangs and swings: low down the skin comes through. Such a top was made to lie on the skin. Each of its
//! points knows the place on the skin it was made over and how far off, and where the skin would get closer it goes there
//! with it. Points that are fine do not move. (The rule is the clip report thread's, `wrap.py`.)
use std::collections::HashMap;

use ogc::contact::Body;
use ogc::math::V3;
use rayon::prelude::*;

use crate::tent::numbered;

/// As made, a point lies on the skin when it is closer than this and no deeper under it than that.
const NEAR: f32 = 0.018;
const UNDER: f32 = 0.008;
/// Least height over the skin that is kept: the near mesh of the skin is not quite the one worked with. What was made up to
/// twice as high is a little higher than that, so that a thin strap keeps its two sides apart.
const LEAST: f32 = 0.0025;
/// The inside of a cup lies this much closer, or it would show in front of the outside.
const INSIDE: f32 = 0.0012;
/// A point this much lower than it was made goes all the way to its place.
const SOFT: f32 = 0.004;
/// The skin is looked for so far around a point.
const REACH: f32 = 0.08;
/// Skin this far from the top as made still counts.
const AROUND: f32 = 0.06;
/// How far clear faces are to be.
const CLEAR: f32 = 0.002;
const ROUNDS: usize = 2;
/// A breast made bigger has the cloth further off by as much, but no more than this.
const BIGGER: f32 = 2.5;
/// Between corners all further off than this the skin does not reach.
const SAFE: f32 = 0.006;

pub struct Cups {
    /// Of the skin's points: those of the body around the top, and those of the top.
    low: Vec<u32>,
    up: Vec<u32>,
    /// The faces of the top, and how far each is to be clear of the skin.
    tris: Vec<([u32; 3], f32)>,
    /// The points next to each one.
    ring: Vec<Vec<u32>>,
    skin: Body,
    /// The face of the skin each point was made over, the place on it, and the height.
    over: Vec<Option<([u32; 3], [f32; 3], f32)>>,
    /// How large that face is as made.
    size: Vec<f32>,
}

fn size(at: &[V3], t: &[u32; 3]) -> f32 {
    let [a, b, c] = t.map(|v| at[v as usize]);
    (b - a).cross(c - a).norm()
}

fn sum(of: &[V3], (t, w): (&[u32; 3], &[f32; 3])) -> V3 {
    of[t[0] as usize] * w[0] + of[t[1] as usize] * w[1] + of[t[2] as usize] * w[2]
}

impl Cups {
    /// `made`: all the skin as made. `body` and `top`: the faces of her trunk and of the top.
    pub fn new(made: &[V3], body: &[[u32; 3]], top: &[[u32; 3]]) -> Option<Cups> {
        let (up, tris) = numbered(top.iter().copied());
        let at = |points: &[u32]| points.iter().map(|v| made[*v as usize]).collect::<Vec<V3>>();
        let own = at(&up);
        let all = own.iter().fold((*own.first()?, own[0]), |a, p| (a.0.min(*p), a.1.max(*p)));
        let room = V3 { x: AROUND, y: AROUND, z: AROUND };
        let (lo, hi) = (all.0 - room, all.1 + room);
        let (low, faces) = numbered(body.iter().copied().filter(|t| t.iter().any(|v| { let p = made[*v as usize]; p.max(lo) == p && p.min(hi) == p })));
        if faces.is_empty() {
            return None;
        }
        let skin = Body::new(low.len(), &faces, &at(&low));
        // Which points and faces are only seen from inside.
        let within: Vec<bool> = tris.par_iter().map(|t| {
            let [a, b, c] = t.map(|v| own[v as usize]);
            skin.nearest((a + b + c) / 3.0, REACH).is_some_and(|n| (b - a).cross(c - a).dot(n.1) < 0.0)
        }).collect();
        let mut inside = vec![true; own.len()];
        tris.iter().zip(&within).filter(|t| !t.1).for_each(|(t, _)| t.iter().for_each(|v| inside[*v as usize] = false));
        let over: Vec<_> = own.par_iter().zip(&inside).map(|(p, inside)| {
            let (t, w) = skin.on(*p, NEAR)?;
            let h = (*p - sum(&skin.pos, (&t, &w))).dot(sum(&skin.vert_n, (&t, &w)).normalized());
            let least = |h: f32| if h < 2.0 * LEAST { LEAST + h * h / (4.0 * LEAST) } else { h };
            (h > -UNDER).then_some((t, w, least(h.max(0.0)) - if *inside { INSIDE } else { 0.0 }))
        }).collect();
        let mut ring = vec![Vec::new(); up.len()];
        for t in &tris {
            for k in 0..3 {
                for o in [t[(k + 1) % 3], t[(k + 2) % 3]] {
                    if !ring[t[k] as usize].contains(&o) { ring[t[k] as usize].push(o); }
                }
            }
        }
        let tris = tris.into_iter().zip(within).filter(|t| t.0.iter().all(|v| over[*v as usize].is_some())).map(|(t, within)| (t, if within { CLEAR - INSIDE } else { CLEAR })).collect();
        let size = over.iter().map(|o| o.map_or(1.0, |o| size(&skin.pos, &o.0))).collect();
        Some(Cups { low, up, tris, ring, skin, over, size })
    }

    /// `x`: all points of the skin in a pose.
    pub fn keep(&self, x: &mut [V3]) {
        let mut skin = self.skin.clone();
        skin.set(&self.low.iter().map(|v| x[*v as usize]).collect::<Vec<_>>());
        let mut p: Vec<V3> = self.up.iter().map(|v| x[*v as usize]).collect();
        let made: Vec<f32> = self.over.iter().zip(&self.size).map(|(o, was)| o.map_or(0.0, |o| o.2 * (size(&skin.pos, &o.0) / was.max(1e-12)).sqrt().clamp(1.0, BIGGER))).collect();
        // How much of the way each point goes.
        let height = |p: V3, near: f32| skin.nearest(p, near).map(|(q, n, d)| (if (p - q).dot(n) < 0.0 { -d } else { d }, n));
        let (mut share, mut close): (Vec<f32>, Vec<bool>) = p.par_iter().zip(&self.over).zip(&made).with_min_len(64).map(|((p, over), made)| {
            if over.is_none() { return (0.0, false); }
            let h = height(*p, REACH).map_or(f32::MAX, |h| h.0);
            let s = ((made - h) / SOFT).clamp(0.0, 1.0);
            (s * s * (3.0 - 2.0 * s), h < SAFE)
        }).unzip();
        if share.iter().all(|s| *s == 0.0) {
            return;
        }
        // Those next to a point that goes come along a little, or the cloth would tear between them.
        for _ in 0..2 {
            share = self.ring.iter().enumerate().map(|(v, r)| share[v].max(r.iter().map(|o| share[*o as usize]).sum::<f32>() / r.len().max(1) as f32)).collect();
        }
        for ((((p, share), over), made), close) in p.iter_mut().zip(&share).zip(&self.over).zip(&made).zip(&mut close) {
            if let Some((t, w, _)) = over && *share > 0.0 {
                let to = sum(&skin.pos, (t, w)) + sum(&skin.vert_n, (t, w)).normalized() * *made;
                *p = *p + (to - *p) * *share;
                *close |= *made < SAFE || *share < 1.0;
            }
        }
        // Between the points the skin can still be in front of a face.
        for _ in 0..ROUNDS {
            let out: Vec<(usize, f32, V3)> = self.tris.par_iter().enumerate().with_min_len(64).filter(|t| t.1.0.iter().any(|v| close[*v as usize])).filter_map(|(k, (t, clear))| {
                let (h, n) = height((p[t[0] as usize] + p[t[1] as usize] + p[t[2] as usize]) / 3.0, 0.03)?;
                (h < *clear).then_some((k, clear - h, n))
            }).collect();
            // Once more only where something moved.
            close.fill(false);
            let mut by = HashMap::<u32, (f32, V3)>::new();
            for (k, h, n) in out {
                for v in self.tris[k].0 {
                    let b = by.entry(v).or_insert((0.0, V3::ZERO));
                    *b = (b.0.max(h), b.1 + n);
                }
            }
            for (v, (h, n)) in by {
                p[v as usize] = p[v as usize] + n.normalized() * h;
                close[v as usize] = true;
            }
        }
        for (v, p) in self.up.iter().zip(p) {
            if p.is_finite() {
                x[*v as usize] = p;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    #[test]
    fn cloth_the_skin_would_come_through_goes_with_it_and_the_rest_stays() {
        let sheet = |up: f32| (0..121).map(|k| v3((k % 11) as f32 * 0.01, (k / 11) as f32 * 0.01, up)).collect::<Vec<_>>();
        let faces = |from: u32| (0..100).flat_map(|i| { let a = from + i / 10 * 11 + i % 10; [[a, a + 1, a + 11], [a + 1, a + 12, a + 11]] }).collect::<Vec<_>>();
        let made = [sheet(0.0), sheet(0.006)].concat();
        let cups = Cups::new(&made, &faces(0), &faces(121)).unwrap();
        // Nothing moves: nothing to do.
        let mut x = made.clone();
        cups.keep(&mut x);
        assert!(x.iter().zip(&made).all(|(a, b)| (*a - *b).norm() < 1e-6));
        // One half of the skin comes out by 2 cm and goes aside by 1.
        let half = |v: usize| v % 11 < 5;
        for v in (0..121).filter(|v| half(*v)) {
            x[v] = x[v] + v3(0.0, 0.01, 0.02);
        }
        let skin = x[..121].to_vec();
        cups.keep(&mut x);
        assert!(x[..121] == skin[..]);
        for v in 121..242 {
            let (row, k) = ((v - 121) / 11, (v - 121) % 11);
            if k < 4 { assert!((x[v] - made[v] - v3(0.0, 0.01, 0.02)).norm() < 1e-3, "{row} {k}: {:?}", x[v]); }
            if k > 8 { assert!((x[v] - made[v]).norm() < 1e-6, "{row} {k}: {:?}", x[v]); }
        }
    }
}
