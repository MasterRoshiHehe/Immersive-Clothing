//! Buckles, rings and buttons are hard: they turn and move with the cloth, but they don't grow. In the mesh they are small parts of
//! their own, held by nothing but their bones, and where those pull apart, on a big breast or under a small top, such a part would
//! be drawn out. It keeps its shape as made, and the cloth right around it goes along.
use ogc::math::V3;
use rayon::prelude::*;

/// A part no larger than this, and with so many points, is hard. Those that touch are one, up to the second size.
const SIZE: [f32; 2] = [0.06, 0.09];
const POINTS: usize = 8;
const TOUCH: f32 = 0.002;
/// More of them than this are sequins or fringes.
const MOST: usize = 48;
/// So much larger than as made the game itself shows them. Beyond that the shape is kept, and wholly from the second on.
const GROWS: [f32; 2] = [1.12, 1.25];
/// The cloth around goes along, less and less up to this far off.
const AROUND: f32 = 0.05;
/// How often its turn is brought nearer to that of the cloth.
const TURNS: usize = 16;

struct Part {
    points: Vec<u32>,
    /// As made, from their middle.
    shape: Vec<V3>,
    spread: f32,
}

#[derive(Default)]
pub struct Hard {
    parts: Vec<Part>,
    /// Points of the cloth, each with the nearest point of a part and how much of its way it goes.
    around: Vec<(u32, u32, f32)>,
}

fn middle(all: impl Iterator<Item = V3> + Clone) -> V3 {
    let n = all.clone().count().max(1) as f32;
    all.fold(V3::ZERO, |a, p| a + p) / n
}

fn spread(all: impl Iterator<Item = V3> + Clone) -> f32 {
    let (n, sum) = all.fold((0, 0.0), |(n, s), p| (n + 1, s + p.norm2()));
    (sum / n.max(1) as f32).sqrt()
}

/// `p` turned around `w` by its length.
fn turned(p: V3, w: V3) -> V3 {
    let angle = w.norm();
    if angle < 1e-9 {
        return p;
    }
    let (n, (sin, cos)) = (w / angle, angle.sin_cos());
    p * cos + n.cross(p) * sin + n * (n.dot(p) * (1.0 - cos))
}

/// The three axes, turned to lie as `x` does against `shape`.
fn turn(shape: &[V3], x: &[V3]) -> [V3; 3] {
    let axis = |k: usize| V3 { x: (k == 0) as u8 as f32, y: (k == 1) as u8 as f32, z: (k == 2) as u8 as f32 };
    // By axis of the shape, where what lies along it is.
    let a: [V3; 3] = [0, 1, 2].map(|k| shape.iter().zip(x).fold(V3::ZERO, |a, (s, x)| a + *x * s.dot(axis(k))));
    let mut r = [0, 1, 2].map(axis);
    for _ in 0..TURNS {
        let w = (0..3).fold(V3::ZERO, |w, k| w + r[k].cross(a[k])) / ((0..3).map(|k| r[k].dot(a[k])).sum::<f32>().abs() + 1e-9);
        r = r.map(|r| turned(r, w));
        if w.norm() < 1e-4 {
            break;
        }
    }
    r
}

impl Hard {
    /// `made`: as made, in the size it was made in. `stays`: points the game moves by itself.
    pub fn new(made: &[V3], tris: &[[u32; 3]], stays: impl Fn(usize) -> bool + Sync) -> Hard {
        let mut of: Vec<u32> = (0..made.len() as u32).collect();
        fn root(of: &mut [u32], mut v: u32) -> u32 {
            while of[v as usize] != v {
                of[v as usize] = of[of[v as usize] as usize];
                v = of[v as usize];
            }
            v
        }
        for t in tris {
            let [a, b, c] = t.map(|v| root(&mut of, v));
            let low = a.min(b).min(c);
            [a, b, c].iter().for_each(|v| of[*v as usize] = low);
        }
        let mut all = std::collections::BTreeMap::<u32, Vec<u32>>::new();
        let mut used: Vec<u32> = tris.iter().flatten().copied().collect();
        used.sort_unstable();
        used.dedup();
        for v in used {
            let r = root(&mut of, v);
            all.entry(r).or_default().push(v);
        }
        let bounds = |p: &[u32]| p.iter().map(|v| made[*v as usize]).fold([made[p[0] as usize]; 2], |[l, h], p| {
            [V3 { x: l.x.min(p.x), y: l.y.min(p.y), z: l.z.min(p.z) }, V3 { x: h.x.max(p.x), y: h.y.max(p.y), z: h.z.max(p.z) }]
        });
        let size = |b: &[V3; 2]| { let d = b[1] - b[0]; d.x.max(d.y).max(d.z) };
        let mut parts: Vec<(Vec<u32>, [V3; 2])> = all.into_values().filter(|p| p.len() >= POINTS && !p.iter().any(|v| stays(*v as usize)))
            .map(|p| { let b = bounds(&p); (p, b) }).filter(|p| size(&p.1) <= SIZE[0]).collect();
        if parts.is_empty() || parts.len() > MOST {
            return Hard::default();
        }
        while let Some((a, b)) = (0..parts.len()).flat_map(|a| (a + 1..parts.len()).map(move |b| (a, b))).find(|(a, b)| {
            let ([al, ah], [bl, bh]) = (parts[*a].1, parts[*b].1);
            let gap = [bl.x - ah.x, al.x - bh.x, bl.y - ah.y, al.y - bh.y, bl.z - ah.z, al.z - bh.z].into_iter().fold(f32::MIN, f32::max);
            gap < TOUCH && size(&bounds(&[parts[*a].0.as_slice(), &parts[*b].0].concat())) <= SIZE[1]
        }) {
            let other = parts.swap_remove(b).0;
            parts[a].0.extend(other);
            parts[a].1 = bounds(&parts[a].0);
        }
        let hard: std::collections::HashSet<u32> = parts.iter().flat_map(|p| p.0.iter().copied()).collect();
        let points: Vec<u32> = parts.iter().flat_map(|p| p.0.iter().copied()).collect();
        let near = |p: V3| parts.iter().any(|(_, [l, h])| p.x > l.x - AROUND && p.x < h.x + AROUND && p.y > l.y - AROUND && p.y < h.y + AROUND && p.z > l.z - AROUND && p.z < h.z + AROUND);
        let around = (0..made.len() as u32).into_par_iter().filter(|v| near(made[*v as usize]) && !hard.contains(v) && !stays(*v as usize)).filter_map(|v| {
            let far = |o: &u32| (made[*o as usize] - made[v as usize]).norm2();
            let o = points.iter().min_by(|a, b| far(a).total_cmp(&far(b)))?;
            let share = 1.0 - far(o).sqrt() / AROUND;
            (share > 0.0).then(|| (v, *o, share * share * (3.0 - 2.0 * share)))
        }).collect();
        let parts = parts.into_iter().map(|(points, _)| {
            let at = points.iter().map(|v| made[*v as usize]);
            let mid = middle(at.clone());
            let shape: Vec<V3> = at.map(|p| p - mid).collect();
            Part { spread: spread(shape.iter().copied()), shape, points }
        }).filter(|p| p.spread > 1e-4).collect();
        Hard { parts, around }
    }

    /// Gives those that were drawn out their shape back.
    pub fn keep(&self, x: &mut [V3]) {
        let mut by = std::collections::HashMap::new();
        for part in &self.parts {
            let mid = middle(part.points.iter().map(|v| x[*v as usize]));
            let at: Vec<V3> = part.points.iter().map(|v| x[*v as usize] - mid).collect();
            let grown = spread(at.iter().copied()) / part.spread;
            let share = ((grown - GROWS[0]) / (GROWS[1] - GROWS[0])).clamp(0.0, 1.0);
            if !(share > 0.0) {
                continue;
            }
            let r = turn(&part.shape, &at);
            for ((v, s), at) in part.points.iter().zip(&part.shape).zip(&at) {
                let to = (r[0] * s.x + r[1] * s.y + r[2] * s.z) * GROWS[0];
                by.insert(*v, (to - *at) * share);
            }
        }
        if by.is_empty() {
            return;
        }
        self.around.iter().for_each(|(v, o, share)| if let Some(d) = by.get(o) { x[*v as usize] += *d * *share });
        by.iter().for_each(|(v, d)| x[*v as usize] += *d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    /// A strap of 30 cm and a buckle of 4 cm on its end.
    fn strap() -> (Vec<V3>, Vec<[u32; 3]>) {
        let grid = |w: usize, h: usize, step: f32, at: V3, from: u32| {
            let p: Vec<V3> = (0..w * h).map(|k| at + v3((k % w) as f32 * step, 0.002 * (k % 2) as f32, (k / w) as f32 * step)).collect();
            let t: Vec<[u32; 3]> = (0..(w - 1) * (h - 1)).flat_map(|k| { let a = from + (k / (w - 1) * w + k % (w - 1)) as u32; [[a, a + 1, a + w as u32], [a + 1, a + 1 + w as u32, a + w as u32]] }).collect();
            (p, t)
        };
        let (mut p, mut t) = grid(4, 31, 0.01, v3(0.0, 0.0, 0.0), 0);
        let (q, u) = grid(5, 5, 0.01, v3(0.0, 0.003, -0.03), p.len() as u32);
        p.extend(q);
        t.extend(u);
        (p, t)
    }

    #[test]
    fn a_buckle_that_is_drawn_out_keeps_its_size_and_the_strap_goes_along() {
        let (made, tris) = strap();
        let hard = Hard::new(&made, &tris, |_| false);
        assert_eq!((hard.parts.len(), hard.parts[0].points.len()), (1, 25));
        // Turned and twice as high.
        let pose = |p: V3| turned(v3(p.x, p.y, p.z * 2.0), v3(0.3, 0.8, -0.5));
        let mut x: Vec<V3> = made.iter().map(|p| pose(*p)).collect();
        let was = x.clone();
        hard.keep(&mut x);
        let (a, b) = (124, 148);
        assert!(((x[a] - x[b]).norm() / (made[a] - made[b]).norm() - GROWS[0]).abs() < 0.01);
        // The end of the strap is as far off the buckle as before, the other end where it was.
        assert!((x[0] - was[0]).norm() > 0.005 && x[123] == was[123]);
        // As the game has it nothing changes.
        let mut same: Vec<V3> = made.iter().map(|p| turned(*p, v3(0.3, 0.8, -0.5))).collect();
        let before = same.clone();
        hard.keep(&mut same);
        assert!(same == before);
    }
}
