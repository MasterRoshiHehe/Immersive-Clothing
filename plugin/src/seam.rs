//! Seen from close by, her body is two skins, one from the waist up and one from the waist down. Each has some extra faces that
//! go on past the seam, on the very places of the other one, and they carry a mark of their own. The game does not draw those
//! of the lower skin, but those of the upper one it does: two sheets in one place flicker, and as they do not take on colour
//! alike, a light patch shows on her hip over a bikini. Without its extra faces the upper skin ends where the lower one begins,
//! on the same points, so these are left out.
//!
//! Only where the lower skin is there: what the game leaves out of it under clothes is known, and there the upper one stays.
//! And only while her hips are bare: under trousers or a skirt nobody sees it.
use std::collections::HashMap;

use ogc::contact::Body;
use ogc::math::V3;

use crate::lid::{Words, as_made, words};
use crate::garment::{Geometry, Regions};
use crate::wear::{Near, Shape, Worn, faces};

/// A point this close to the lower skin is on it, and so is the middle of a face, between points that are.
const ON: f32 = 0.0005;
const FACE_ON: f32 = 0.004;
/// Where the two overlap, as made.
const LOW: f32 = -0.15;
const HIGH: f32 = 0.06;
const ASIDE: f32 = 0.25;
/// The stream with the region of each point: its number and one more, and after them the mark of the extra faces.
const REGION: u8 = 26;
const EXTRA: u8 = 10;
/// The outer side of her hips below that, and how close cloth on it is.
const HIPS: std::ops::Range<f32> = -0.22..-0.10;
const OUTER: f32 = 0.11;
const CLOSE: f32 = 0.04;
const COVERED: f32 = 0.35;
/// What reaches lower than this most of the way round is a skirt or trousers. Of 24 parts of the way.
const SKIRT: f32 = -0.19;
const ROUND: usize = 18;

/// The lower skin and its rim, the seam.
struct Lower { skin: Body, rim: Vec<(V3, V3)> }

impl Lower {
    fn new(made: &[V3], tris: &[[u32; 3]]) -> Lower {
        // Points of the same place are one, whatever their pictures.
        let key = |v: u32| { let p = made[v as usize]; [p.x, p.y, p.z].map(|c| (c * 2e4).round() as i32) };
        let mut sides = HashMap::<[[i32; 3]; 2], (usize, u32, u32)>::new();
        for t in tris {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let mut k = [key(a), key(b)];
                k.sort();
                sides.entry(k).or_insert((0, a, b)).0 += 1;
            }
        }
        let rim = sides.values().filter(|s| s.0 == 1).map(|s| (made[s.1 as usize], made[s.2 as usize])).filter(|s| s.0.z > LOW).collect();
        Lower { skin: Body::new(made.len(), tris, made), rim }
    }

    fn at(&self, p: V3, most: f32) -> Option<V3> {
        self.skin.nearest(p, most).map(|n| n.0).filter(|q| (*q - p).norm() < most)
    }

    fn on_rim(&self, q: V3) -> bool {
        self.rim.iter().any(|(a, b)| {
            let way = *b - *a;
            let u = ((q - *a).dot(way) / way.norm2().max(1e-12)).clamp(0.0, 1.0);
            (*a + way * u - q).norm() < ON
        })
    }
}

/// Which faces of the upper skin lie on the lower one.
fn twice(made: &[V3], tris: &[[u32; 3]], lower: &Lower) -> Vec<bool> {
    let on: Vec<bool> = made.iter().map(|p| p.x.abs() < ASIDE && (LOW..HIGH).contains(&p.z) && lower.at(*p, ON).is_some()).collect();
    tris.iter().map(|t| {
        let t = t.map(|v| v as usize);
        // Three points of the seam can also be a face above it, which the lower skin does not have: its middle is nearest to the rim.
        t.iter().all(|v| on[*v]) && lower.at((made[t[0]] + made[t[1]] + made[t[2]]) / 3.0, FACE_ON).is_some_and(|q| !lower.on_rim(q))
    }).collect()
}

/// The region of each point, `None` for one of an extra face.
fn regions(g: &Geometry) -> Option<Vec<Option<u8>>> {
    let (b, size) = crate::wear::stream(g, &crate::mem::bytes(g.points, g.points_len)?, REGION)?;
    (size == 4).then(|| b.chunks_exact(4).map(|v| (v[1] != EXTRA && v[0] > 0).then(|| v[0] - 1)).collect())
}

/// The faces of the lower skin that are drawn.
fn drawn(tris: &[[u32; 3]], regions: &[Option<u8>], out: &Regions) -> Vec<[u32; 3]> {
    let there = |v: u32| regions[v as usize].is_some_and(|r| out[usize::from(r / 64)] >> (r % 64) & 1 == 0);
    tris.iter().filter(|t| t.iter().all(|v| there(*v))).copied().collect()
}

/// How much of the outer side of her hips cloth lies on, and how much of the way round it hangs below them.
fn covered<'a>(lower: &Near, worn: impl Iterator<Item = (&'a [V3], &'a [[u32; 3]])>) -> (f32, usize) {
    let hips: Vec<V3> = lower.made.iter().filter(|p| p.x.abs() > OUTER && HIPS.contains(&p.z)).copied().collect();
    let (mut on, mut round) = (vec![false; hips.len()], [false; 24]);
    for (made, tris) in worn {
        if !made.iter().any(|p| p.z < HIPS.end && p.z > -0.6) { continue }
        let b = Body::new(made.len(), tris, made);
        on.iter_mut().zip(&hips).for_each(|(o, p)| *o = *o || b.nearest(*p, CLOSE).is_some());
        for p in made.iter().filter(|p| p.z < SKIRT && p.z > -0.6) { round[((p.x.atan2(-p.y) / std::f32::consts::TAU + 0.5) * 24.0) as usize % 24] = true }
    }
    (on.iter().filter(|o| **o).count() as f32 / on.len().max(1) as f32, round.iter().filter(|r| **r).count())
}

/// The faces to leave out, and what there is to say. `out`: the regions of the lower skin that the game leaves out.
pub fn all(worn: &Worn, out: Option<Regions>) -> (Vec<(Geometry, Words)>, Option<String>) {
    let find = |of: fn(&Shape) -> bool| worn.skin.iter().chain(&worn.body).find(|s| of(s)).and_then(|s| Some((s, s.near.as_ref()?)));
    let (Some((upper, near)), Some((lower, low))) = (find(|s| s.trunk), find(|s| s.lower)) else { return (Vec::new(), None) };
    let as_is = |why: &str| (Vec::new(), Some(format!("her two skins at the hip are left as they are, {why}")));
    let Some(out) = out else { return as_is("what the game leaves out of the lower one is not known") };
    let clothes = worn.skin.iter().chain(&worn.cloth).filter(|s| !s.trunk && !s.hers).map(|s| (&s.made[..], &s.tris[..])).chain(worn.others.iter().map(|o| (&o.0[..], &o.1[..])));
    let (share, round) = covered(low, clothes);
    let gone: Vec<String> = (0..256usize).filter(|r| out[r / 64] >> (r % 64) & 1 == 1).map(|r| r.to_string()).collect();
    let state = format!("{:.0}% of her hips covered, {round} of 24 parts of the way round, the game leaves out regions [{}] of the lower one", share * 100.0, gone.join(" "));
    if share > COVERED || round >= ROUND { return as_is(&state) }
    let marks = low.parts.clone().map(|i| regions(&lower.parts.get(i)?.at)).collect::<Option<Vec<_>>>().map(|m| m.concat());
    let Some(marks) = marks.filter(|m| m.len() == low.made.len()) else { return as_is("its regions are not understood") };
    let lower = Lower::new(&low.made, &drawn(&low.tris, &marks, &out));
    let (mut n, mut extra) = (0, 0);
    let words: Vec<_> = near.parts.clone().filter_map(|i| {
        let (p, made) = (upper.parts.get(i)?, upper.places.get(i)?);
        let (b, marks) = (as_made(p.at.meshlets, crate::mem::bytes(p.at.meshlets, p.at.meshlets_len)?), regions(&p.at)?);
        let tris = faces(&b, made.len())?;
        let mine: Vec<bool> = tris.iter().map(|t| t.iter().all(|v| marks[*v as usize].is_none())).collect();
        let hide: Vec<bool> = twice(made, &tris, &lower).into_iter().zip(&mine).map(|(t, m)| t && *m).collect();
        let w = words(&b, &hide)?;
        extra += mine.iter().filter(|m| **m).count();
        n += w.len();
        (!w.is_empty()).then(|| (p.at.clone(), w))
    }).collect();
    (words, Some(format!("{n} of {extra} extra faces of her upper skin lie on the lower one and are not drawn, {state}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    /// A tube round her from `low` to `high`, 36 points a row, a row every 2 cm. `turn` splits its squares the other way.
    fn tube(low: i32, high: i32, r: f32, turn: bool) -> (Vec<V3>, Vec<[u32; 3]>) {
        let made = (low..=high).flat_map(|z| (0..36).map(move |i| { let a = (i as f32 * 10.0).to_radians(); v3(r * a.sin(), -r * a.cos(), z as f32 * 0.02) })).collect();
        let at = |i: i32, z: i32| ((z - low) * 36 + i % 36) as u32;
        let tris = (low..high).flat_map(|z| (0..36).flat_map(move |i| {
            let [a, b, c, d] = [at(i, z), at(i + 1, z), at(i, z + 1), at(i + 1, z + 1)];
            if turn { [[a, b, d], [a, d, c]] } else { [[a, b, c], [b, d, c]] }
        })).collect();
        (made, tris)
    }

    #[test]
    fn what_lies_on_the_lower_skin_goes_and_nothing_above_the_seam() {
        let (lower, upper) = (tube(-30, 1, 0.15, false), tube(-4, 10, 0.15, true));
        let out = twice(&upper.0, &upper.1, &Lower::new(&lower.0, &lower.1));
        for (t, o) in upper.1.iter().zip(&out) {
            let top = t.iter().map(|v| upper.0[*v as usize].z).fold(f32::MIN, f32::max);
            assert_eq!(*o, top < 0.021, "{top}");
        }
        assert_eq!(out.iter().filter(|o| **o).count(), 5 * 72);
        // The same skin a little further in or out is another thing.
        let other = tube(-4, 10, 0.152, true);
        assert!(!twice(&other.0, &other.1, &Lower::new(&lower.0, &lower.1)).contains(&true));
    }

    #[test]
    fn only_what_the_game_draws_of_the_lower_skin_counts() {
        let (lower, upper) = (tube(-30, 1, 0.15, false), tube(-4, 10, 0.15, true));
        // The upper two rows of points are extra, and region 70 is left out: her left side.
        let marks: Vec<Option<u8>> = lower.0.iter().map(|p| if p.z > -0.01 { None } else if p.x > 0.01 { Some(70) } else { Some(3) }).collect();
        let top = |t: &[u32; 3]| t.iter().map(|v| upper.0[*v as usize].z).fold(f32::MIN, f32::max);
        let hidden = |out: Regions| twice(&upper.0, &upper.1, &Lower::new(&lower.0, &drawn(&lower.1, &marks, &out)));
        for (t, o) in upper.1.iter().zip(hidden([0; 4])) {
            // Faces between two regions have points of both, and count as drawn when neither is left out.
            assert_eq!(o, top(t) < -0.019);
        }
        for (t, o) in upper.1.iter().zip(hidden([0, 1 << 6, 0, 0])) {
            assert!(!o || top(t) < -0.019 && t.iter().all(|v| upper.0[*v as usize].x < 0.011));
        }
        assert!(hidden([0, 1 << 6, 0, 0]).contains(&true));
        assert!(!hidden([!0; 4]).contains(&true));
    }

    #[test]
    fn trousers_and_skirts_cover_her_hips_and_a_string_does_not() {
        let lower = tube(-30, 1, 0.15, false);
        let near = Near { made: lower.0, tris: lower.1, hang: Vec::new(), names: Vec::new(), parts: 0..1, own: None };
        let of = |t: &(Vec<V3>, Vec<[u32; 3]>)| covered(&near, std::iter::once((&t.0[..], &t.1[..])));
        let bare = |c: (f32, usize)| c.0 <= COVERED && c.1 < ROUND;
        assert!(bare(of(&tube(0, 1, 0.152, false))), "a string round her");
        assert!(!bare(of(&tube(-14, 1, 0.155, false))), "tight shorts");
        assert!(!bare(of(&tube(-20, 1, 0.25, false))), "a wide skirt");
    }
}
