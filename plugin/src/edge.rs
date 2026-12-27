//! An open edge of a top lies on her: a neckline, an armhole, the rim of a cup. The bones clothes hang on take only a part of how
//! a bigger breast is shaped, so such an edge can stand off the skin and one looks inside from the side. Here the edge goes
//! back down to the skin, and the cloth behind it a part of the way. Where the cloth runs from breast to breast the edge goes
//! only a part of the way down into the gap.
use std::collections::BinaryHeap;

use ogc::contact::Body;
use ogc::math::V3;
use rayon::prelude::*;

use crate::bones::Aff;
use crate::tent;

/// So far over the skin an edge lies at least.
const LIES: f32 = 0.0025;
/// An edge made further off than this is meant to stand off. One made nearer than that keeps its height, up to so much.
const MEANT: f32 = 0.018;
const MOST: f32 = 0.004;
/// Between the breasts, this near the middle, cloth may be made further off: it goes over from one to the other.
const GAP: [f32; 2] = [0.06, 0.05];
/// So wide is the strip of cloth behind an edge that goes with it, and this much of it goes all the way: hems are folded in.
const STRIP: f32 = 0.07;
const LIP: f32 = 0.012;
/// The skin is looked for so far from an edge.
const REACH: f32 = 0.08;
/// Edges on the trunk, to both sides and up. As made.
const SIDE: f32 = 0.19;
const UP: [f32; 2] = [0.06, 0.46];
/// Shorter edges than this many points are buttonholes and the like.
const SHORT: usize = 8;
/// Which way an edge looks is seen from the cloth within this.
const AROUND: f32 = 0.03;
/// An edge that looks further down than this is a lower hem.
const DOWN: f32 = -0.6;
/// How often the way along an edge is evened out, and that of the strip.
const EVEN: usize = 2;
const EVENED: usize = 3;
/// So far clear of the skin the middle of a face is, looked at so often.
const CLEAR: f32 = 0.0015;
const FACES: usize = 2;
/// So much of the way to the straight line an edge between the breasts keeps: from the side one would look in under a taut one.
const TAUT: f32 = 0.4;
/// The body is that much larger than what is over it.
const ROOM: f32 = 0.09;

/// The edges of one garment.
pub struct Edge {
    /// Which of the garments that may run straight across it is.
    piece: Option<usize>,
    /// The points of the strip, the edge's own first.
    points: Vec<u32>,
    rim: usize,
    /// Of an edge's point, how high it is to lie.
    high: Vec<f32>,
    /// Of every other one, the point of the edge it goes with and how much of the way.
    with: Vec<(u32, f32)>,
    /// The points next to each, by number in `points`.
    ring: Vec<Vec<u32>>,
    /// The skin around, by number among all of it.
    low: Vec<u32>,
    skin: Body,
    tris: Vec<[u32; 3]>,
    /// The faces of the strip, by number in `points`.
    faces: Vec<[u32; 3]>,
    /// By row of the grid of the sheet between the breasts, how much of the gap this garment covers.
    across: Vec<f32>,
}

fn smooth(s: f32) -> f32 {
    let s = s.clamp(0.0, 1.0);
    s * s * (3.0 - 2.0 * s)
}

/// Where the outside of a garment turns into its inside, or it just ends.
pub fn open(made: &[V3], tris: &[[u32; 3]], skin: &Body) -> Vec<[u32; 2]> {
    let ways: Vec<f32> = tris.par_iter().map(|t| {
        let [a, b, c] = t.map(|v| made[v as usize]);
        let f = (b - a).cross(c - a);
        skin.nearest((a + b + c) / 3.0, REACH).map_or(0.0, |n| f.normalized().dot(n.1))
    }).collect();
    let mut sides = std::collections::BTreeMap::<[u32; 2], (u32, bool, bool)>::new();
    for (t, way) in tris.iter().zip(&ways) {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let e = sides.entry([a.min(b), a.max(b)]).or_default();
            *e = (e.0 + 1, e.1 || *way > 0.0, e.2 || *way < 0.0);
        }
    }
    sides.into_iter().filter(|(_, (n, out, back))| *n == 1 || *out && *back).map(|e| e.0).collect()
}

impl Edge {
    /// `made`: all points as made, `tris`: this garment's faces. `skin_from`: where the skin's points begin in `made`, `body`:
    /// its faces, numbered from there. `tight`: a bra or a swimsuit, whose lower edge lies on the skin too. `stays`: points the
    /// game moves by itself.
    pub fn new(made: &[V3], tris: &[[u32; 3]], skin_from: usize, body: &[[u32; 3]], piece: Option<usize>, tight: bool, stays: &[bool]) -> Option<Edge> {
        let mut next = std::collections::BTreeMap::<u32, Vec<u32>>::new();
        for t in tris {
            for k in 0..3 {
                for o in [t[(k + 1) % 3], t[(k + 2) % 3]] {
                    let next = next.entry(t[k]).or_default();
                    if !next.contains(&o) { next.push(o) }
                }
            }
        }
        let skin = &made[skin_from..];
        let on = |p: &V3| p.x.abs() < SIDE && (UP[0]..UP[1]).contains(&p.z);
        let (low, faces) = tent::numbered(body.iter().copied().filter(|t| t.iter().any(|v| { let p = skin[*v as usize]; p.x.abs() < SIDE + ROOM && p.z > UP[0] - ROOM && p.z < UP[1] + ROOM })));
        if faces.is_empty() {
            return None;
        }
        let skin = Body::new(low.len(), &faces, &low.iter().map(|v| skin[*v as usize]).collect::<Vec<_>>());
        let mut along = std::collections::BTreeMap::<u32, Vec<u32>>::new();
        for [a, b] in open(made, tris, &skin) {
            along.entry(a).or_default().push(b);
            along.entry(b).or_default().push(a);
        }
        // Edge by edge.
        let mut done = std::collections::BTreeSet::new();
        let mut rim: Vec<(u32, f32)> = Vec::new();
        for v in along.keys() {
            if !done.insert(*v) {
                continue;
            }
            let (mut all, mut k) = (vec![*v], 0);
            while k < all.len() {
                along[&all[k]].iter().for_each(|o| if done.insert(*o) { all.push(*o) });
                k += 1;
            }
            if all.len() < SHORT {
                continue;
            }
            rim.extend(all.into_iter().filter(|v| on(&made[*v as usize]) && !stays.get(*v as usize).copied().unwrap_or(false)).filter_map(|v| {
                let p = made[v as usize];
                let near: Vec<V3> = next.keys().map(|o| made[*o as usize]).filter(|o| (*o - p).norm2() < AROUND * AROUND).collect();
                let way = (p - near.iter().fold(V3::ZERO, |a, o| a + *o) * (1.0 / near.len() as f32)).normalized();
                let (q, n, _) = skin.nearest(p, if p.x.abs() < GAP[0] && p.y < 0.0 { GAP[1] } else { MEANT })?;
                (tight || way.z > DOWN).then_some((v, (p - q).dot(n).clamp(LIES, MOST)))
            }));
        }
        if rim.is_empty() {
            return None;
        }
        // From the edge into the cloth, the nearest first.
        let mut heap: BinaryHeap<(std::cmp::Reverse<u32>, u32, u32)> = rim.iter().enumerate().map(|(k, r)| (std::cmp::Reverse(0), r.0, k as u32)).collect();
        let mut far = std::collections::BTreeMap::<u32, (u32, f32)>::new();
        while let Some((std::cmp::Reverse(um), v, from)) = heap.pop() {
            if far.contains_key(&v) || stays.get(v as usize).copied().unwrap_or(false) {
                continue;
            }
            far.insert(v, (from, um as f32 * 1e-6));
            for o in &next[&v] {
                let d = um as f32 * 1e-6 + (made[*o as usize] - made[v as usize]).norm();
                if d < STRIP && !far.contains_key(o) { heap.push((std::cmp::Reverse((d * 1e6) as u32), *o, from)) }
            }
        }
        rim.iter().for_each(|r| { far.remove(&r.0); });
        let points: Vec<u32> = rim.iter().map(|r| r.0).chain(far.keys().copied()).collect();
        let number: std::collections::BTreeMap<u32, u32> = points.iter().enumerate().map(|(k, v)| (*v, k as u32)).collect();
        let ring = points.iter().map(|v| next[v].iter().filter_map(|o| number.get(o)).copied().collect()).collect();
        let strip = tris.iter().filter_map(|t| Some([*number.get(&t[0])?, *number.get(&t[1])?, *number.get(&t[2])?])).collect();
        let with = far.values().map(|(k, d)| (*k, 1.0 - smooth((d - LIP) / (STRIP - LIP)))).collect();
        let across = tent::covers_gap(&next.keys().map(|v| made[*v as usize]).collect::<Vec<_>>(), &{
            let number: std::collections::BTreeMap<u32, u32> = next.keys().enumerate().map(|(k, v)| (*v, k as u32)).collect();
            tris.iter().map(|t| t.map(|v| number[&v])).collect::<Vec<_>>()
        }).into_iter().map(|s| s * TAUT).collect();
        Some(Edge { piece, rim: rim.len(), high: rim.iter().map(|r| r.1).collect(), points, with, ring, low, skin, tris: faces, faces: strip, across })
    }

    fn even(&self, by: &mut Vec<V3>, only: usize, rounds: usize) {
        for _ in 0..rounds {
            *by = by.iter().enumerate().map(|(v, b)| {
                let near = self.ring[v].iter().filter(|o| (**o as usize) < only);
                let (sum, n) = near.fold((V3::ZERO, 0.0), |(s, n), o| (s + by[*o as usize], n + 1.0f32));
                if n == 0.0 || v >= only { *b } else { *b * 0.5 + sum * (0.5 / n) }
            }).collect();
        }
    }

    /// Adds the way of each point to `out`. `skin`: all of it in this pose, with what is worn tight on it. `at`: where a point
    /// is. `on`: which garments run straight across the gap.
    pub fn pull(&self, chest: &Aff, on: &[tent::Rule], skin: &[V3], at: impl Fn(usize) -> V3 + Sync, out: &mut [V3]) {
        let mut body = self.skin.clone();
        let mut low: Vec<V3> = self.low.iter().map(|v| skin[*v as usize]).collect();
        if self.piece.is_some_and(|p| on[p].straight) {
            tent::fill_gap(chest, &self.across, &mut low, &self.tris);
        }
        body.set(&low);
        let height = |p: V3| body.nearest(p, REACH).map(|(q, n, d)| (if (p - q).dot(n) < 0.0 { -d } else { d }, q, n));
        let p: Vec<V3> = self.points.iter().map(|v| at(*v as usize)).collect();
        let mut by: Vec<V3> = p[..self.rim].par_iter().zip(&self.high).with_min_len(64).map(|(p, high)| {
            height(*p).filter(|h| h.0 > *high).map_or(V3::ZERO, |(_, q, n)| q + n * *high - *p)
        }).collect();
        self.even(&mut by, self.rim, EVEN);
        let strip: Vec<V3> = self.with.iter().map(|(k, s)| by[*k as usize] * *s).collect();
        by.extend(strip);
        self.even(&mut by, self.points.len(), EVENED);
        // What went along may not end up in the skin.
        let out_of: Vec<V3> = p.par_iter().zip(&by).with_min_len(64).map(|(p, by)| {
            if by.norm2() < 1e-8 { return *by; }
            height(*p + *by).filter(|h| h.0 < LIES).map_or(*by, |(h, _, n)| *by + n * (LIES - h))
        }).collect();
        let mut by = out_of;
        // Nor may the skin come through between them.
        for _ in 0..FACES {
            let out_of: Vec<(usize, V3)> = self.faces.par_iter().enumerate().with_min_len(64).filter(|t| t.1.iter().any(|v| by[*v as usize].norm2() > 1e-8)).filter_map(|(k, t)| {
                let at = t.iter().fold(V3::ZERO, |a, v| a + p[*v as usize] + by[*v as usize]) * (1.0 / 3.0);
                let (h, _, n) = height(at)?;
                (h < CLEAR).then(|| (k, n * (CLEAR - h)))
            }).collect();
            let mut most = std::collections::BTreeMap::<u32, V3>::new();
            for (k, d) in &out_of {
                for v in self.faces[*k] {
                    let m = most.entry(v).or_insert(V3::ZERO);
                    if d.norm2() > m.norm2() { *m = *d }
                }
            }
            most.iter().for_each(|(v, d)| by[*v as usize] = by[*v as usize] + *d);
        }
        self.points.iter().zip(by).filter(|b| b.1.is_finite()).for_each(|(v, by)| out[*v as usize] = out[*v as usize] + by);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    const N: usize = 16;

    /// A wall of 15 by 15 cm that looks forward, a cm between its points.
    fn wall(y: f32) -> Vec<V3> {
        (0..N * N).map(|k| v3((k % N) as f32 * 0.01 - 0.07, y, 0.15 + (k / N) as f32 * 0.01)).collect()
    }

    fn faces(from: usize) -> Vec<[u32; 3]> {
        (0..(N - 1) * (N - 1)).flat_map(|i| { let a = (from + i / (N - 1) * N + i % (N - 1)) as u32; let n = N as u32; [[a, a + 1, a + n], [a + 1, a + n + 1, a + n]] }).collect()
    }

    #[test]
    fn an_edge_that_stands_off_goes_down_to_the_skin_and_what_is_behind_it_less_and_less() {
        let made = [wall(-0.103), wall(-0.1)].concat();
        let edge = Edge::new(&made, &faces(0), N * N, &faces(0), None, false, &[]).unwrap();
        let chest = Aff { m: [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)], t: V3::ZERO };
        let pull = |x: &[V3]| { let mut out = vec![V3::ZERO; made.len()]; edge.pull(&chest, &[], &x[N * N..], |v| x[v], &mut out); out };
        // As made nothing has to go.
        assert!(pull(&made).iter().all(|p| p.norm() < 1e-4));
        // All of it 2 cm off the skin.
        let mut x = made.clone();
        x[..N * N].iter_mut().for_each(|p| p.y -= 0.02);
        let by = pull(&x);
        let off = |v: usize| -0.1 - (x[v].y + by[v].y);
        let column = N / 2;
        let up = |row: usize| off(row * N + column);
        assert!((0.002..0.006).contains(&up(N - 1)), "the neckline lies on: {}", up(N - 1));
        assert!(up(N - 4) > up(N - 1) - 1e-4 && up(N - 7) > up(N - 4) - 1e-4, "{} {}", up(N - 4), up(N - 7));
        // The lower hem of a loose top hangs.
        assert!(up(0) > 0.02, "{}", up(0));
        // None of it ends up in the skin, and the skin itself stays.
        assert!((0..N * N).all(|v| off(v) > 0.001) && by[N * N..].iter().all(|b| *b == V3::ZERO));
    }
}
