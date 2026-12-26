//! Tight cloth has no sharp lines in it that it was not made with. Bones that pull two ways, a breast that hangs over and the
//! rules that move single points all leave some: a fold that does not turn over tears nothing and goes into no skin, and is
//! seen all the same, as a thin dark line. Where such a line is, the points around it are evened out until it is gone.
use ogc::contact::Body;
use ogc::math::V3;
use rayon::prelude::*;

/// Two faces turned against each other by the first more than as made are left alone, from the second on all is done.
const TURNED: [f32; 2] = [18.0, 40.0];
const ROUNDS: usize = 5;
const STEPS: usize = 3;
const STEP: f32 = 0.6;
/// How far around a line points go with it.
const WIDE: usize = 3;
/// The outside is looked for so far from a lining.
const LINING: f32 = 0.012;
/// Cloth this close under other cloth goes where that goes.
const HEM: f32 = 0.004;
const DEEP: f32 = -0.012;
/// No point goes further.
const FARTHEST: f32 = 0.03;

pub struct Iron {
    /// Edges with a face on both sides: the two ends, the third point of each face, and by how much they are turned as made; and the cosine up to which that is
    /// let be.
    pairs: Vec<([u32; 2], [u32; 2], f32, f32)>,
    /// The faces at each point.
    at: Vec<Vec<u32>>,
    tris: Vec<[u32; 3]>,
    near: Vec<Vec<u32>>,
    /// How far each point stands out from the mean of those next to it as made, along its normal, against how far those are.
    out: Vec<f32>,
    /// Points of an open edge: the ones before and behind along it, and how far it stands out from the middle of those as made, along
    /// its normal and across, against how far they are. An edge is evened out only along itself.
    rim: Vec<Option<([u32; 2], [f32; 2])>>,
    /// What stays: where an open edge ends or branches, and what is not tight.
    held: Vec<bool>,
    /// Points of a lining, and the one of the outside each goes with.
    with: Vec<(u32, u32)>,
    /// Cloth right under other cloth, such as a hem, the point over it, and how far that is.
    under: Vec<(u32, u32, f32)>,
}

/// The middle of the two points next to `v` along an open edge, how far they are, and the way across the edge there.
fn beside(x: &[V3], v: usize, [a, b]: [u32; 2], n: V3) -> (V3, f32, V3) {
    let (a, b) = (x[a as usize], x[b as usize]);
    ((a + b) * 0.5, ((a - x[v]).norm() + (b - x[v]).norm()) * 0.5, { let c = (b - a).cross(n); if c.norm() > 1e-9 { c.normalized() } else { V3::ZERO } })
}

fn cosine(x: &[V3], [a, b]: [u32; 2], [c, d]: [u32; 2]) -> f32 {
    let [a, b, c, d] = [a, b, c, d].map(|v| x[v as usize]);
    let (n, m) = ((b - a).cross(c - a), (d - a).cross(b - a));
    let l = (n.norm() * m.norm()).max(1e-14);
    (n.dot(m) / l).clamp(-1.0, 1.0)
}

fn turned(x: &[V3], e: [u32; 2], c: [u32; 2]) -> f32 {
    cosine(x, e, c).acos().to_degrees()
}

fn normals(x: &[V3], tris: &[[u32; 3]]) -> Vec<V3> {
    let mut n = vec![V3::ZERO; x.len()];
    for t in tris {
        let [a, b, c] = t.map(|v| x[v as usize]);
        let f = (b - a).cross(c - a);
        t.iter().for_each(|v| n[*v as usize] = n[*v as usize] + f);
    }
    n.iter_mut().for_each(|n| *n = if n.norm() > 1e-12 { n.normalized() } else { V3::ZERO });
    n
}

impl Iron {
    pub fn new(made: &[V3], tris: &[[u32; 3]], skin: Option<&Body>) -> Iron {
        let mut edges = std::collections::BTreeMap::<(u32, u32), Vec<u32>>::new();
        let mut near = vec![Vec::new(); made.len()];
        for t in tris {
            for k in 0..3 {
                let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                edges.entry((a.min(b), a.max(b))).or_default().push(c);
                for (a, b) in [(a, b), (b, a)] { if !near[a as usize].contains(&b) { near[a as usize].push(b) } }
            }
        }
        let mut held: Vec<bool> = vec![false; made.len()];
        let mut pairs = Vec::new();
        let mut open = vec![Vec::new(); made.len()];
        for ((a, b), c) in edges {
            // More than two faces beside it: a seam with a lining.
            if c.len() == 1 { open[a as usize].push(b); open[b as usize].push(a) } else if let [c, d] = c[..] { let was = turned(made, [a, b], [c, d]); pairs.push(([a, b], [c, d], was, (was + TURNED[0]).min(180.0).to_radians().cos())) } else { held[a as usize] = true; held[b as usize] = true }
        }
        let n = normals(made, tris);
        let out = near.iter().enumerate().map(|(v, near)| {
            let (mean, far) = around(made, v, near);
            (made[v] - mean).dot(n[v]) / far.max(1e-5)
        }).collect();
        held.iter_mut().zip(&open).for_each(|(h, o)| *h |= !matches!(o.len(), 0 | 2));
        let rim = open.iter().enumerate().map(|(v, o)| {
            let &[a, b] = &o[..] else { return None };
            let (mean, far, across) = beside(made, v, [a, b], n[v]);
            let d = made[v] - mean;
            Some(([a, b], [d.dot(n[v]) / far.max(1e-5), d.dot(across) / far.max(1e-5)]))
        }).collect();
        // Something is fastened far under the skin at times. Nobody sees that, and it is no measure for the rest.
        let deep: Vec<bool> = made.par_iter().map(|p| skin.is_some_and(|s| s.height(*p, 0.06).is_none_or(|h| h < DEEP))).collect();
        pairs.retain(|(e, c, ..): &([u32; 2], [u32; 2], f32, f32)| e.iter().chain(c).all(|v| !deep[*v as usize]));
        near.iter_mut().for_each(|near| near.retain(|o| !deep[*o as usize]));
        held.iter_mut().zip(&deep).zip(&near).for_each(|((h, d), near): ((&mut bool, &bool), &Vec<u32>)| *h |= *d || near.is_empty());
        // What looks at the skin is a lining. It goes with the outside, or the two would come through each other.
        let inside: Vec<bool> = made.par_iter().zip(&n).map(|(p, n)| skin.and_then(|s| s.nearest(*p, 0.03)).is_some_and(|s| s.1.dot(*n) < -0.2)).collect();
        let with = inside.par_iter().enumerate().filter(|i| *i.1).filter_map(|(v, _)| {
            let far = |o: usize| (made[o] - made[v]).norm();
            (0..made.len()).filter(|o| !inside[*o] && far(*o) < LINING).min_by(|a, b| far(*a).total_cmp(&far(*b))).map(|o| (v as u32, o as u32))
        }).collect();
        let under: Vec<(u32, u32, f32)> = (0..made.len()).into_par_iter().filter(|v| !inside[*v]).filter_map(|v| {
            (0..made.len()).filter(|&o| !inside[o] && n[o].dot(n[v]) > 0.5).map(|o| (o, made[o] - made[v])).filter(|(_, d)| d.norm() < HEM && d.dot(n[v]) > 0.8 * d.norm() && d.norm() > 3e-4)
                .max_by(|a, b| a.1.dot(n[v]).total_cmp(&b.1.dot(n[v]))).map(|(o, d)| (v as u32, o as u32, d.dot(n[v])))
        }).collect();
        inside.iter().enumerate().filter(|i| *i.1).map(|i| i.0).chain(under.iter().map(|u| u.0 as usize)).for_each(|v| held[v] = true);
        let mut at = vec![Vec::new(); made.len()];
        tris.iter().enumerate().for_each(|(k, t)| t.iter().for_each(|v| at[*v as usize].push(k as u32)));
        Iron { at, pairs, tris: tris.to_vec(), near, out, rim, held, with, under }
    }

    /// How much there is to iron: the length of all lines, each by how sharp it is.
    pub fn lines(&self, x: &[V3]) -> f32 {
        self.pairs.par_iter().with_min_len(1024).filter(|(e, c, _, let_be)| cosine(x, *e, *c) < *let_be).map(|(e, c, was, _)| {
            let by = turned(x, *e, *c);
            (x[e[0] as usize] - x[e[1] as usize]).norm() * ((by - was - TURNED[0]) / 90.0)
        }).sum()
    }

    /// Evens out the lines in `x`.
    /// `below`, by point, where it is and its normal: a place that it is to stay over, and the way up.
    pub fn smooth(&self, own: &[V3], x: &mut [V3], below: impl Fn(usize, V3, V3) -> Option<(V3, V3)> + Sync) {
        let from = x.to_vec();
        let (mut face, mut wanted) = (vec![V3::ZERO; self.tris.len()], vec![false; self.tris.len()]);
        for _ in 0..ROUNDS {
            let mut share = vec![0.0f32; x.len()];
            for (e, c, was, let_be) in &self.pairs {
                if cosine(x, *e, *c) >= *let_be { continue }
                let s = ((turned(x, *e, *c) - was - TURNED[0]) / (TURNED[1] - TURNED[0])).clamp(0.0, 1.0);
                if s > 0.0 { e.iter().chain(c).for_each(|v| share[*v as usize] = share[*v as usize].max(s)) }
            }
            if share.iter().all(|s| *s == 0.0) {
                break;
            }
            for k in 0..WIDE {
                let less = 1.0 - (k + 1) as f32 / (WIDE + 1) as f32;
                share = self.near.iter().zip(&share).map(|(near, s)| near.iter().map(|o| share[*o as usize] * less).fold(*s, f32::max)).collect();
            }
            let go: Vec<(usize, f32)> = share.iter().enumerate().filter(|(v, s)| **s > 0.0 && !self.held[*v]).map(|(v, s)| (v, *s * STEP)).collect();
            wanted.fill(false);
            go.iter().for_each(|(v, _)| self.at[*v].iter().for_each(|t| wanted[*t as usize] = true));
            let mine: Vec<u32> = (0..self.tris.len() as u32).filter(|t| wanted[*t as usize]).collect();
            let look = |face: &mut [V3], x: &[V3]| mine.iter().for_each(|&k| { let [a, b, c] = self.tris[k as usize].map(|v| x[v as usize]); face[k as usize] = (b - a).cross(c - a) });
            look(&mut face, x);
            let normal = |face: &[V3], v: usize| { let n = self.at[v].iter().fold(V3::ZERO, |n, t| n + face[*t as usize]); if n.norm() > 1e-12 { n.normalized() } else { V3::ZERO } };
            let floor: Vec<Option<(V3, V3)>> = go.par_iter().with_min_len(64).map(|(v, _)| below(*v, x[*v], normal(&face, *v))).collect();
            let up: Vec<V3> = go.iter().map(|(v, _)| normal(&face, *v)).collect();
            for _ in 0..STEPS {
                let to: Vec<V3> = go.par_iter().zip(&floor).zip(&up).with_min_len(256).map(|((&(v, s), floor), &n)| {
                    let place = match &self.rim[v] {
                        Some((ends, out)) => { let (mean, far, across) = beside(x, v, *ends, n); mean + n * (out[0] * far) + across * (out[1] * far) }
                        None => { let (mean, far) = around(x, v, &self.near[v]); mean + n * (self.out[v] * far) }
                    };
                    // Up and down only: the points do not lie evenly, and brought to the middle they would fold the faces between them.
                    let to = x[v] + n * ((place - x[v]).dot(n) * s);
                    floor.map_or(to, |(q, up)| to + up * (q - to).dot(up).max(0.0))
                }).collect();
                go.iter().zip(to).for_each(|(&(v, _), to)| {
                    let d = to - from[v];
                    x[v] = from[v] + d * (FARTHEST / d.norm().max(FARTHEST));
                });
            }
            // After each round, so that the next one goes on from cloth that is whole.
            let mut by: Vec<V3> = x.iter().zip(&from).map(|(x, from)| *x - *from).collect();
            crate::cups::together(&self.near, |v| from[v], |v| own[v], &mut by);
            x.iter_mut().zip(&from).zip(&by).for_each(|((x, from), by)| *x = *from + *by);
        }
        if self.under.is_empty() && self.with.is_empty() { return }
        let n = normals(x, &self.tris);
        for &(v, o, deep) in &self.under {
            if x[o as usize] != from[o as usize] { x[v as usize] = x[o as usize] - n[o as usize] * deep }
        }
        self.with.iter().for_each(|&(v, o)| x[v as usize] = x[v as usize] + (x[o as usize] - from[o as usize]));
    }
}

/// The mean of the points next to one, and how far they are from it in the mean.
fn around(x: &[V3], v: usize, near: &[u32]) -> (V3, f32) {
    let k = 1.0 / near.len().max(1) as f32;
    near.iter().fold((V3::ZERO, 0.0), |(m, f), o| (m + x[*o as usize] * k, f + (x[*o as usize] - x[v]).norm() * k))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    #[test]
    fn a_line_goes_and_round_cloth_stays() {
        let at = |bump: bool| (0..441).map(|k| { let (x, y) = ((k % 21) as f32 * 0.005 - 0.05, (k / 21) as f32 * 0.005 - 0.05); v3(x, y, -4.0 * (x * x + y * y) - if bump && k % 21 == 10 { 0.006 } else { 0.0 }) }).collect::<Vec<_>>();
        let tris: Vec<[u32; 3]> = (0..400).flat_map(|i| { let a = i / 20 * 21 + i % 20; [[a, a + 1, a + 21], [a + 1, a + 22, a + 21]] }).collect();
        let made = at(false);
        let iron = Iron::new(&made, &tris, None);
        let mut x = made.clone();
        iron.smooth(&made, &mut x, |_, _, _| None);
        assert!(x == made);
        let worst = |x: &[V3]| iron.pairs.iter().filter(|p| p.0.iter().chain(&p.1).all(|v| x[*v as usize].y.abs() < 0.03)).map(|p| turned(x, p.0, p.1)).fold(0.0, f32::max);
        let mut x = at(true);
        assert!(worst(&x) > 60.0);
        iron.smooth(&made, &mut x, |_, _, _| None);
        assert!(worst(&x) < 25.0, "{}", worst(&x));
        assert!(x.iter().zip(&made).all(|(a, b)| (*a - *b).norm() < 0.007));
    }
}
