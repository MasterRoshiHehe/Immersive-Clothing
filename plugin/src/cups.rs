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
/// The same for looser cloth, which is only brought out of the skin where it is in it.
const LOOSE: [f32; 2] = [0.060, 0.030];
/// Least height over the skin that is kept: the near mesh of the skin is not quite the one worked with. What was made up to
/// twice as high is a little higher than that, so that a thin strap keeps its two sides apart.
const LEAST: f32 = 0.0025;
/// An edge that was brought down to the skin lies no higher than this.
const LOW: f32 = 0.0035;
/// The inside of a cup lies this much closer, or it would show in front of the outside.
const INSIDE: f32 = 0.0012;
/// A point this much lower than it was made goes all the way to its place.
const SOFT: f32 = 0.004;
/// Where the skin is pressed in by this much a top lies on it, no higher than that: a tight one, and
/// looser cloth.
const PRESSED: f32 = 0.006;
const ON: [f32; 2] = [0.005, 0.008];
/// The skin is looked for so far around a point.
const REACH: f32 = 0.08;
/// Skin this far from the top as made still counts.
const AROUND: f32 = 0.06;
/// A point further over the skin than this is in no danger of going in.
const CLOSE: f32 = 0.010;
/// What is higher than this may come down to it: between two points the skin is rounder than the cloth.
const HIGH: f32 = 0.005;
/// How far clear faces are to be.
const CLEAR: f32 = 0.002;
/// How many points around take part when one comes out of the skin.
const EASED: usize = 4;
/// Two points next to each other come out differently by no more than this share of what is between them, looked at so often.
const GIVES: f32 = 0.7;
/// It is not to get longer than so many times what the game has, but a little is always free.
const LONGEST: f32 = 1.7;
const LITTLE: f32 = 0.05;
const HELD: usize = 10;
/// Where else than in the middle the skin may come through a face, when that is wider than this and its middle closer.
const LOOKS: [[f32; 3]; 3] = [[0.45, 0.45, 0.10], [0.10, 0.45, 0.45], [0.45, 0.10, 0.45]];
const WIDE: f32 = 0.00005;
const ROUND: f32 = 0.006;
/// There it is to be this much further off: the near mesh of the skin is rounder still.
const MORE: f32 = 0.0015;
/// So little deeper in the skin than before is no deeper.
const SAME: f32 = 0.0003;
/// Over a tight top a jacket is to be this much further off.
const OVER_TOP: f32 = 0.004;
/// And no skin further off than this matters there.
const NEXT_TO: f32 = 0.012;
/// How often the faces are looked at.
const ROUNDS: usize = 2;
/// A breast made bigger has the cloth further off by as much, but no more than this.
const BIGGER: f32 = 2.5;
/// Between corners all further off than this the skin does not reach.
const SAFE: f32 = 0.006;

pub struct Cups {
    /// Of the skin's points: those of the body around the top, and those of the top.
    low: Vec<u32>,
    pub up: Vec<u32>,
    /// The faces of the top, and how far each is to be clear of the skin.
    tris: Vec<([u32; 3], f32)>,
    /// The points next to each one.
    ring: Vec<Vec<u32>>,
    skin: Body,
    /// The face of the skin each point was made over, the place on it, and the height.
    over: Vec<Option<([u32; 3], [f32; 3], f32)>>,
    /// How large that face is as made.
    size: Vec<f32>,
    /// How much further than else its faces are to be clear.
    more: f32,
}

fn size(at: &[V3], t: &[u32; 3]) -> f32 {
    let [a, b, c] = t.map(|v| at[v as usize]);
    (b - a).cross(c - a).norm()
}

fn sum(of: &[V3], (t, w): (&[u32; 3], &[f32; 3])) -> V3 {
    of[t[0] as usize] * w[0] + of[t[1] as usize] * w[1] + of[t[2] as usize] * w[2]
}

/// How far over the skin a point is, and which way is up there.
fn height(skin: &Body, p: V3, near: f32) -> Option<(f32, V3)> {
    skin.nearest(p, near).map(|(q, n, d)| (if (p - q).dot(n) < 0.0 { -d } else { d }, n))
}

/// Two points next to each other are to go ways that differ by no more than a share of what is between them, or the cloth would
/// be torn or folded over: the one that goes further goes less far. Where it is stretched already there is less left. `ring`:
/// those next to each one. `own`: where the game has them.
pub fn together(ring: &[Vec<u32>], x: impl Fn(usize) -> V3, own: impl Fn(usize) -> V3, by: &mut Vec<V3>) {
    // The way to each neighbour, how differently the two may go, and how long it may get.
    let most: Vec<Vec<(V3, f32, f32)>> = ring.iter().enumerate().map(|(v, r)| if by[v] == V3::ZERO { Vec::new() } else { r.iter().map(|o| {
        let (e, own) = (x(v) - x(*o as usize), (own(v) - own(*o as usize)).norm());
        (e, GIVES * e.norm(), (LONGEST * own).max(e.norm() + LITTLE * own))
    }).collect() }).collect();
    for _ in 0..HELD {
        let next: Vec<V3> = ring.iter().enumerate().map(|(v, r)| if by[v] == V3::ZERO { by[v] } else { r.iter().zip(&most[v]).fold(by[v], |a, (o, &(e, most, long))| {
            let (o, d) = (*o as usize, a - by[*o as usize]);
            if a.norm2() <= by[o].norm2() { return a }
            let mut share = (most / d.norm().max(1e-9)).min(1.0);
            // Where on the way it would be too long.
            if (e + d * share).norm2() > long * long {
                let (p, q) = (e.dot(d) / d.norm2(), (e.norm2() - long * long) / d.norm2());
                share = share.min((p * p - q).max(0.0).sqrt() - p).max(0.0);
            }
            if share < 1.0 { by[o] + d * share } else { a }
        }) }).collect();
        let done = next == *by;
        *by = next;
        if done { break }
    }
}

impl Cups {
    /// `made`: all the skin as made. `body` and `top`: the faces of her trunk and of the top. `tight`: it lies on her.
    pub fn new(made: &[V3], body: &[[u32; 3]], top: &[[u32; 3]], tight: bool) -> Option<Cups> {
        let [near, under] = if tight { [NEAR, UNDER] } else { LOOSE };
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
            let (t, w) = skin.on(*p, near)?;
            let h = (*p - sum(&skin.pos, (&t, &w))).dot(sum(&skin.vert_n, (&t, &w)).normalized());
            let least = |h: f32| if h < 2.0 * LEAST { LEAST + h * h / (4.0 * LEAST) } else { h };
            (h > -under).then_some((t, w, least(h.max(0.0)) - if *inside { INSIDE } else { 0.0 }))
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
        Some(Cups { low, up, tris, ring, skin, over, size, more: 0.0 })
    }

    /// For what is worn over a tight top: that is seen in more detail than it is reckoned with here.
    pub fn over_top(self) -> Cups {
        Cups { more: OVER_TOP, ..self }
    }

    /// The faces of the top that are seen from outside, or else those that are only seen from inside.
    pub fn faces(&self, outside: bool) -> impl Iterator<Item = [u32; 3]> + '_ {
        self.tris.iter().filter(move |t| (t.1 == CLEAR) == outside).map(|t| t.0.map(|v| self.up[v as usize]))
    }

    /// The skin around the top in a pose. `x`: all its points, and maybe more behind them.
    pub fn skin(&self, x: &[V3]) -> Body {
        let mut skin = self.skin.clone();
        skin.set(&self.low.iter().map(|v| x[*v as usize]).collect::<Vec<_>>());
        skin
    }

    /// The skin next to a point: a place on it that lies as high as cloth is to stay, and the way up from there.
    pub fn below(&self, skin: &Body, p: V3) -> Option<(V3, V3)> {
        skin.nearest(p, AROUND / 2.0).map(|(q, n, _)| (q, n, (p - q).dot(n))).filter(|f| f.2 < CLOSE).map(|(q, n, h)| (q + n * h.clamp(LEAST, HIGH), n))
    }

    /// How far a point is off the skin next to it, less than nothing inside.
    pub fn off(&self, skin: &Body, p: V3) -> Option<f32> {
        height(skin, p, 0.03).map(|h| h.0)
    }

    /// Between the points the skin can still be in front of a face. `p`: the points of the top. `close`: which may be. `less`: so
    /// much closer than else will do.
    fn clear(&self, skin: &Body, p: &mut [V3], close: &mut [bool], less: f32) {
        for _ in 0..ROUNDS {
            let out: Vec<(usize, f32, V3)> = self.tris.par_iter().enumerate().with_min_len(64).filter(|t| t.1.0.iter().any(|v| close[*v as usize])).filter_map(|(k, (t, clear))| {
                let (outside, clear) = (*clear == CLEAR, clear + self.more);
                let mid = height(skin, sum(p, (t, &[1.0 / 3.0; 3])), 0.03)?;
                // Dear, so only of a wide face on the outside that is close.
                let wide = outside && mid.0 < ROUND + self.more && size(p, t) > WIDE;
                let (h, n) = LOOKS.iter().take(if wide { 3 } else { 0 }).filter_map(|w| height(skin, sum(p, (t, w)), NEXT_TO)).map(|(h, n)| (h - MORE, n)).chain([mid]).min_by(|a, b| a.0.total_cmp(&b.0))?;
                (h < clear - less).then_some((k, clear - less - h, n))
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
    }

    /// The same for the near mesh, whose points are those of the top in their own order, from `from` on among all. `was`: before, to go
    /// back to.
    pub fn clear_all(&self, skin: &Body, from: usize, x: &mut [V3], was: &[V3], own: &[V3], moved: impl Fn(usize) -> bool + Sync) {
        let at = |v: &u32| *v as usize - from;
        let mut p: Vec<V3> = self.up.iter().map(|v| x[at(v)]).collect();
        self.clear(skin, &mut p, &mut self.up.iter().map(|v| moved(at(v))).collect::<Vec<_>>(), 0.0);
        // Under a breast that lies on the ribs there is skin on both sides: who ended up further in than before goes back.
        let back: Vec<bool> = p.par_iter().zip(&self.up).with_min_len(64).map(|(p, v)| moved(at(v)) && height(skin, *p, AROUND).is_some_and(|h| h.0 < 0.0 && height(skin, was[at(v)], AROUND).is_none_or(|w| w.0 > h.0))).collect();
        let mut by: Vec<V3> = self.up.iter().zip(p).zip(back).map(|((v, p), back)| if back || !p.is_finite() { V3::ZERO } else { p - was[at(v)] }).collect();
        together(&self.ring, |v| was[at(&self.up[v])], |v| own[at(&self.up[v])], &mut by);
        self.up.iter().zip(by).for_each(|(v, by)| x[at(v)] = was[at(v)] + by);
    }

    /// Where the outside of the near mesh came further into the skin on the way from `was` to `x`, it goes back to `was`, and what
    /// is around it a part of the way.
    pub fn give_back(&self, skin: &Body, from: usize, x: &mut [V3], was: &[V3], moved: impl Fn(usize) -> bool + Sync) {
        let at = |v: &u32| self.up[*v as usize] as usize - from;
        let deep = |x: &[V3], t: &[u32; 3], w: &[f32; 3]| height(skin, x[at(&t[0])] * w[0] + x[at(&t[1])] * w[1] + x[at(&t[2])] * w[2], 0.03).map(|h| h.0);
        let sunk: Vec<&[u32; 3]> = self.tris.par_iter().with_min_len(64).filter(|t| t.1 == CLEAR && t.0.iter().any(|v| moved(at(v)))).filter_map(|(t, _)| {
            let [a, b, c] = [0, 1, 2].map(|k| x[at(&t[k])]);
            let wide = (b - a).cross(c - a).norm() * 0.5 > WIDE;
            [[1.0 / 3.0; 3]].iter().chain(LOOKS.iter().take(if wide { 3 } else { 0 })).any(|w| deep(x, t, w).is_some_and(|h| h < 0.0 && deep(was, t, w).is_none_or(|o| o > h + SAME))).then_some(t)
        }).collect();
        if sunk.is_empty() { return }
        let mut share = vec![0.0f32; self.up.len()];
        sunk.iter().for_each(|t| t.iter().for_each(|v| share[*v as usize] = 1.0));
        for _ in 0..2 {
            share = self.ring.iter().enumerate().map(|(v, r)| share[v].max(0.5 * r.iter().fold(0.0, |a, o| share[*o as usize].max(a)))).collect();
        }
        self.up.iter().zip(share).filter(|s| s.1 > 0.0).for_each(|(v, s)| { let v = *v as usize - from; x[v] = x[v] + (was[v] - x[v]) * s });
    }

    /// The near mesh was drawn together from `was` to `x`: what this took into the skin comes out again, no point by more than it
    /// was drawn. Where skin meets skin the way out is not sure, and more than that would fold the cloth.
    pub fn clear_drawn(&self, skin: &Body, from: usize, x: &mut [V3], was: &[V3], own: &[V3], least: f32) {
        let at = |v: &u32| *v as usize - from;
        let far: Vec<f32> = self.up.iter().map(|v| (x[at(v)] - was[at(v)]).norm()).collect();
        let mut close: Vec<bool> = far.iter().map(|d| *d > least).collect();
        if !close.contains(&true) {
            return;
        }
        let mut p: Vec<V3> = self.up.iter().map(|v| x[at(v)]).collect();
        self.clear(skin, &mut p, &mut close, 0.0);
        let mut by: Vec<V3> = self.up.iter().zip(p).zip(far).map(|((v, p), far)| {
            let by = p - x[at(v)];
            if by.is_finite() { by * (far / by.norm().max(1e-9)).min(1.0) } else { V3::ZERO }
        }).collect();
        // The cloth around comes along, or it would tear.
        for _ in 0..EASED {
            by = self.ring.iter().enumerate().map(|(v, r)| {
                let around = r.iter().fold(V3::ZERO, |a, o| a + by[*o as usize]) * (1.0 / r.len().max(1) as f32);
                if around.norm2() > by[v].norm2() { around } else { by[v] }
            }).collect();
        }
        // But never so differently that it is torn: rather a little skin.
        together(&self.ring, |v| x[at(&self.up[v])], |v| own[at(&self.up[v])], &mut by);
        self.up.iter().zip(by).for_each(|(v, by)| x[at(v)] = x[at(v)] + by);
    }

    /// `x`: all points of the skin in a pose.
    pub fn keep(&self, x: &mut [V3]) {
        self.keep_low(&self.skin(x), x, |_| false, |_| 0.0)
    }

    /// The same, but the points for which `low` is true may lie as low as an edge does. `pressed`: how far each point of the skin
    /// is pressed in: by what lies on it, so that goes in with it.
    pub fn keep_low(&self, skin: &Body, x: &mut [V3], low: impl Fn(usize) -> bool, pressed: impl Fn(usize) -> f32) {
        self.go(skin, x, low, pressed, true)
    }

    /// Looser cloth: only what goes in with the skin.
    pub fn press(&self, skin: &Body, x: &mut [V3], pressed: impl Fn(usize) -> f32) {
        self.go(skin, x, |_| false, pressed, false)
    }

    fn go(&self, skin: &Body, x: &mut [V3], low: impl Fn(usize) -> bool, pressed: impl Fn(usize) -> f32, keep: bool) {
        let mut p: Vec<V3> = self.up.iter().map(|v| x[*v as usize]).collect();
        let made: Vec<f32> = self.over.iter().zip(&self.size).zip(&self.up).map(|((o, was), v)| o.map_or(0.0, |o| {
            let h = o.2 * (size(&skin.pos, &o.0) / was.max(1e-12)).sqrt().clamp(1.0, BIGGER);
            if low(*v as usize) { h.min(LOW) } else { h }
        })).collect();
        // How much of the way each point goes.
        let (mut share, mut close): (Vec<f32>, Vec<bool>) = p.par_iter().zip(&self.over).zip(&made).with_min_len(64).map(|((p, over), made)| {
            if over.is_none() || !keep { return (0.0, false); }
            let h = height(skin, *p, REACH).map_or(f32::MAX, |h| h.0);
            let s = ((made - h) / SOFT).clamp(0.0, 1.0);
            (s * s * (3.0 - 2.0 * s), h < SAFE)
        }).unzip();
        let mut made = made;
        for ((share, over), made) in share.iter_mut().zip(&self.over).zip(&mut made) {
            let Some((t, w, _)) = over else { continue };
            let by = (t.iter().zip(w).map(|(v, w)| pressed(self.low[*v as usize] as usize) * w).sum::<f32>() / PRESSED).clamp(0.0, 1.0);
            if by > 0.0 {
                let by = by * by * (3.0 - 2.0 * by);
                *share = share.max(by);
                *made += (made.min(ON[usize::from(!keep)]) - *made) * by;
            }
        }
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
        self.clear(skin, &mut p, &mut close, 0.0);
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
        let cups = Cups::new(&made, &faces(0), &faces(121), true).unwrap();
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
