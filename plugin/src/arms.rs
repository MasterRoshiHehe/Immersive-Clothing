//! Her bare arms against the sides of what she wears. A hand on the waist must not drag a dress along, so the solver leaves arms
//! without a sleeve alone; but then a loose shirt goes right through an arm that hangs down. Here such cloth gives way to the
//! arm, and only toward the skin it hangs over: never outward, and never into that skin.
use ogc::contact::Body;
use ogc::math::V3;
use rayon::prelude::*;

use crate::bones::Aff;

/// The parts of an arm: from which bone to which.
pub const PARTS: [[&str; 2]; 6] = [
    ["SKEL_L_UpperArm", "SKEL_L_Forearm"], ["SKEL_R_UpperArm", "SKEL_R_Forearm"],
    ["SKEL_L_Forearm", "SKEL_L_Hand"], ["SKEL_R_Forearm", "SKEL_R_Hand"],
    ["SKEL_L_Hand", "SKEL_L_Finger20"], ["SKEL_R_Hand", "SKEL_R_Finger20"],
];
/// How thick a part is, by the place along it and around it.
const ALONG: usize = 8;
const ROUND: usize = 12;
/// No part of an arm is thicker than this.
const THICK: f32 = 0.11;
/// Cloth stays this far off the arm, and this far over what it hangs over.
const OFF: f32 = 0.002;
const OVER: f32 = 0.002;
/// Cloth farther from skin than this is let be.
const LOOSE: f32 = 0.2;
/// More of it on the bones of the arm than this: it is a sleeve.
const SLEEVE: f32 = 0.35;
/// The cloth next to it comes along.
const ROUNDS: usize = 4;

struct Part { bone: usize, from: V3, axis: V3, side: V3, up: V3, len: f32, thick: [[f32; ROUND]; ALONG] }

impl Part {
    /// How deep a place, as made, is in this part.
    fn depth(&self, p: V3) -> f32 {
        let d = p - self.from;
        let t = d.dot(self.axis);
        if t < 0.0 || t > self.len {
            return -1.0;
        }
        let (x, y) = (d.dot(self.side), d.dot(self.up));
        let r = (x * x + y * y).sqrt();
        if r > THICK {
            return -1.0;
        }
        let (a, b) = ((t / self.len * ALONG as f32 - 0.5).clamp(0.0, ALONG as f32 - 1.0), (y.atan2(x) / std::f32::consts::TAU).rem_euclid(1.0) * ROUND as f32);
        let (i, j) = (a as usize, b as usize % ROUND);
        let (f, g) = (a - i as f32, b.fract());
        let row = |i: usize| self.thick[i.min(ALONG - 1)][j] * (1.0 - g) + self.thick[i.min(ALONG - 1)][(j + 1) % ROUND] * g;
        row(i) * (1.0 - f) + row(i + 1) * f - r
    }

    /// For a place on the other side of this bone than `foot`: which share of the way there leads to the bone.
    fn across(&self, back: &Aff, foot: V3, x: V3) -> Option<f32> {
        let off = |q: V3| { let d = back.point(q) - self.from; let t = d.dot(self.axis); (t, d - self.axis * t) };
        let ((t, there), (_, body)) = (off(x), off(foot));
        let (a, b) = (there.dot(body), body.dot(body));
        ((0.0..=self.len).contains(&t) && there.norm() < 2.0 * THICK && a < 0.0).then(|| a / (a - b))
    }
}

/// A point that gives way: itself, the skin under it, how far over that it stays, and the points next to it in this list.
struct Side { v: u32, foot: ([u32; 3], [f32; 3]), over: f32, ring: Vec<u32> }

impl Side {
    fn under(&self, bare: &[V3]) -> V3 {
        self.foot.0.iter().zip(self.foot.1).fold(V3::ZERO, |a, (v, w)| a + bare[*v as usize] * w)
    }
}

/// For one mesh.
#[derive(Default)]
pub struct Sides(Vec<Side>);

impl Sides {
    pub fn join(mut self, mut o: Sides) -> Sides {
        let n = self.0.len() as u32;
        o.0.iter_mut().for_each(|s| s.ring.iter_mut().for_each(|r| *r += n));
        self.0.append(&mut o.0);
        self
    }
}

#[derive(Default)]
pub struct Arms(Vec<Part>);

impl Arms {
    /// `bone`: where a bone is among those known, and its place as made. `arm`: which points of the skin are of the arms.
    pub fn new(skin: &[V3], arm: &[bool], bone: impl Fn(&str) -> Option<(usize, V3)>) -> Arms {
        Arms(PARTS.iter().filter_map(|[a, b]| {
            let ((bone, from), (_, to)) = (bone(a)?, bone(b)?);
            let (len, axis) = ((to - from).norm(), (to - from).normalized());
            let side = axis.cross(if axis.x.abs() < 0.7 { ogc::math::v3(1.0, 0.0, 0.0) } else { ogc::math::v3(0.0, 1.0, 0.0) }).normalized();
            let mut p = Part { bone, from, axis, side, up: axis.cross(side), len, thick: [[0.0; ROUND]; ALONG] };
            let mut n = [[0.0f32; ROUND]; ALONG];
            for q in skin.iter().zip(arm).filter(|s| *s.1).map(|s| *s.0 - from) {
                let (t, x, y) = (q.dot(axis) / len, q.dot(p.side), q.dot(p.up));
                let r = (x * x + y * y).sqrt();
                if (0.0..1.0).contains(&t) && r < THICK {
                    let (i, j) = ((t * ALONG as f32) as usize, ((y.atan2(x) / std::f32::consts::TAU).rem_euclid(1.0) * ROUND as f32).round() as usize % ROUND);
                    (p.thick[i][j], n[i][j]) = (p.thick[i][j] + r, n[i][j] + 1.0);
                }
            }
            let all = n.iter().flatten().sum::<f32>();
            let mean = p.thick.iter().flatten().sum::<f32>() / all.max(1.0);
            for (r, n) in p.thick.iter_mut().zip(&n) {
                let (sum, some) = (r.iter().sum::<f32>(), n.iter().sum::<f32>());
                let row = if some > 0.0 { sum / some } else { mean };
                r.iter_mut().zip(n).for_each(|(r, n)| *r = if *n > 0.0 { *r / n } else { row });
            }
            (all > 20.0).then_some(p)
        }).collect())
    }

    /// `share`: how much of a point is on the bones of the arms. `under`: the other garments, as made.
    pub fn sides(&self, made: &[V3], tris: &[[u32; 3]], share: impl Fn(usize) -> f32 + Sync, stays: impl Fn(usize) -> bool + Sync, trunk: &Body, under: &[Body]) -> Sides {
        if self.0.is_empty() {
            return Sides::default();
        }
        let mut all: Vec<Side> = (0..made.len()).into_par_iter().with_min_len(64).filter(|v| !stays(*v) && share(*v) < SLEEVE).filter_map(|v| {
            let p = made[v];
            if self.0.iter().any(|a| a.depth(p) > -OFF) { return None }
            let foot = trunk.on(p, LOOSE)?;
            let f = foot.0.iter().zip(foot.1).fold(V3::ZERO, |a, (v, w)| a + trunk.pos[*v as usize] * w);
            let far = (p - f).norm();
            // Something else worn under it there.
            let over = under.iter().filter_map(|u| {
                let (t, w) = u.on(p, far)?;
                let q = t.iter().zip(w).fold(V3::ZERO, |a, (v, w)| a + u.pos[*v as usize] * w);
                let h = (q - f).dot(p - f) / far.max(1e-6);
                (h > 0.0 && h < far - 1e-4).then_some(h)
            }).fold(0.0, f32::max);
            Some(Side { v: v as u32, foot, over: (over + OVER).min(far), ring: Vec::new() })
        }).collect();
        let mut of = vec![u32::MAX; made.len()];
        all.iter().enumerate().for_each(|(i, s)| of[s.v as usize] = i as u32);
        for t in tris {
            for k in 0..3 {
                let (a, b) = (of[t[k] as usize], of[t[(k + 1) % 3] as usize]);
                if a != u32::MAX && b != u32::MAX {
                    all[a as usize].ring.push(b);
                    all[b as usize].ring.push(a);
                }
            }
        }
        all.iter_mut().for_each(|s| { s.ring.sort_unstable(); s.ring.dedup() });
        Sides(all)
    }

    /// Points an arm took along to its far side: `x`, where they are, lies across its bone from the skin they hang over, while
    /// the game has them, `at`, on the side of that skin, be it in the arm.
    pub fn beyond(&self, sides: &Sides, m: &[Aff], bare: &[V3], at: &[V3], x: &[V3]) -> Vec<u32> {
        let arms: Vec<(&Part, Aff)> = self.0.iter().filter_map(|p| Some((p, m[p.bone].inverse()?))).collect();
        sides.0.par_iter().with_min_len(256).filter(|s| {
            let foot = s.under(bare);
            arms.iter().any(|(p, back)| p.across(back, foot, x[s.v as usize]).is_some() && p.across(back, foot, at[s.v as usize]).is_none())
        }).map(|s| s.v).collect()
    }

    /// `x`: where the points are, asked for only near an arm; `at`: where the game has them; `m`: all bones; `bare`: the skin. Gives the
    /// ways to go.
    pub fn part(&self, sides: &Sides, m: &[Aff], bare: &[V3], at: impl Fn(usize) -> V3, x: impl Fn(usize) -> V3) -> Vec<(u32, V3)> {
        // Most cloth is nowhere near an arm, and this is done in each frame: a ball around each part tells.
        let arms: Vec<(&Part, Aff, V3, f32)> = self.0.iter().filter_map(|p| {
            let far = ((p.len * 0.5).powi(2) + THICK * THICK).sqrt() * m[p.bone].m.iter().map(|c| c.norm()).fold(0.0, f32::max);
            Some((p, m[p.bone].inverse()?, m[p.bone].point(p.from + p.axis * (p.len * 0.5)), far * far))
        }).collect();
        let depth = |p: V3| arms.iter().filter(|a| { let d = p - a.2; d.dot(d) < a.3 }).map(|(a, back, ..)| a.depth(back.point(p))).fold(-1.0, f32::max);
        let way = |s: &Side, p: V3| {
            let f = s.under(bare) - p;
            let far = f.norm();
            (f * (1.0 / far.max(1e-6)), (far - s.over).max(0.0))
        };
        // From `by` on until it is out on the side of the body, or on it.
        let leave = |s: &Side, p: V3, mut by: f32| {
            let mut d = depth(p + if by > 0.0 { way(s, p).0 * by } else { V3::ZERO }) + OFF;
            if d <= 0.0 || d.is_nan() { return by }
            let (to, most) = way(s, p);
            for _ in 0..16 {
                by += d.max(0.001);
                if by >= most { return most }
                d = depth(p + to * by) + OFF;
                if d <= 0.0 { break }
            }
            by
        };
        let mut go = vec![0.0f32; sides.0.len()];
        let mut some = Vec::new();
        for (i, s) in sides.0.iter().enumerate() {
            let p = x(s.v as usize);
            // On the far side of an arm it is out of it too, but goes back through it.
            let back = arms.iter().filter(|a| { let d = p - a.2; d.dot(d) < a.3 }).filter_map(|(a, back, ..)| {
                let foot = s.under(bare);
                a.across(back, foot, p).filter(|_| a.across(back, foot, at(s.v as usize)).is_none()).map(|k| (foot - p).norm() * k)
            }).fold(0.0, f32::max);
            let by = leave(s, p, back);
            if by > 0.0 { go[i] = by; some.push(i as u32) }
        }
        if some.is_empty() {
            return Vec::new();
        }
        for _ in 0..ROUNDS {
            some.extend(some.iter().flat_map(|i| sides.0[*i as usize].ring.iter().copied()).collect::<Vec<_>>());
            some.sort_unstable();
            some.dedup();
            let next: Vec<f32> = some.iter().map(|i| {
                let ring = &sides.0[*i as usize].ring;
                go[*i as usize].max(ring.iter().map(|r| go[*r as usize]).sum::<f32>() / ring.len().max(1) as f32)
            }).collect();
            some.iter().zip(next).for_each(|(i, g)| go[*i as usize] = g);
        }
        // Cloth in front of the arm that came along may be in it now.
        some.iter().filter(|i| go[**i as usize] > 1e-5).map(|i| {
            let s = &sides.0[*i as usize];
            let p = x(s.v as usize);
            let (to, most) = way(s, p);
            (s.v, to * leave(s, p, go[*i as usize].min(most)).min(most))
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    #[test]
    fn cloth_in_an_arm_goes_toward_the_body_and_stops_at_it() {
        // An arm of 4 cm along z beside a wall at x = 0, as made far off; now moved to it.
        let skin: Vec<V3> = (0..240).map(|i| { let a = i as f32 * 0.5236; v3(0.5 + 0.04 * a.cos(), 0.04 * a.sin(), (i / 12) as f32 * 0.014) }).collect();
        let arms = Arms::new(&skin, &vec![true; 240], |n| match n { "SKEL_L_UpperArm" => Some((0, v3(0.5, 0.0, 0.0))), "SKEL_L_Forearm" => Some((1, v3(0.5, 0.0, 0.28))), _ => None });
        let wall = [v3(0.0, -1.0, -1.0), v3(0.0, 1.0, -1.0), v3(0.0, 0.0, 2.0)];
        let trunk = Body::new(3, &[[0, 1, 2]], &wall);
        let made = [v3(0.05, 0.0, 0.14), v3(0.05, 0.0, 0.05), v3(0.05, 0.3, 0.14)];
        let sides = arms.sides(&made, &[], |_| 0.0, |_| false, &trunk, &[]);
        assert_eq!(sides.0.len(), 3);
        let at = |x: f32| vec![Aff { m: [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)], t: v3(x - 0.5, 0.0, 0.0) }];
        // Its inner side is at 3 cm: the two in it go there, the third is not touched.
        let by = arms.part(&sides, &at(0.07), &wall, |v| made[v], |v| made[v]);
        assert!(by.len() == 2 && by.iter().all(|b| (0.02..0.026).contains(&-b.1.x)), "{by:?}");
        // It presses into the wall: cloth stays on that.
        let by = arms.part(&sides, &at(0.03), &wall, |v| made[v], |v| made[v]);
        assert!(by.iter().all(|b| (-b.1.x - 0.048).abs() < 1e-4), "{by:?}");
        assert!(arms.part(&sides, &at(0.3), &wall, |v| made[v], |v| made[v]).is_empty());
        // Out on its far side it goes back through the arm.
        let by = arms.part(&sides, &at(0.07), &wall, |v| made[v], |v| if v == 0 { v3(0.13, 0.0, 0.14) } else { made[v] });
        assert!(by.iter().any(|b| b.0 == 0 && (0.1..0.108).contains(&-b.1.x)), "{by:?}");
        // One that an arm at 6 cm took along to its far side is caught, one before it is not, nor one the game has there too.
        let x = [v3(0.12, 0.0, 0.14), v3(0.02, 0.0, 0.05), made[2]];
        assert_eq!(arms.beyond(&sides, &at(0.06), &wall, &made, &x), [0]);
        assert!(arms.beyond(&sides, &at(0.06), &wall, &x, &x).is_empty());
    }
}
