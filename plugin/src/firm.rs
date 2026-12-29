//! Fabric gives a little and no more. Whatever brought the points of a garment where they are, the solver, the holds or the
//! sheet between the breasts, in the end no edge is much longer than the game has it: what is, draws the cloth around it
//! along, so that a hem stays one line instead of being torn into points.
use ogc::contact::Body;
use ogc::math::V3;
use ogc::mesh::Csr;
use rayon::prelude::*;

/// How much longer than in the game or as made an edge may be, and so much more that short ones are not held for nothing.
const GIVES: f32 = 1.2;
const SLACK: f32 = 0.001;
/// Points closer than this to where the game has them were not moved.
const MOVED: f32 = 0.0005;
const ROUNDS: usize = 24;
/// Longer than this many times what it is in the game, an edge is torn.
const TORN: f32 = 2.0;
/// Two faces side by side that are as good as flat, and folded onto each other: the cosine between the two is over and under
/// this. How many times what folded is evened out with the cloth around it, at most.
const FLAT: f32 = 0.2;
const FOLDED: f32 = -0.1;
const EVENED: usize = 12;

pub struct Firm {
    edges: Vec<([u32; 2], f32)>,
    /// The faces seen from outside.
    pub tris: Vec<[u32; 3]>,
    /// The way out of the cloth is the way its faces are wound times this.
    out: f32,
    /// Points the game moves by itself: they stay, and what is next to them doesn't go far.
    stays: Vec<bool>,
    /// Points behind the outside, whose place nobody sees.
    hidden: Vec<bool>,
    /// Faces side by side, each with all four of their points: the edge between them comes first.
    pairs: Vec<[u32; 4]>,
    /// How long the edge between them is as made.
    long: Vec<f32>,
    /// The points next to each.
    ring: Csr<u32>,
}

/// The cosine between the two faces of a pair.
fn angle(x: &[V3], p: &[u32; 4]) -> f32 {
    let [a, b, c, d] = p.map(|v| x[v as usize]);
    (b - a).cross(c - a).normalized().dot((d - a).cross(b - a).normalized())
}

/// A way without what goes in.
fn along(by: V3, n: V3) -> V3 {
    by - n * by.dot(n).min(0.0)
}

/// Whether a point was put somewhere else than its bones and the cloth below it say.
#[derive(Clone, Copy, PartialEq)]
pub enum Laid {
    No,
    /// Evenly between others.
    Even,
    /// With the front of an open garment, which may get wider for it. That is no reason for it to be folded over.
    Wide,
}

impl Firm {
    pub fn new(made: &[V3], tris: &[[u32; 3]], skin: &Body, stays: Vec<bool>) -> Firm {
        let ways: Vec<f32> = tris.par_iter().map(|t| {
            let [a, b, c] = t.map(|v| made[v as usize]);
            skin.nearest((a + b + c) / 3.0, 0.1).map_or(0.0, |n| (b - a).cross(c - a).dot(n.1))
        }).collect();
        // A face that looks at the skin is the inside of a lining or a hem.
        let out = ways.iter().sum::<f32>().signum();
        let seen: Vec<[u32; 3]> = tris.iter().zip(&ways).filter(|t| t.1 * out >= 0.0).map(|t| *t.0).collect();
        let mut edges: Vec<[u32; 2]> = tris.iter().flat_map(|t| [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]]).map(|[a, b]| [a.min(b), a.max(b)]).collect();
        edges.sort_unstable();
        edges.dedup();
        let mut sides = std::collections::BTreeMap::<[u32; 2], Vec<([u32; 2], u32)>>::new();
        for t in tris {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                sides.entry([a.min(b), a.max(b)]).or_default().push(([a, b], t[(k + 2) % 3]));
            }
        }
        let pairs: Vec<[u32; 4]> = sides.into_values().filter(|s| s.len() == 2 && s[0].0 != s[1].0).map(|s| [s[0].0[0], s[0].0[1], s[0].1, s[1].1])
            .filter(|p| angle(made, p) > FLAT).collect();
        let ring = Csr::build(made.len(), edges.iter().flat_map(|e| [(e[0], e[1]), (e[1], e[0])]));
        let long = pairs.iter().map(|p| (made[p[0] as usize] - made[p[1] as usize]).norm()).collect();
        Firm { ring, long, pairs, edges: edges.into_iter().map(|e| (e, (made[e[0] as usize] - made[e[1] as usize]).norm())).collect(), tris: seen, out, hidden: vec![false; made.len()], stays }
    }

    /// Those points do not count as torn or folded.
    pub fn hide(mut self, points: impl Iterator<Item = usize>) -> Firm {
        points.for_each(|v| self.hidden[v] = true);
        self
    }

    /// The game's shape has no folds, so where the cloth has some its points went too different ways: they go more alike.
    fn unfold(&self, own: &[V3], x: &mut [V3], n: &[V3], laid: &(impl Fn(usize) -> Laid + Sync)) {
        for round in 0..EVENED {
            let folded: Vec<&[u32; 4]> = self.pairs.par_iter().with_min_len(2048).filter(|p| !p.iter().any(|v| laid(*v as usize) == Laid::Even) && angle(x, p) < FOLDED && angle(own, p) > FLAT).collect();
            if folded.is_empty() {
                return;
            }
            // The points of the folds and the ones next to them, each toward the way of those around it.
            let mut near: Vec<u32> = folded.iter().flat_map(|p| p.iter()).flat_map(|v| self.ring.get(*v as usize).iter().chain([v])).copied().filter(|v| !self.stays(*v as usize)).collect();
            near.sort_unstable();
            near.dedup();
            let to: Vec<V3> = near.iter().map(|v| {
                let (v, ring) = (*v as usize, self.ring.get(*v as usize));
                let way = ring.iter().fold(V3::ZERO, |a, &o| a + x[o as usize] - own[o as usize]) * (1.0 / ring.len() as f32);
                let by = (own[v] - x[v] + way) * 0.7;
                x[v] + if round < EVENED / 2 { along(by, n[v]) } else { by }
            }).collect();
            near.iter().zip(to).for_each(|(v, to)| x[*v as usize] = to);
        }
    }

    /// Points that went from `was` to `x` one by one may have folded the cloth over or torn it: there they go back, as far as it
    /// takes. `own`: where the game has them.
    pub fn flat_again(&self, own: &[V3], was: &[V3], x: &mut [V3]) {
        let torn = |x: &[V3], p: &[u32; 4], made: f32| {
            let [a, b] = [p[0], p[1]].map(|v| v as usize);
            (x[a] - x[b]).norm() > TORN * (own[a] - own[b]).norm().max(made) + 2.0 * SLACK
        };
        for round in 0..EVENED {
            let folded: Vec<&[u32; 4]> = self.pairs.par_iter().zip(&self.long).with_min_len(2048).filter(|(p, _)| p.iter().any(|v| x[*v as usize] != was[*v as usize]))
                .filter(|(p, made)| angle(x, p) < FOLDED && angle(was, p) >= FOLDED || torn(x, p, **made) && !torn(was, p, **made)).map(|p| p.0).collect();
            if folded.is_empty() {
                return;
            }
            let mut near: Vec<u32> = folded.iter().flat_map(|p| p.iter()).flat_map(|v| self.ring.get(*v as usize).iter().chain([v])).copied().collect();
            near.sort_unstable();
            near.dedup();
            let share = if round < EVENED / 2 { 0.5 } else { 0.0 };
            near.iter().map(|v| *v as usize).for_each(|v| x[v] = was[v] + (x[v] - was[v]) * share);
        }
    }

    /// How much of it is torn or folded over against the shape the game gives it, in cm2. `laid`: see
    /// `keep`, that is no harm done.
    pub fn spoilt(&self, own: &[V3], x: &[V3], laid: impl Fn(usize) -> bool) -> f32 {
        let area = |a: usize, b: usize, c: u32| (x[b] - x[a]).cross(x[c as usize] - x[a]).norm() * 0.5e4;
        self.pairs.iter().zip(&self.long).filter(|(p, _)| !p.iter().any(|v| self.hidden[*v as usize] || laid(*v as usize))).map(|(p, made)| {
            let [a, b] = [p[0], p[1]].map(|v| v as usize);
            let (len, was) = ((x[a] - x[b]).norm(), (own[a] - own[b]).norm().max(*made));
            if len > TORN * was + 2.0 * SLACK || angle(x, p) < FOLDED && angle(own, p) > FLAT { area(a, b, p[2]).min(area(a, b, p[3])) } else { 0.0 }
        }).sum()
    }

    /// Puts back what the game moves by itself.
    pub fn leave(&self, own: &[V3], x: &mut [V3]) {
        self.stays.iter().enumerate().filter(|s| *s.1).for_each(|(v, _)| x[v] = own[v]);
    }

    /// The points the game moves by itself.
    pub fn stay_put(&self) -> impl Iterator<Item = usize> + '_ {
        self.stays.iter().enumerate().filter(|s| *s.1).map(|s| s.0)
    }

    /// Its points.
    pub fn points(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.ring.start.len() - 1).filter(|v| !self.ring.get(*v).is_empty())
    }

    pub fn stays(&self, v: usize) -> bool {
        self.stays.get(v).copied().unwrap_or(false)
    }

    /// `own`: where the game has the points. `laid`: those that were laid out evenly between others: what hangs on them may be
    /// as long as it is, or a small top would be drawn in between the breasts again and into points at its hems.
    pub fn keep(&self, own: &[V3], x: &mut [V3], laid: impl Fn(usize) -> Laid + Sync) {
        self.leave(own, x);
        if self.edges.par_iter().with_min_len(2048).all(|(e, _)| e.iter().all(|v| (x[*v as usize] - own[*v as usize]).norm2() <= MOVED * MOVED)) {
            return;
        }
        // Never further in than it is: there is skin.
        let mut n = vec![V3::ZERO; x.len()];
        for t in &self.tris {
            let [a, b, c] = t.map(|v| x[v as usize]);
            let f = (b - a).cross(c - a) * self.out;
            t.iter().for_each(|v| n[*v as usize] = n[*v as usize] + f);
        }
        n.iter_mut().for_each(|n| *n = n.normalized());
        self.unfold(own, x, &n, &laid);
        let moved = |v: u32| (x[v as usize] - own[v as usize]).norm2() > MOVED * MOVED;
        let edges: Vec<([usize; 2], f32)> = self.edges.par_iter().with_min_len(2048).filter(|(e, _)| moved(e[0]) || moved(e[1])).map(|(e, made)| {
            let e = e.map(|v| v as usize);
            let most = GIVES * made.max((own[e[0]] - own[e[1]]).norm()) + SLACK;
            (e, if laid(e[0]) != Laid::No || laid(e[1]) != Laid::No { most.max((x[e[0]] - x[e[1]]).norm()) } else { most })
        }).collect();
        if !edges.iter().any(|(e, most)| (x[e[0]] - x[e[1]]).norm2() > most * most) {
            return;
        }
        for round in 0..ROUNDS {
            let mut any = false;
            // What can't be had along the skin alone may stay stretched. Only what would be torn is worth a little skin.
            let late = round >= ROUNDS * 2 / 3;
            let more = if late { TORN * 0.9 / GIVES } else { 1.0 };
            let mut one = |([a, b], most): &([usize; 2], f32)| {
                let d = x[*b] - x[*a];
                let (len, most) = (d.norm(), most * more);
                if len > most {
                    any = true;
                    let ([a_stays, b_stays], by) = ([self.stays(*a), self.stays(*b)], d * ((len - most) / len));
                    let by = if a_stays || b_stays { by } else { by * 0.5 };
                    let along = |by: V3, n: V3| if late { by } else { along(by, n) };
                    if !a_stays { x[*a] = x[*a] + along(by, n[*a]) }
                    if !b_stays { x[*b] = x[*b] + along(-by, n[*b]) }
                }
            };
            if round % 2 == 0 { edges.iter().for_each(&mut one) } else { edges.iter().rev().for_each(&mut one) }
            if !any && late {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    /// 11 by 11 points a cm apart, over a skin that is 1 cm below.
    fn cloth(stays: Vec<bool>) -> (Vec<V3>, Firm) {
        let at = |z: f32| (0..121).map(|i| v3((i % 11) as f32 * 0.01, (i / 11) as f32 * 0.01, z)).collect::<Vec<_>>();
        let tris: Vec<[u32; 3]> = (0..100).flat_map(|i| { let a = i / 10 * 11 + i % 10; [[a, a + 1, a + 11], [a + 1, a + 12, a + 11]] }).collect();
        let made = at(0.01);
        let firm = Firm::new(&made, &tris, &Body::new(121, &tris, &at(0.0)), stays);
        (made, firm)
    }

    #[test]
    fn a_point_pulled_out_of_a_hem_takes_the_cloth_along() {
        let (made, firm) = cloth(Vec::new());
        let mut x = made.clone();
        x[5] = x[5] + v3(0.0, -0.05, 0.0);
        let before = firm.spoilt(&made, &x, |_| false);
        firm.keep(&made, &mut x, |_| Laid::No);
        assert!(firm.spoilt(&made, &x, |_| false) < 0.3 * before, "{before} {}", firm.spoilt(&made, &x, |_| false));
        assert!(x[5].y < -0.005 && x[4].y < -0.002, "{:?} {:?}", x[5], x[4]);
    }

    #[test]
    fn what_folded_over_is_laid_flat_and_what_the_game_moves_stays() {
        let stays: Vec<bool> = (0..121).map(|v| v == 60 || v < 11).collect();
        let (made, firm) = cloth(stays);
        let mut x = made.clone();
        (11..22).chain([60]).for_each(|v| x[v] = x[v] + v3(0.0, 0.025, 0.002));
        assert!(firm.spoilt(&made, &x, |_| false) > 1.0);
        firm.keep(&made, &mut x, |_| Laid::No);
        assert!(firm.spoilt(&made, &x, |_| false) < 0.5, "{}", firm.spoilt(&made, &x, |_| false));
        assert!((0..11).chain([60]).all(|v| x[v] == made[v]));
    }

    #[test]
    fn points_that_fold_or_tear_the_cloth_go_back_and_others_do_not() {
        let (made, firm) = cloth(Vec::new());
        let gone = |by: V3, of: std::ops::Range<usize>| { let mut x = made.clone(); of.for_each(|v| x[v] = x[v] + by); let was = x.clone(); firm.flat_again(&made, &made, &mut x); (was, x) };
        for by in [v3(0.0, 0.025, 0.002), v3(0.0, 0.0, 0.05)] {
            let (was, x) = gone(by, 11..22);
            assert!(firm.spoilt(&made, &was, |_| false) > 1.0 && firm.spoilt(&made, &x, |_| false) < 0.1, "{} {}", firm.spoilt(&made, &was, |_| false), firm.spoilt(&made, &x, |_| false));
        }
        let (was, x) = gone(v3(0.0, 0.0, 0.002), 11..22);
        assert_eq!(was, x);
    }

    #[test]
    fn cloth_that_moves_as_one_is_left_alone() {
        let (made, firm) = cloth(Vec::new());
        let gone: Vec<V3> = made.iter().map(|p| *p + v3(0.0, 0.0, 0.05)).collect();
        let mut x = gone.clone();
        firm.keep(&made, &mut x, |_| Laid::No);
        assert_eq!(x, gone);
    }
}
