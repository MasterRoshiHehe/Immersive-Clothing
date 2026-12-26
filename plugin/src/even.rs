//! Under and beside the breasts cloth is moved the most, and each point by its own bones and its own bit of skin: hems got wavy
//! there and the outline pointed. A garment as made has neither. So what is evened out here is not the cloth but how far it is
//! from where it was made, with the ribcage as the measure: seams, folds and hems stay as they were drawn.
use std::collections::HashMap;

use ogc::math::V3;

use crate::bones::Aff;

/// As made: from the belly to the middle of the breasts, all of it between the inner two.
const UP: [f32; 4] = [0.05, 0.10, 0.235, 0.275];
/// On the front of the trunk.
const WIDE: [f32; 2] = [0.17, 0.21];
const BACK: [f32; 2] = [-0.01, 0.03];
/// So near under the upper edge nothing, and so far under it all.
const EDGE: [f32; 2] = [0.015, 0.045];
/// From where on the points are too far apart for it.
const COARSE: [f32; 2] = [0.022, 0.035];
const BIN: f32 = 0.015;
/// There and back, so that the cloth does not get smaller by it.
const THERE: f32 = 0.55;
const BACKWARD: f32 = -0.57;
const ROUNDS: usize = 6;
/// Another piece this near lies on it.
const NEXT: f32 = 0.012;

/// The points it is about: which, how much, and those next to each; and points of a
/// trim, with the one each lies on.
#[derive(Default)]
pub struct Even { ring: Vec<Vec<u32>>, points: Vec<(u32, f32)>, with: Vec<(u32, u32)> }

fn step(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Even {
    pub fn new(made: &[V3], tris: &[[u32; 3]], stays: impl Fn(usize) -> bool) -> Even {
        let mut ring = vec![Vec::new(); made.len()];
        for t in tris {
            for k in 0..3 {
                ring[t[k] as usize].extend([t[(k + 1) % 3], t[(k + 2) % 3]]);
            }
        }
        // Along an edge only its own points count: twice in the ring is inside, once is the edge.
        let mut upper = vec![false; made.len()];
        for (v, r) in ring.iter_mut().enumerate() {
            r.sort_unstable();
            let once: Vec<u32> = r.chunk_by(|a, b| a == b).filter(|c| c.len() == 1).map(|c| c[0]).collect();
            r.dedup();
            if once.len() == 2 {
                // A neckline is no hem: it stays as it is.
                let (n, up) = r.iter().filter(|o| !once.contains(o)).fold((0.0, 0.0), |a, o| (a.0 + 1.0, a.1 + made[*o as usize].z));
                upper[v] = n > 0.0 && up / n < made[v].z;
                *r = once;
            }
        }
        // Trims and linings are pieces of their own: they stay with what they lie on.
        let cell = |p: V3| [p.x, p.y, p.z].map(|c| (c / NEXT).floor() as i32);
        let mut at = HashMap::<[i32; 3], Vec<u32>>::new();
        (0..made.len()).filter(|v| !ring[*v].is_empty()).for_each(|v| at.entry(cell(made[v])).or_default().push(v as u32));
        let mut piece: Vec<u32> = (0..made.len() as u32).collect();
        fn top(to: &mut [u32], mut i: u32) -> u32 {
            while to[i as usize] != i { to[i as usize] = to[to[i as usize] as usize]; i = to[i as usize] }
            i
        }
        for t in tris {
            for k in 1..3 { let (a, b) = (top(&mut piece, t[0]), top(&mut piece, t[k])); piece[a as usize] = b }
        }
        let piece: Vec<u32> = (0..made.len() as u32).map(|v| top(&mut piece, v)).collect();
        let mut many = vec![0; made.len()];
        piece.iter().for_each(|p| many[*p as usize] += 1);
        let size = |v: usize| (many[piece[v] as usize], piece[v]);
        let near = |v: usize, far: f32| {
            let (p, c, r) = (made[v], cell(made[v]), (far / NEXT).ceil() as i32);
            let cells = (-r..=r).flat_map(move |i| (-r..=r).flat_map(move |j| (-r..=r).map(move |k| [c[0] + i, c[1] + j, c[2] + k])));
            let all = cells.filter_map(|c| at.get(&c)).flatten().filter(|o| size(**o as usize) > size(v)).map(|o| ((made[*o as usize] - p).norm(), *o));
            all.filter(|o| o.0 < far).min_by(|a, b| a.0.total_cmp(&b.0)).map(|o| o.1)
        };
        let mine: Vec<usize> = (0..made.len()).filter(|v| !stays(*v) && !ring[*v].is_empty()).collect();
        let mut on = vec![0; made.len()];
        mine.iter().filter(|v| near(**v, NEXT).is_some()).for_each(|v| on[piece[*v] as usize] += 1);
        // All of a trim goes or none of it.
        let with: Vec<(u32, u32)> = mine.into_iter().filter(|v| on[piece[*v] as usize] * 3 > many[piece[*v] as usize]).filter_map(|v| Some((v as u32, near(v, 4.0 * NEXT)?))).collect();
        let mut goes = vec![false; made.len()];
        with.iter().for_each(|w| goes[w.0 as usize] = true);
        // How high the front goes, by place across: next to a neckline nothing is evened, a trim there would come off.
        let bin = |x: f32| ((x + 0.24) / BIN).clamp(0.0, 31.0) as usize;
        let mut top_at = [f32::MIN; 32];
        made.iter().enumerate().filter(|(v, p)| p.y < -0.03 && !ring[*v].is_empty()).for_each(|(_, p)| top_at[bin(p.x)] = top_at[bin(p.x)].max(p.z));
        let points = (0..made.len()).filter(|v| !stays(*v) && !goes[*v] && !upper[*v] && !ring[*v].is_empty()).filter_map(|v| {
            let p = made[v];
            let w = step(UP[0], UP[1], p.z) * (1.0 - step(UP[2], UP[3], p.z)) * (1.0 - step(WIDE[0], WIDE[1], p.x.abs())) * (1.0 - step(BACK[0], BACK[1], p.y));
            let w = w * step(EDGE[0], EDGE[1], top_at[bin(p.x)] - p.z);
            // In a mesh this coarse the next point is on another part of her.
            let far = ring[v].iter().map(|o| (made[*o as usize] - p).norm()).sum::<f32>() / ring[v].len() as f32;
            let w = w * (1.0 - step(COARSE[0], COARSE[1], far));
            (w > 0.0).then_some((v as u32, w))
        }).collect();
        Even { ring, points, with }
    }

    pub fn out(&self, made: &[V3], chest: &Aff, x: &mut [V3]) {
        if self.points.is_empty() {
            return;
        }
        let was: Vec<V3> = self.with.iter().map(|w| x[w.1 as usize]).collect();
        let mut by: Vec<V3> = x.iter().zip(made).map(|(x, m)| *x - chest.point(*m)).collect();
        for k in 0..2 * ROUNDS {
            let share = if k % 2 == 0 { THERE } else { BACKWARD };
            let next: Vec<V3> = self.points.iter().map(|(v, w)| {
                let r = &self.ring[*v as usize];
                let mean = r.iter().fold(V3::ZERO, |a, o| a + by[*o as usize]) * (1.0 / r.len() as f32);
                let b = by[*v as usize];
                b + (mean - b) * (share * w)
            }).collect();
            self.points.iter().zip(next).for_each(|((v, _), b)| by[*v as usize] = b);
        }
        for (v, _) in &self.points {
            let p = chest.point(made[*v as usize]) + by[*v as usize];
            if p.is_finite() { x[*v as usize] = p }
        }
        // From the biggest piece on, but one on top of another is rare enough to be let be.
        let by: Vec<V3> = self.with.iter().zip(&was).map(|(w, was)| x[w.1 as usize] - *was).collect();
        self.with.iter().zip(by).for_each(|(w, by)| x[w.0 as usize] += by);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    #[test]
    fn a_wavy_hem_gets_even_and_what_was_drawn_stays() {
        // A front of 11 by 9 points, its lower edge at 0.12, with a step in it as made.
        let made: Vec<V3> = (0..99).map(|i| v3((i % 11) as f32 * 0.02 - 0.1, if i % 11 == 5 { -0.12 } else { -0.1 }, 0.12 + (i / 11) as f32 * 0.02)).collect();
        let tris: Vec<[u32; 3]> = (0..80).flat_map(|i| { let a = i / 10 * 11 + i % 10; [[a, a + 1, a + 11], [a + 1, a + 12, a + 11]] }).collect();
        let even = Even::new(&made, &tris, |_| false);
        let one = Aff { m: [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)], t: V3::ZERO };
        let mut x = made.clone();
        even.out(&made, &one, &mut x);
        assert!(x.iter().zip(&made).all(|(a, b)| (*a - *b).norm() < 1e-6));
        (0..11).filter(|k| k % 2 == 0).for_each(|k| x[k].z -= 0.01);
        even.out(&made, &one, &mut x);
        let wave = (1..10).map(|k| (x[k - 1].z + x[k + 1].z - 2.0 * x[k].z).abs()).fold(0.0, f32::max);
        assert!(wave < 0.006, "{wave}");
        assert!((88..99).all(|v| x[v] == made[v]));
    }
}
