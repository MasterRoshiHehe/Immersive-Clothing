//! Between two answers of the solver the bones move on, and layers that hang on other bones do not move on together: the front
//! of a jacket swings with the chest, a knotted top hardly does. The rider keeps, for every new pose, each layer as far off
//! the one below it as the last answer had it. It only moves points along the way out, and is cheap enough for every frame.
use ogc::contact::{Body, Cloth};
use ogc::math::V3;
use rayon::prelude::*;

use crate::bones::{Aff, Trs};
use crate::scene::{Bone, Hang, bend, place};

/// Two places of two layers further apart than this do not know of each other.
const NEAR: f32 = 0.025;
/// A gap wider than this may close down to it.
const KEEP: f32 = 0.012;
/// Farthest one hold moves a point.
const MOST: f32 = 0.05;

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
        for h in held.holds.iter().flatten() {
            let [a, b, c] = h.low.0.map(|v| x[v as usize]);
            let n = (b - a).cross(c - a).normalized();
            let need = (h.gap - (at(&x, h.up) - at(&x, h.low)).dot(n)).min(MOST);
            if need > 0.0 {
                let all: f32 = h.up.1.iter().map(|w| w * w).sum();
                for (v, w) in h.up.0.into_iter().zip(h.up.1).filter(|h| h.1 > 0.0) {
                    x[v as usize] += n * (need * w / all);
                }
            }
        }
        x.par_iter().zip(&own).zip(&hang).zip(&held.moved).with_min_len(1024).map(|(((x, o), a), by)| {
            let d = *x - *o;
            if d == V3::ZERO { *by } else { a.undo_way(d).filter(|d| d.is_finite() && d.norm() < 0.1).map_or(*by, |d| *by + d) }
        }).collect()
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
}
