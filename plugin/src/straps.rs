//! Straps carry what they hold: they are straight from the top to the shoulder and lie on the skin on their way. In the game they
//! hang on the skin's bones instead, and where the cups moved they got a bend. Found by shape alone: cut level, a garment is
//! narrow there and stays so for a while.
use std::collections::HashMap;

use ogc::contact::Body;
use ogc::math::V3;

/// As made: cut from here on up, so often, on the front.
const FROM: f32 = 0.27;
const TO: f32 = 0.52;
const STEP: f32 = 0.008;
const BACK: f32 = 0.03;
/// Wider than this it is no strap. From one cut to the next it goes aside no more than that.
const WIDE: f32 = 0.035;
const ASIDE: f32 = 0.012;
const LEAST: usize = 5;
/// Pieces this near to each other are one.
const APART: f32 = 0.004;
/// Its points are this near to its middle, over half of its width.
const NEXT: f32 = 0.006;
/// Its middle stays this far off the skin.
const OVER: f32 = 0.0035;
/// And no further off than this: taut, but pressed on.
const OFF: f32 = 0.008;
const ROUNDS: usize = 60;
/// The skin is looked for so far from the straight line.
const FAR: f32 = 0.15;
/// No strap goes further aside.
const FARTHEST: f32 = 0.05;

/// Its cuts from the lowest up: for each, places between two points. And its points: which, and where among the cuts.
struct Strap { cuts: Vec<Vec<(u32, u32, f32)>>, points: Vec<(u32, f32)> }

#[derive(Default)]
pub struct Straps(Vec<Strap>);

pub struct Cut { pub at: Vec<(u32, u32, f32)>, pub mid: V3, pub wide: f32 }

/// Where a level plane goes through the garment, one for each piece that hangs together there.
pub fn cuts(made: &[V3], tris: &[[u32; 3]], z: f32) -> Vec<Cut> {
    let mut of = HashMap::<(u32, u32), usize>::new();
    let mut at = Vec::new();
    let mut to: Vec<usize> = Vec::new();
    fn top(to: &mut [usize], mut i: usize) -> usize {
        while to[i] != i { to[i] = to[to[i]]; i = to[i] }
        i
    }
    for t in tris {
        let mut ends = [0; 3];
        let mut n = 0;
        for k in 0..3 {
            let (a, b) = (t[k].min(t[(k + 1) % 3]), t[k].max(t[(k + 1) % 3]));
            let (p, q) = (made[a as usize], made[b as usize]);
            if (p.z > z) != (q.z > z) && p.y.max(q.y) < BACK {
                ends[n] = *of.entry((a, b)).or_insert_with(|| { at.push((a, b, (z - p.z) / (q.z - p.z))); to.push(at.len() - 1); at.len() - 1 });
                n += 1;
            }
        }
        if n == 2 { let (a, b) = (top(&mut to, ends[0]), top(&mut to, ends[1])); to[a] = b }
    }
    let mut all = HashMap::<usize, Vec<(u32, u32, f32)>>::new();
    (0..at.len()).for_each(|i| all.entry(top(&mut to, i)).or_default().push(at[i]));
    let mut all: Vec<_> = all.into_values().collect();
    all.sort_by_key(|c| (c[0].0, c[0].1));
    let mut cuts: Vec<Cut> = all.into_iter().map(|at| cut(made, at, z)).collect();
    // A buckle, a ring or a lining lies on the strap in one piece of its own.
    let mut i = 0;
    while i < cuts.len() {
        let with = (i + 1..cuts.len()).find_map(|j| {
            let c = cut(made, [cuts[i].at.as_slice(), &cuts[j].at].concat(), z);
            (c.wide < WIDE && c.wide < cuts[i].wide + cuts[j].wide + APART).then_some((j, c))
        });
        match with { Some((j, c)) => { cuts[i] = c; cuts.remove(j); } None => i += 1 }
    }
    cuts
}

fn cut(made: &[V3], at: Vec<(u32, u32, f32)>, z: f32) -> Cut {
    let p: Vec<V3> = at.iter().map(|c| place(made, c)).collect();
    let far = |f: fn(&V3) -> f32| { let (a, b) = p.iter().map(f).fold((f32::MAX, f32::MIN), |s, v| (s.0.min(v), s.1.max(v))); (b - a, (a + b) * 0.5) };
    let (x, y) = (far(|p| p.x), far(|p| p.y));
    Cut { at, mid: V3 { x: x.1, y: y.1, z }, wide: (x.0 * x.0 + y.0 * y.0).sqrt() }
}

fn place(x: &[V3], (a, b, t): &(u32, u32, f32)) -> V3 {
    x[*a as usize] * (1.0 - t) + x[*b as usize] * *t
}

pub fn middle(x: &[V3], cut: &[(u32, u32, f32)]) -> V3 {
    let p = cut.iter().map(|c| place(x, c));
    let (lo, hi) = p.fold((V3 { x: f32::MAX, y: f32::MAX, z: f32::MAX }, V3 { x: f32::MIN, y: f32::MIN, z: f32::MIN }), |(a, b), p| {
        (V3 { x: a.x.min(p.x), y: a.y.min(p.y), z: a.z.min(p.z) }, V3 { x: b.x.max(p.x), y: b.y.max(p.y), z: b.z.max(p.z) })
    });
    (lo + hi) * 0.5
}

impl Straps {
    pub fn new(made: &[V3], tris: &[[u32; 3]], stays: impl Fn(usize) -> bool) -> Straps {
        let mut open: Vec<Vec<Cut>> = Vec::new();
        let mut done: Vec<Vec<Cut>> = Vec::new();
        for k in 0..((TO - FROM) / STEP) as usize {
            // A loose thread or a ring is none, and where two are side by side it is not clear which goes on.
            let mut now: Vec<Option<Cut>> = cuts(made, tris, FROM + k as f32 * STEP).into_iter().filter(|c| c.wide > 0.002).map(Some).collect();
            let near = |c: &Cut, o: &Cut| { let d = c.mid - o.mid; (d.x * d.x + d.y * d.y).sqrt() < ASIDE + if c.wide < WIDE && o.wide < WIDE { 0.0 } else { 0.5 * o.wide } };
            let mut next = Vec::new();
            for s in open.drain(..) {
                let last = s.last().unwrap();
                let on: Vec<usize> = (0..now.len()).filter(|i| now[*i].as_ref().is_some_and(|c| near(last, c))).collect();
                match on[..] {
                    [i] if now[i].as_ref().is_some_and(|c| c.wide < WIDE) => { let mut s = s; s.push(now[i].take().unwrap()); next.push(s) }
                    _ => done.push(s),
                }
            }
            next.extend(now.into_iter().flatten().filter(|c| c.wide < WIDE).map(|c| vec![c]));
            open = next;
        }
        done.extend(open);
        Straps(done.into_iter().filter(|s| s.len() >= LEAST).map(|s| {
            let low = s[0].mid.z;
            let points = (0..made.len()).filter(|v| !stays(*v) && made[*v].y < BACK + 0.01).filter_map(|v| {
                let p = made[v];
                let k = (p.z - low) / STEP;
                if !(0.0..(s.len() - 1) as f32).contains(&k) { return None }
                let (a, b, f) = (&s[k as usize], &s[k as usize + 1], k.fract());
                let d = p - (a.mid * (1.0 - f) + b.mid * f);
                ((d.x * d.x + d.y * d.y).sqrt() < 0.5 * a.wide.max(b.wide) + NEXT).then_some((v as u32, k))
            }).collect();
            Strap { points, cuts: s.into_iter().map(|c| c.at).collect() }
        }).collect())
    }


    pub fn pull(&self, skin: &Body, x: &mut [V3]) {
        for s in &self.0 {
            let was: Vec<V3> = s.cuts.iter().map(|c| middle(x, c)).collect();
            let n = was.len();
            // From the straight line on, so that it never stays behind something it came past.
            let mut p: Vec<V3> = (0..n).map(|k| was[0] + (was[n - 1] - was[0]) * (k as f32 / (n - 1) as f32)).collect();
            for r in 0..ROUNDS {
                for k in 1..n - 1 {
                    let q = (p[k - 1] + p[k + 1]) * 0.5;
                    p[k] = q;
                }
                if r % 4 == 0 || r + 1 == ROUNDS {
                    for q in &mut p[1..n - 1] {
                        if let Some((on, up, _)) = skin.nearest(*q, FAR) {
                            let h = (*q - on).dot(up);
                            *q += up * (h.clamp(OVER, OFF) - h);
                        }
                    }
                }
            }
            let by: Vec<V3> = p.iter().zip(&was).map(|(p, w)| { let d = *p - *w; d * (FARTHEST / d.norm().max(FARTHEST)) }).collect();
            if by.iter().any(|b| !b.is_finite()) { continue }
            for (v, k) in &s.points {
                let (i, f) = (*k as usize, k.fract());
                x[*v as usize] += by[i] * (1.0 - f) + by[i + 1] * f;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    #[test]
    fn a_strap_with_a_bend_gets_straight_and_a_wide_front_is_none() {
        let strip = |wide: f32| -> (Vec<V3>, Vec<[u32; 3]>) {
            let made = (0..42).map(|i| v3(0.1 + if i % 2 == 0 { 0.0 } else { wide }, -0.1, 0.26 + (i / 2) as f32 * 0.01)).collect();
            (made, (0..20).flat_map(|k| { let a = 2 * k; [[a, a + 1, a + 2], [a + 1, a + 3, a + 2]] }).collect())
        };
        let (made, tris) = strip(0.01);
        let straps = Straps::new(&made, &tris, |_| false);
        assert_eq!(straps.0.len(), 1);
        let mut x: Vec<V3> = made.iter().map(|p| *p + v3(0.02 * ((p.z - 0.26) * 15.0).sin(), 0.0, 0.0)).collect();
        // Skin right behind it.
        let skin = Body::new(3, &[[0, 1, 2]], &[v3(-1.0, -0.094, -1.0), v3(1.0, -0.094, -1.0), v3(0.0, -0.094, 2.0)]);
        straps.pull(&skin, &mut x);
        let mid = |k: usize| (x[2 * k].x + x[2 * k + 1].x) * 0.5;
        assert!((4..17).all(|k| (mid(k - 1) + mid(k + 1) - 2.0 * mid(k)).abs() < 5e-4), "{:?}", (0..21).map(mid).collect::<Vec<_>>());
        let (made, tris) = strip(0.12);
        assert!(Straps::new(&made, &tris, |_| false).0.is_empty());
    }
}
