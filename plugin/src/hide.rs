//! A skirt that lies on the floor as a thing of its own while she still wears it in the game: none of its faces are drawn. So she
//! changes nothing, and nothing is built anew while it goes or comes back.
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};

use ogc::math::V3;

use crate::garment::Geometry;
use crate::lid::{Words, as_made, words};
use crate::lift::Lift;
use crate::wear::{Shape, Worn};

/// What a mod wants gone: 0 nothing, 1 the skirt. Bottoms that slide are in `slide::BOTTOMS`.
pub static WANT: AtomicI32 = AtomicI32::new(0);
/// Whether there is a skirt and whether there are shorts that can be, and whether one is.
pub static HAS: AtomicBool = AtomicBool::new(false);
pub static GONE: AtomicBool = AtomicBool::new(false);

/// For Immersive Undress: `on` 1 hides the skirt, 0 shows it. 2 hides the bottom that slid down (shorts, tights, underwear,
/// pants), 3 shows the last one hidden, 4 all of them. Below 0 only asks: -2 a bottom, else the skirt. 1 when there is one.
#[unsafe(no_mangle)]
pub extern "system" fn ogc_cloth_hide(on: i32) -> i32 {
    if on == 0 || on == 1 { WANT.store(on, Relaxed) }
    let mut b = crate::slide::bottoms();
    let has = b.outer().is_some();
    b.change(on);
    if on.abs() >= 2 { (has || on == 3 || on == 4) as i32 } else { HAS.load(Relaxed) as i32 }
}

fn top(made: &[V3]) -> f32 {
    made.iter().fold(f32::MIN, |a, p| a.max(p.z))
}

/// This close to its middle, and this far under its top at most, lies the hub of the flat fan that closes it inside, under her
/// hips. Taken off, that shows as a lid: a skirt lying at her feet is open.
const HUB: f32 = 0.04;
const UNDER: f32 = 0.15;

/// The faces of that fan.
fn fan(made: &[V3], tris: &[[u32; 3]]) -> Vec<bool> {
    let high = top(made);
    let waist = made.iter().filter(|p| p.z > high - 0.03);
    let (lo, hi) = waist.fold((V3 { x: f32::MAX, y: f32::MAX, z: 0.0 }, V3 { x: f32::MIN, y: f32::MIN, z: 0.0 }), |a, p| (a.0.min(*p), a.1.max(*p)));
    let (x, y) = ((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
    tris.iter().map(|t| t.iter().map(|v| made[*v as usize]).any(|p| p.z > high - UNDER && (p.x - x).hypot(p.y - y) < HUB)).collect()
}

/// The skirt (of what goes up in a fall, the one that sits lowest): every face of it at every distance, and those of its fan.
/// Then every face of each bottom that slides, by its points.
/// What a bottom is known by, the same as the slide's: its points once each, not as the mesh has them doubled at its seams.
fn key(s: &Shape) -> usize {
    crate::scene::weld(&s.made, &s.tris).first.len()
}

pub fn of(worn: &Worn) -> Faces {
    let mut out: Faces = Default::default();
    let goes_up = |s: &&Shape| crate::sway::kind(s).is_some_and(|k| k.off);
    let skirt = worn.cloth.iter().filter(goes_up).min_by(|a, b| top(&a.made).total_cmp(&top(&b.made)));
    // Tight ones lie among her skin.
    let legs = worn.cloth.iter().chain(&worn.skin).filter(|s| crate::sway::kind(s).is_some_and(|k| k.legs)).map(|s| (s, 2));
    for (s, first) in skirt.map(|s| (s, 0)).into_iter().chain(legs) {
        let mut mine = Vec::new();
        for (p, made) in s.parts.iter().zip(&s.places) {
            let Some(b) = crate::mem::bytes(p.at.meshlets, p.at.meshlets_len) else { continue };
            let b = as_made(p.at.meshlets, b);
            let Some(tris) = crate::wear::faces(&b, made.len()) else { continue };
            let mut push = |to: &mut Vec<(Geometry, Words)>, which: Vec<bool>| if let Some(w) = words(&b, &which).filter(|w| !w.is_empty()) { to.push((p.at.clone(), w)) };
            if first == 0 {
                push(&mut out.skirt[0], vec![true; tris.len()]);
                push(&mut out.skirt[1], fan(made, &tris));
            } else {
                push(&mut mine, vec![true; tris.len()]);
            }
        }
        if first == 2 { out.bottoms.push((key(s), mine)) }
    }
    out
}

/// The faces that can be left out: of the skirt all and those of its fan, and of each bottom, by its points.
#[derive(Default)]
pub struct Faces { pub skirt: [Vec<(Geometry, Words)>; 2], pub bottoms: Vec<(usize, Vec<(Geometry, Words)>)> }

impl Faces {
    /// The same geometries and words.
    pub fn same(&self, other: &Faces) -> bool {
        let eq = |a: &Vec<(Geometry, Words)>, b: &Vec<(Geometry, Words)>| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.0.meshlets == b.0.meshlets && a.1 == b.1);
        self.skirt.iter().zip(&other.skirt).all(|(a, b)| eq(a, b)) && self.bottoms.len() == other.bottoms.len() && self.bottoms.iter().zip(&other.bottoms).all(|(a, b)| a.0 == b.0 && eq(&a.1, &b.1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    #[test]
    fn a_bottom_is_known_by_its_points_once_each() {
        let made = vec![v3(0.0, 0.0, 0.0), v3(0.02, 0.0, 0.0), v3(0.0, 0.0, 0.02), v3(0.02, 0.0, 0.0)];
        let tris = vec![[0, 1, 2], [0, 3, 2]];
        assert_eq!(crate::scene::weld(&made, &tris).first.len(), 3);
    }

    #[test]
    fn only_the_fan_under_the_waist_is_its_lid() {
        let made = [v3(-0.1, 0.0, 0.0), v3(0.1, 0.0, 0.0), v3(0.0, 0.1, 0.0), v3(0.0, -0.1, 0.0), v3(0.0, 0.0, -0.02), v3(0.1, 0.0, -0.2), v3(0.0, 0.0, -0.25)];
        assert_eq!(fan(&made, &[[0, 2, 4], [0, 1, 5], [0, 5, 6]]), [true, false, false]);
    }
}
