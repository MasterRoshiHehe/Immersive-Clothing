//! The front of a short small shirt that goes up further than its back ends on her breasts, where cloth stood off her unseen
//! before. There it is brought back to her skin, most at the hem and less above, so that it does not stand open.
use ogc::contact::Body;
use ogc::math::V3;
use rayon::prelude::*;

/// Fully up to so far above the hem, and from there less, to not at all so much higher.
const HEM: [f32; 2] = [0.040, 0.120];
/// So far round to her sides, the same way.
const ROUND: [f32; 2] = [1.00, 0.45];
/// It lies as far off her as made, but no closer than the first. Of what it is further than the second only this share stays.
const LIES: [f32; 2] = [0.003, 0.004];
const STAYS: f32 = 0.25;
/// Up to the first of these angles from her middle, where nothing is under it, it only goes with the cloth beside it.
const BESIDE: [f32; 2] = [0.15, 0.40];
/// Farthest any of it goes, and how often the ways are evened out.
const MOST: f32 = 0.045;
const EVEN: usize = 12;
/// Skin further off than this is not what it lies on.
const REACH: f32 = 0.06;

struct At {
    v: u32,
    much: f32,
    off: f32,
    sure: f32,
}

#[derive(Default)]
pub struct Hug {
    at: Vec<At>,
    /// Her front alone, and which points of her skin these are. What is under a point changes with the pose: her breasts are
    /// larger than those the cloth was made for, and go under it by centimetres.
    skin: Option<(Body, Vec<u32>)>,
    ring: Vec<Vec<u32>>,
}

fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

impl Hug {
    /// `her`: her skin as made, of which the points come again in [`Hug::ways`], and the faces of her trunk.
    pub fn new(made: &[V3], tris: &[[u32; 3]], her: &[V3], trunk: &[[u32; 3]]) -> Hug {
        let front: Vec<[u32; 3]> = trunk.iter().filter(|t| t.iter().all(|v| { let p = her[*v as usize]; p.y < 0.02 && p.x.abs() < 0.25 && (-0.05..0.45).contains(&p.z) })).copied().collect();
        let mut points: Vec<u32> = front.iter().flatten().copied().collect();
        points.sort_unstable();
        points.dedup();
        let front: Vec<[u32; 3]> = front.iter().map(|t| t.map(|v| points.binary_search(&v).unwrap() as u32)).collect();
        let body = Body::new(points.len(), &front, &points.iter().map(|v| her[*v as usize]).collect::<Vec<_>>());
        let turn = |p: &V3| p.x.abs().atan2(-p.y);
        let hem = made.iter().filter(|p| turn(p) < ROUND[0]).map(|p| p.z).fold(f32::MAX, f32::min);
        let at: Vec<At> = made.iter().enumerate().filter_map(|(v, p)| {
            let much = (1.0 - ease((p.z - hem - HEM[0]) / HEM[1])) * (1.0 - ease((turn(p) - ROUND[0]) / ROUND[1]));
            if much <= 0.0 { return None }
            let far = body.nearest(*p, REACH)?.2;
            let off = far.max(LIES[0]).min(LIES[1]) + (far - LIES[1]).max(0.0) * STAYS;
            Some(At { v: v as u32, much, off, sure: ease((turn(p) - BESIDE[0]) / (BESIDE[1] - BESIDE[0])) })
        }).collect();
        let mut of = vec![u32::MAX; made.len()];
        at.iter().enumerate().for_each(|(k, a)| of[a.v as usize] = k as u32);
        let mut ring = vec![Vec::new(); at.len()];
        for t in tris {
            for (a, b) in [(0, 1), (1, 2), (2, 0), (1, 0), (2, 1), (0, 2)] {
                let (a, b) = (of[t[a] as usize], of[t[b] as usize]);
                if a != u32::MAX && b != u32::MAX && !ring[a as usize].contains(&b) { ring[a as usize].push(b) }
            }
        }
        Hug { at, skin: Some((body, points)), ring }
    }

    pub fn is_empty(&self) -> bool {
        self.at.is_empty()
    }

    /// `her`: her skin in this pose. `x`: the cloth. How far each of its points is to go.
    pub fn ways(&self, her: &[V3], x: &[V3]) -> Vec<V3> {
        let mut out = vec![V3::ZERO; x.len()];
        let Some((body, points)) = &self.skin else { return out };
        let mut body = body.clone();
        body.set(&points.iter().map(|v| her[*v as usize]).collect::<Vec<_>>());
        let own: Vec<V3> = self.at.par_iter().with_min_len(32).map(|a| {
            let p = x[a.v as usize];
            // Cloth that is in her already is not this one's to bring out.
            match body.nearest(p, REACH) {
                Some((q, n, far)) if far > a.off && (p - q).dot(n) > 0.0 => (q - p) * ((far - a.off).min(MOST) / far),
                _ => V3::ZERO,
            }
        }).collect();
        let mut way: Vec<V3> = own.iter().zip(&self.at).map(|(w, a)| *w * a.sure).collect();
        for _ in 0..EVEN {
            way = self.at.iter().zip(&own).zip(&self.ring).map(|((a, own), ring)| {
                let sum = ring.iter().fold(V3::ZERO, |s, o| s + way[*o as usize]);
                let by = a.sure * 0.5;
                if ring.is_empty() { *own * a.sure } else { *own * by + sum * ((1.0 - by) / ring.len() as f32) }
            }).collect();
        }
        for (a, way) in self.at.iter().zip(way) { out[a.v as usize] = way * a.much }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    /// The front half of a round body, `r` from its middle, from `low` up.
    fn round(r: f32, low: f32) -> (Vec<V3>, Vec<[u32; 3]>) {
        let n = 25;
        let points = (0..n * 15).map(|i| { let a = ((i % n) as f32 / (n - 1) as f32 - 0.5) * 2.8; v3(a.sin() * r, -a.cos() * r, low + (i / n) as f32 * 0.015) }).collect();
        let tris = (0..14 * n).filter(|i| i % n + 1 < n).flat_map(|i| { let a = i as u32; let n = n as u32; [[a, a + 1, a + n], [a + 1, a + n + 1, a + n]] }).collect();
        (points, tris)
    }

    #[test]
    fn a_hem_that_stands_off_her_comes_back_and_cloth_high_above_stays() {
        let (skin, faces) = round(0.15, 0.10);
        let (made, tris) = round(0.158, 0.13);
        let hug = Hug::new(&made, &tris, &skin, &faces);
        assert!(!hug.is_empty());
        let off = |x: &V3| (x.x.hypot(x.y) - 0.15) * 1e3;
        let mut x: Vec<V3> = made.iter().map(|p| v3(p.x * 1.139, p.y * 1.139, p.z)).collect();
        let was = x.clone();
        let pull = |x: &mut Vec<V3>| { let by = hug.ways(&skin, x); x.iter_mut().zip(by).for_each(|(x, by)| *x = *x + by) };
        pull(&mut x);
        for (v, p) in made.iter().enumerate() {
            let turn = p.x.abs().atan2(-p.y);
            if (0.45..0.8).contains(&turn) && p.z < 0.165 { assert!((2.0..9.0).contains(&off(&x[v])), "{p:?}: {} mm", off(&x[v])) }
            if p.z > 0.295 { assert!((x[v] - was[v]).norm() < 1e-4) }
        }
        // Cloth that lies on her already, or is in her, is let be.
        for by in [1.0, 0.9] {
            let (lies, tris) = round(0.1535, 0.13);
            let hug = Hug::new(&lies, &tris, &skin, &faces);
            let x: Vec<V3> = lies.iter().map(|p| v3(p.x * by, p.y * by, p.z)).collect();
            assert!(hug.ways(&skin, &x).iter().all(|d| d.norm() < 7e-4), "{by}");
        }
    }
}
