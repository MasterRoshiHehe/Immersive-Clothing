//! What lies behind the outside of a garment stays behind it: linings, facings, hems folded in, a flap under another one. All of
//! them are kept over the skin, and the one next to it is pushed the most: it came out in front and stood off as a loose edge.
use std::collections::HashMap;

use ogc::contact::Body;
use ogc::math::V3;
use rayon::prelude::*;

/// As made, a point this far behind an outside face belongs behind it.
const BEHIND: [f32; 2] = [0.0001, 0.006];
/// It is looked for among faces whose middle is this near.
const AROUND: f32 = 0.05;
/// Which side of a face is the outside is told by the skin within this.
const REACH: f32 = 0.08;
/// So far behind it stays at least, and over this much more it is taken all the way back.
const LEAST: f32 = 0.0004;
const SOFT: f32 = 0.0004;
/// What it goes behind is this far off the skin at least, or it goes less far.
const ABOVE: f32 = 0.001;
/// More room than any lining takes.
const FREE: f32 = 0.02;
/// What is behind one thing may be in front of another.
const ROUNDS: usize = 2;

/// Of each such point: itself, the face it is behind, the place on that, and how far.
#[derive(Default)]
pub struct Lining(Vec<(u32, [u32; 3], [f32; 3], f32)>);

fn sum(x: &[V3], t: &[u32; 3], w: &[f32; 3]) -> V3 {
    x[t[0] as usize] * w[0] + x[t[1] as usize] * w[1] + x[t[2] as usize] * w[2]
}

fn way(x: &[V3], t: &[u32; 3]) -> V3 {
    let [a, b, c] = t.map(|v| x[v as usize]);
    (b - a).cross(c - a)
}

/// The place on the plane of a face that is right over or under `p`.
fn over(x: &[V3], t: &[u32; 3], p: V3) -> Option<[f32; 3]> {
    let [a, b, c] = t.map(|v| x[v as usize]);
    let (e, f, g) = (b - a, c - a, p - a);
    let (ee, ef, ff, eg, fg) = (e.dot(e), e.dot(f), f.dot(f), e.dot(g), f.dot(g));
    let det = ee * ff - ef * ef;
    let (v, w) = ((ff * eg - ef * fg) / det, (ee * fg - ef * eg) / det);
    (det > 1e-16 && v.min(w).min(1.0 - v - w) > -0.02).then_some([1.0 - v - w, v, w])
}

impl Lining {
    /// `stays`: which points the game moves by itself.
    pub fn new(made: &[V3], tris: &[[u32; 3]], skin: &Body, stays: impl Fn(usize) -> bool + Sync) -> Lining {
        let mut places = HashMap::<[i32; 3], u32>::new();
        let place: Vec<u32> = made.iter().map(|p| { let n = places.len() as u32; *places.entry([p.x, p.y, p.z].map(|c| (c * 1e5).round() as i32)).or_insert(n) }).collect();
        // By place in space, or each point would have to be held against each face.
        let cell = |p: V3| [p.x, p.y, p.z].map(|c| (c / AROUND).floor() as i32);
        let mut outside = HashMap::<[i32; 3], Vec<([u32; 3], V3, V3)>>::new();
        let faces: Vec<_> = tris.par_iter().with_min_len(256).filter_map(|t| {
            let mid = t.iter().fold(V3::ZERO, |a, v| a + made[*v as usize]) * (1.0 / 3.0);
            let n = way(made, t).normalized();
            skin.nearest(mid, REACH).filter(|s| s.1.dot(n) > 0.0).map(|_| (*t, mid, n))
        }).collect();
        faces.into_iter().for_each(|f| outside.entry(cell(f.1)).or_default().push(f));
        Lining((0..made.len()).into_par_iter().with_min_len(64).filter(|v| !stays(*v)).filter_map(|v| {
            let (p, c) = (made[v], cell(made[v]));
            let mut best: Option<([u32; 3], [f32; 3], f32)> = None;
            for f in (0..27).filter_map(|k| outside.get(&[c[0] + k % 3 - 1, c[1] + k / 3 % 3 - 1, c[2] + k / 9 - 1])).flatten() {
                let h = -(p - made[f.0[0] as usize]).dot(f.2);
                if !(BEHIND[0]..best.map_or(BEHIND[1], |b| b.2)).contains(&h) || (f.1 - p).norm2() > AROUND * AROUND || f.0.iter().any(|o| place[*o as usize] == place[v]) { continue }
                if let Some(w) = over(made, &f.0, p) { best = Some((f.0, w, h)) }
            }
            best.map(|(t, w, h)| (v as u32, t, w, h))
        }).collect())
    }

    /// The points behind something.
    pub fn points(&self) -> impl Iterator<Item = usize> + '_ {
        self.0.iter().map(|l| l.0 as usize)
    }

    /// Of each point behind something, how far off the skin that is. Behind it is no more room than this, and none at all where it
    /// is in the skin itself: she would be bare there. `x`: before `keep`. `deep`: how far off the skin a place is, less than none inside.
    pub fn room(&self, x: &[V3], deep: impl Fn(V3) -> Option<f32> + Sync) -> Vec<f32> {
        self.0.par_iter().with_min_len(64).map(|(v, t, w, far)| {
            let (q, n) = (sum(x, t, w), way(x, t).normalized());
            if (x[*v as usize] - q).dot(n) + far.min(LEAST) <= 0.0 { return FREE }
            deep(q).map_or(FREE, |h| h.clamp(0.0, FREE))
        }).collect()
    }

    /// `room`: see there, or nothing.
    pub fn keep(&self, x: &mut [V3], room: &[f32]) {
        for _ in 0..ROUNDS {
            for (k, (v, t, w, far)) in self.0.iter().enumerate() {
                let (q, n) = (sum(x, t, w), way(x, t).normalized());
                let room = room.get(k).copied().unwrap_or(FREE);
                let far = far.min((room * 0.5).max(LEAST));
                let (p, least) = (x[*v as usize], far.min(LEAST));
                let share = (((p - q).dot(n) + least) / SOFT).clamp(0.0, 1.0) * (room / ABOVE).min(1.0);
                if share > 0.0 { x[*v as usize] = p + (q - n * far - p) * share }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    #[test]
    fn a_lining_that_came_out_goes_back_and_the_outside_never_moves() {
        const N: usize = 8;
        // The outside 6 mm off the skin, the lining 2 mm behind it, looking the other way.
        let sheet = |y: f32| (0..N * N).map(move |k| v3((k % N) as f32 * 0.01, y, (k / N) as f32 * 0.01));
        let faces = |from: u32, out: bool| (0..(N - 1) * (N - 1)).flat_map(move |k| {
            let a = from + (k / (N - 1) * N + k % (N - 1)) as u32;
            let n = N as u32;
            let t = [[a, a + 1, a + n], [a + 1, a + n + 1, a + n]];
            if out { t } else { t.map(|[a, b, c]| [a, c, b]) }
        });
        let skin = Body::new(N * N, &faces(0, true).collect::<Vec<_>>(), &sheet(0.0).collect::<Vec<_>>());
        let made: Vec<V3> = sheet(-0.006).chain(sheet(-0.004)).collect();
        let tris: Vec<_> = faces(0, true).chain(faces((N * N) as u32, false)).collect();
        let lining = Lining::new(&made, &tris, &skin, |_| false);
        assert_eq!(lining.0.len(), N * N);
        let mut x = made.clone();
        lining.keep(&mut x, &[]);
        assert_eq!(x, made);
        x[N * N + 27].y = -0.02;
        lining.keep(&mut x, &[]);
        assert!(x.iter().zip(&made).all(|(a, b)| (*a - *b).norm() < 1e-6), "{:?}", x[N * N + 27]);
        assert!(Lining::new(&made, &tris, &skin, |v| v >= N * N).0.is_empty());
    }
}
