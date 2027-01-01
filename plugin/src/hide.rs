//! A skirt that lies on the floor as a thing of its own while she still wears it in the game: none of its faces are drawn. So she
//! changes nothing, and nothing is built anew while it goes or comes back.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use ogc::math::V3;

use crate::garment::Geometry;
use crate::lid::{Words, as_made, words};
use crate::lift::Lift;
use crate::wear::{Shape, Worn};

/// Whether a mod wants it gone.
pub static WANT: AtomicBool = AtomicBool::new(false);
/// Whether there is one that can be, and whether it is.
pub static HAS: AtomicBool = AtomicBool::new(false);
pub static GONE: AtomicBool = AtomicBool::new(false);

/// For Immersive Undress: `on` 1 hides the skirt, 0 shows it, below 0 only asks. 1 when there is a skirt that can be hidden.
#[unsafe(no_mangle)]
pub extern "system" fn ogc_cloth_hide(on: i32) -> i32 {
    if on >= 0 { WANT.store(on > 0, Relaxed) }
    HAS.load(Relaxed) as i32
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

/// The skirt: of what goes up in a fall, the one that sits lowest. Every face of it at every distance, and those of its fan.
pub fn of(worn: &Worn) -> [Vec<(Geometry, Words)>; 2] {
    let goes_up = |s: &&Shape| crate::sway::kind(s).is_some_and(|k| k.off);
    let Some(s) = worn.cloth.iter().filter(goes_up).min_by(|a, b| top(&a.made).total_cmp(&top(&b.made))) else { return Default::default() };
    let mut out: [Vec<(Geometry, Words)>; 2] = Default::default();
    for (p, made) in s.parts.iter().zip(&s.places) {
        let Some(b) = crate::mem::bytes(p.at.meshlets, p.at.meshlets_len) else { continue };
        let b = as_made(p.at.meshlets, b);
        let Some(tris) = crate::wear::faces(&b, made.len()) else { continue };
        for (to, which) in out.iter_mut().zip([vec![true; tris.len()], fan(made, &tris)]) {
            if let Some(w) = words(&b, &which).filter(|w| !w.is_empty()) { to.push((p.at.clone(), w)) }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    #[test]
    fn only_the_fan_under_the_waist_is_its_lid() {
        let made = [v3(-0.1, 0.0, 0.0), v3(0.1, 0.0, 0.0), v3(0.0, 0.1, 0.0), v3(0.0, -0.1, 0.0), v3(0.0, 0.0, -0.02), v3(0.1, 0.0, -0.2), v3(0.0, 0.0, -0.25)];
        assert_eq!(fan(&made, &[[0, 2, 4], [0, 1, 5], [0, 5, 6]]), [true, false, false]);
    }
}
