//! Between two answers of the solver the bones move on, and layers that hang on other bones do not move on together: the front
//! of a jacket swings with the chest, a knotted top hardly does. The rider keeps, for every new pose, each layer as far off
//! the one below it as the last answer had it. It only moves points along the way out, and is cheap enough for every frame.
use std::collections::VecDeque;
use std::sync::Arc;

use ogc::contact::{Body, Cloth};
use ogc::math::V3;
use ogc::mesh::Csr;
use rayon::prelude::*;

use crate::bones::{Aff, Trs};
use crate::scene::{Bone, Hang, bend, place};

/// Two places of two layers further apart than this do not know of each other.
const NEAR: f32 = 0.025;
/// A gap wider than this may close down to it.
const KEEP: f32 = 0.012;
/// What evening out may leave of it.
const LEAST: f32 = 0.004;
/// Farthest one hold moves a point.
const MOST: f32 = 0.05;
/// Seconds in which most of the way from one answer to the next is gone.
const FADE: f32 = 0.15;
/// How many times the way each point was pushed is evened out with those next to it.
const EVEN: usize = 2;
/// Every so many points of the chest are watched for trembling.
const WATCHED: usize = 8;

/// A place on a layer (corners and shares) that is to stay `gap` over a place on the one below.
#[derive(Clone, Copy)]
struct Hold {
    up: ([u32; 3], [f32; 3]),
    low: ([u32; 3], [f32; 3]),
    gap: f32,
}

/// What does not change while an outfit is worn.
pub struct Rig {
    pub bones: Vec<Bone>,
    pub skin_made: Vec<V3>,
    pub skin_hang: Hang,
    pub made: Vec<V3>,
    pub hang: Hang,
    /// The points next to each point of the clothes.
    pub ring: Csr<u32>,
    /// Where each layer's points begin, and the end of the last one's.
    pub from: Vec<usize>,
}

/// An answer, and what holds in it.
#[derive(Clone, Default)]
pub struct Held {
    pub moved: Vec<V3>,
    /// By layer; the skin's points come after those of the clothes.
    holds: Vec<Vec<Hold>>,
}

/// Each garment by itself, to look for what lies under or over a point.
pub struct Sheets(Vec<(Body, Vec<u32>)>);

impl Sheets {
    pub fn new(cloth: &Cloth, x: &[V3]) -> Sheets {
        let layers = cloth.layer.iter().copied().max().map_or(0, |l| l as usize + 1);
        Sheets((0..layers).map(|l| {
            let tris: Vec<[u32; 3]> = cloth.mesh.tris.iter().zip(&cloth.flip).filter(|t| cloth.layer[t.0[0] as usize] as usize == l)
                .map(|(t, f)| if *f < 0.0 { [t[0], t[2], t[1]] } else { *t }).collect();
            let points = (0..x.len() as u32).filter(|&v| cloth.layer[v as usize] as usize == l && cloth.body_r[v as usize] > 0.0 && !cloth.mesh.v_tris.get(v as usize).is_empty()).collect();
            (Body::new(x.len(), &tris, x), points)
        }).collect())
    }

    /// What holds in the clothes at `x` over `skin`.
    fn holds(&mut self, x: &[V3], skin: &Body) -> Vec<Vec<Hold>> {
        self.0.par_iter_mut().for_each(|s| s.0.set(x));
        let from = x.len() as u32;
        (0..self.0.len()).map(|l| {
            let (up, mine) = &self.0[l];
            let mut all: Vec<Hold> = Vec::new();
            let mut under: Vec<(&Body, u32)> = vec![(skin, from)];
            under.extend(self.0[..l].iter().map(|s| (&s.0, 0)));
            for (low, by) in under {
                // Points over faces.
                all.par_extend(mine.par_iter().with_min_len(64).filter_map(|&v| {
                    let (t, w) = low.on(x[v as usize], NEAR)?;
                    hold(x, up.vert_n[v as usize], ([v; 3], [1.0, 0.0, 0.0]), low, (t, w), by)
                }));
            }
            // Faces over points of the garments below.
            for (low, points) in &self.0[..l] {
                all.par_extend(points.par_iter().with_min_len(64).filter_map(|&v| {
                    let (t, w) = up.on(x[v as usize], NEAR)?;
                    let n = (up.vert_n[t[0] as usize] * w[0] + up.vert_n[t[1] as usize] * w[1] + up.vert_n[t[2] as usize] * w[2]).normalized();
                    hold(x, n, (t, w), low, corner(low, v)?, 0)
                }));
            }
            all
        }).collect()
    }
}

/// A point as a place on one of its faces.
fn corner(b: &Body, v: u32) -> Option<([u32; 3], [f32; 3])> {
    let c = b.mesh.tris[*b.mesh.v_tris.get(v as usize).first()? as usize];
    Some((c, c.map(|w| (w == v) as u8 as f32)))
}

fn at(x: &[V3], (t, w): ([u32; 3], [f32; 3])) -> V3 {
    x[t[0] as usize] * w[0] + x[t[1] as usize] * w[1] + x[t[2] as usize] * w[2]
}

fn hold(x: &[V3], n: V3, up: ([u32; 3], [f32; 3]), low: &Body, (t, w): ([u32; 3], [f32; 3]), by: u32) -> Option<Hold> {
    let [a, b, c] = t.map(|v| low.pos[v as usize]);
    let out = (b - a).cross(c - a).normalized();
    let gap = (at(x, up) - at(&low.pos, (t, w))).dot(out);
    // Sheets that look another way are other parts of the body.
    (n.dot(out) > 0.4 && gap > -0.005).then(|| Hold { up, low: (t.map(|v| v + by), w), gap: gap.min(KEEP) })
}

/// Moves what is less far off the layer below than it held, or than `most`, out again.
fn push(holds: &[Hold], most: f32, x: &mut [V3]) {
    for h in holds {
        let [a, b, c] = h.low.0.map(|v| x[v as usize]);
        let n = (b - a).cross(c - a).normalized();
        let need = (h.gap.min(most) - (at(x, h.up) - at(x, h.low)).dot(n)).min(MOST);
        if need > 0.0 {
            let all: f32 = h.up.1.iter().map(|w| w * w).sum();
            for (v, w) in h.up.0.into_iter().zip(h.up.1).filter(|h| h.1 > 0.0) {
                x[v as usize] += n * (need * w / all);
            }
        }
    }
}

/// Takes answers along from frame to frame. The solver's next answer is never quite the last one: the clothes go over to it
/// little by little, or they would tremble with every update.
#[derive(Default)]
pub struct Rider {
    last: Option<Arc<Held>>,
    /// What is left of the way from the shape shown before the last change of answers.
    fade: Vec<V3>,
}

impl Rider {
    /// `dt`: seconds since the last frame.
    pub fn ride(&mut self, rig: &Rig, held: &Arc<Held>, pose: &[Trs], dt: f32) -> Vec<V3> {
        let mut out = rig.ride(held, pose);
        let keep = (-dt / FADE).exp();
        self.fade.par_iter_mut().with_min_len(1024).for_each(|f| *f = *f * keep);
        match &self.last {
            Some(old) if Arc::ptr_eq(old, held) => {}
            Some(old) => {
                let before = rig.ride(old, pose);
                self.fade.par_iter_mut().zip(&before).zip(&out).with_min_len(1024).for_each(|((f, b), o)| *f = *f + *b - *o);
            }
            None => self.fade = vec![V3::ZERO; out.len()],
        }
        self.last = Some(held.clone());
        out.par_iter_mut().zip(&self.fade).with_min_len(1024).for_each(|(o, f)| *o = *o + *f);
        out
    }
}

/// How much the front of the clothes trembles: how far its points are, in each frame, from the smooth way through the two
/// frames before and the two after. Once as the bones alone have them, once as sent.
#[derive(Default)]
pub struct Trembling {
    seen: VecDeque<[Vec<V3>; 2]>,
    sum: [f64; 2],
    frames: u32,
}

impl Trembling {
    pub fn look(&mut self, rig: &Rig, moved: &[V3], pose: &[Trs]) {
        let points: Vec<usize> = (0..rig.made.len()).filter(|&v| { let p = rig.made[v]; p.y < -0.06 && p.x.abs() < 0.2 && (0.12..0.36).contains(&p.z) }).step_by(WATCHED).collect();
        let hang = bend(&rig.mats(pose), &points.iter().map(|&v| rig.hang[v]).collect::<Hang>());
        self.seen.push_front([false, true].map(|sent| points.iter().zip(&hang).map(|(&v, a)| a.point(if sent { rig.made[v] + moved[v] } else { rig.made[v] })).collect()));
        self.seen.truncate(5);
        if self.seen.len() < 5 || points.is_empty() {
            return;
        }
        for (k, sum) in self.sum.iter_mut().enumerate() {
            let x = |i: usize| &self.seen[i][k];
            let mut off: Vec<f32> = (0..points.len()).map(|v| (x(2)[v] - ((x(1)[v] + x(3)[v]) * 4.0 - x(0)[v] - x(4)[v]) * (1.0 / 6.0)).norm() * 1e3).collect();
            off.sort_by(f32::total_cmp);
            *sum += f64::from(off[off.len() * 9 / 10]);
        }
        self.frames += 1;
    }

    /// In mm, of the worst tenth of the points, since the last `forget`: the bones alone, and as sent.
    pub fn so_far(&self) -> [f32; 2] {
        self.sum.map(|s| (s / f64::from(self.frames.max(1))) as f32)
    }

    pub fn forget(&mut self) {
        (self.sum, self.frames) = Default::default();
    }
}

impl Rig {
    fn mats(&self, pose: &[Trs]) -> Vec<Aff> {
        pose.iter().zip(&self.bones).map(|(t, b)| t.matrix().after(&b.undo)).collect()
    }

    /// The answer `held` taken along to another pose, in the space of the shape as made.
    pub fn ride(&self, held: &Held, pose: &[Trs]) -> Vec<V3> {
        let m = self.mats(pose);
        let hang = bend(&m, &self.hang);
        let mut x: Vec<V3> = hang.par_iter().zip(&self.made).zip(&held.moved).with_min_len(1024).map(|((a, p), by)| a.point(*p + *by)).collect();
        let own = x.clone();
        x.extend(place(&bend(&m, &self.skin_hang), &self.skin_made));
        // From the skin outwards, so that what one layer gives way the next one gets to feel.
        for (l, holds) in held.holds.iter().enumerate() {
            push(holds, KEEP, &mut x);
            self.even_out(self.from[l]..self.from[l + 1], &own, &mut x);
            push(holds, LEAST, &mut x);
        }
        x.par_iter().zip(&own).zip(&hang).zip(&held.moved).with_min_len(1024).map(|(((x, o), a), by)| {
            let d = *x - *o;
            if d == V3::ZERO { *by } else { a.undo_way(d).filter(|d| d.is_finite() && d.norm() < 0.1).map_or(*by, |d| *by + d) }
        }).collect()
    }

    /// The holds push single points. Evened out with those around it, a garment gives way as a whole and not in dents.
    fn even_out(&self, points: std::ops::Range<usize>, own: &[V3], x: &mut [V3]) {
        let from = points.start;
        let mut by: Vec<V3> = points.clone().map(|v| x[v] - own[v]).collect();
        if by.iter().all(|b| *b == V3::ZERO) {
            return;
        }
        for _ in 0..EVEN {
            by = points.clone().into_par_iter().with_min_len(1024).map(|v| {
                let near = self.ring.get(v);
                near.iter().fold(by[v - from], |a, &o| a + by[o as usize - from]) * (1.0 / (near.len() + 1) as f32)
            }).collect();
        }
        points.for_each(|v| x[v] = own[v] + by[v - from]);
    }

    /// `moved` as an answer for `pose`.
    pub fn held(&self, sheets: &mut Sheets, moved: Vec<V3>, pose: &[Trs], skin: &Body) -> Held {
        let hang = bend(&self.mats(pose), &self.hang);
        let x: Vec<V3> = hang.iter().zip(&self.made).zip(&moved).map(|((a, p), by)| a.point(*p + *by)).collect();
        Held { holds: sheets.holds(&x, skin), moved }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bones::Trs;
    use ogc::math::v3;
    use ogc::mesh::Mesh;

    /// Flat sheets of 6 by 6 points a cm apart, one over the other, each on a bone of its own.
    fn sheet(z: f32) -> Vec<V3> {
        (0..36).map(|i| v3((i % 6) as f32 * 0.01, (i / 6) as f32 * 0.01, z)).collect()
    }

    fn faces(from: u32) -> Vec<[u32; 3]> {
        (0..25).flat_map(|i| { let a = from + i / 5 * 6 + i % 5; [[a, a + 1, a + 6], [a + 1, a + 7, a + 6]] }).collect()
    }

    fn at(z: f32) -> Trs {
        Trs { q: [0.0, 0.0, 0.0, 1.0], t: v3(0.0, 0.0, z), s: v3(1.0, 1.0, 1.0) }
    }

    #[test]
    fn an_outer_layer_that_sinks_is_held_off_and_one_that_rises_is_left_alone() {
        let made = [sheet(0.01), sheet(0.02)].concat();
        let tris = [faces(0), faces(36)].concat();
        let layer = (0..72).map(|v| (v >= 36) as u8).collect();
        let mut cloth = Cloth::new(Mesh::new(72, &tris), made.clone(), layer, vec![1.0; tris.len()]);
        cloth.body_r = vec![0.002; 72];
        let skin = Body::new(36, &faces(0), &sheet(0.0));
        let on = |b: u16| [(b, 1.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0)];
        let rig = Rig {
            bones: (0..3).map(|_| Bone { undo: at(0.0).matrix(), made: at(0.0) }).collect(),
            skin_made: sheet(0.0), skin_hang: vec![on(0); 36], made: made.clone(), hang: (0..72).map(|v| on(1 + (v >= 36) as u16)).collect(),
            ring: cloth.mesh.v_nbr.clone(), from: vec![0, 36, 72],
        };
        let held = rig.held(&mut Sheets::new(&cloth, &made), vec![V3::ZERO; 72], &[at(0.0), at(0.0), at(0.0)], &skin);
        let off = |pose: [f32; 3]| {
            let moved = rig.ride(&held, &pose.map(at));
            (0..36).map(|v| (moved[v].z + pose[1], moved[v + 36].z + pose[2])).collect::<Vec<_>>()
        };
        assert!(off([0.0; 3]).iter().all(|o| o.0.abs() < 1e-5 && o.1.abs() < 1e-5));
        // The jacket sinks 25 mm: it stays over the top, which stays.
        assert!(off([0.0, 0.0, -0.025]).iter().all(|o| o.0.abs() < 1e-5 && o.1.abs() < 1e-3));
        // It rises: it goes where its bone takes it.
        assert!(off([0.0, 0.0, 0.02]).iter().all(|o| (o.1 - 0.02).abs() < 1e-5));
        // The skin rises: both give way.
        assert!(off([0.02, 0.0, 0.0]).iter().all(|o| (o.0 - 0.02).abs() < 1e-3 && (o.1 - 0.02).abs() < 1e-3));
    }

    #[test]
    fn another_answer_is_gone_over_to_little_by_little() {
        let made = sheet(0.01);
        let cloth = Cloth::new(Mesh::new(36, &faces(0)), made.clone(), vec![0; 36], vec![1.0; 50]);
        let on = |b: u16| [(b, 1.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0)];
        let rig = Rig {
            bones: vec![Bone { undo: at(0.0).matrix(), made: at(0.0) }],
            skin_made: sheet(0.0), skin_hang: vec![on(0); 36], made, hang: vec![on(0); 36], ring: cloth.mesh.v_nbr.clone(), from: vec![0, 36],
        };
        let answer = |by: f32| Arc::new(Held { moved: vec![v3(0.0, 0.0, by); 36], holds: vec![vec![]] });
        let (one, two, mut rider) = (answer(0.0), answer(0.01), Rider::default());
        let mut go = |a: &Arc<Held>| rider.ride(&rig, a, &[at(0.0)], 0.033)[7].z;
        assert_eq!(go(&one), 0.0);
        // Nothing jumps in the frame that brings the new answer, and it gets there.
        let mut last = go(&two);
        assert!(last < 1e-6);
        for _ in 0..40 {
            let now = go(&two);
            assert!(now >= last && now - last < 0.0025);
            last = now;
        }
        assert!((last - 0.01).abs() < 1e-4);
    }
}
