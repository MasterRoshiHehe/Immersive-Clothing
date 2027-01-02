//! One shoe off: the pair stays worn and the faces of one side are not drawn, so a foot can be bare on its own. Female shoe
//! meshes hold both shoes and no face reaches across the middle. Left of her is +x.
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

use ogc::math::V3;

use crate::garment::{Geometry, Piece};
use crate::lid::{Words, as_made, words};
use crate::wear::{SKIN_ONLY, Shape, faces, find};

pub const LEFT: u8 = 1;
pub const RIGHT: u8 = 2;
/// Her socks on those two sides are the same two bits this far up.
pub const SOCKS: u8 = 2;

/// Which shoes a mod wants gone.
pub static WANT: AtomicU8 = AtomicU8::new(0);
/// Which are.
pub static GONE: AtomicU8 = AtomicU8::new(0);

/// For Immersive Undress: bit 1 hides her left shoe, bit 2 her right one, 4 and 8 the socks on those sides, 0 shows all.
#[unsafe(no_mangle)]
pub extern "system" fn ogc_cloth_shoe(mask: i32) -> i32 {
    if mask >= 0 { WANT.store(mask as u8 & 15, Relaxed) }
    GONE.load(Relaxed) as i32
}

/// For Immersive Bodies, which draws the skin of a foot that is out of its shoe.
#[unsafe(no_mangle)]
pub extern "system" fn ogc_cloth_shoes_off() -> i32 {
    GONE.load(Relaxed) as i32
}

/// Nothing of a shoe or a sock is higher than this, a thigh boot included.
const HIGHEST: f32 = -0.15;
/// Nothing of either comes this near the middle.
const MIDDLE: f32 = 0.01;

/// How low the shoes found last reach. Kept from look to look, and into putting them on again: with the pair out of her
/// outfit her socks are the lowest thing on her feet, and hiding those left her with no foot at all.
static SOLE: Mutex<Option<f32>> = Mutex::new(None);
/// A sock ends a few millimetres above the sole of the shoe around it.
const SAME_SOLE: f32 = 0.002;

/// A take-off begins: what she wears now may be another pair.
pub fn forget() {
    *SOLE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// How low the shoes reach that were found last.
pub fn sole() -> Option<f32> {
    *SOLE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether what reaches lowest is still the shoes and not what was inside them.
fn still_the_shoes(known: Option<f32>, lowest: f32) -> bool {
    known.is_none_or(|k| lowest <= k + SAME_SOLE)
}

/// Whether this is worn on the two feet and nowhere else.
fn on_the_feet(made: &[V3], tris: &[[u32; 3]]) -> bool {
    !made.is_empty()
        && made.iter().all(|p| p.z < HIGHEST && p.x.abs() > MIDDLE)
        && made.iter().any(|p| p.x > 0.0)
        && made.iter().any(|p| p.x < 0.0)
        && tris.iter().all(|t| t.iter().all(|v| (made[*v as usize].x > 0.0) == (made[t[0] as usize].x > 0.0)))
}

/// Which faces go.
fn side(made: &[V3], tris: &[[u32; 3]], mask: u8) -> Vec<bool> {
    tris.iter().map(|t| mask & if made[t[0] as usize].x > 0.0 { LEFT } else { RIGHT } != 0).collect()
}

/// How far under the top of a boot a sock still shows above it.
const COLLAR: f32 = 0.02;

/// How high the shoes reach on her left and on her right.
fn tops(made: &[V3], before: [f32; 2]) -> [f32; 2] {
    made.iter().fold(before, |mut t, p| { let s = usize::from(p.x < 0.0); t[s] = t[s].max(p.z); t })
}

/// The faces of a sock that are inside the shoe still on, on the sides of `booted`.
fn inside(made: &[V3], tris: &[[u32; 3]], booted: u8, tops: [f32; 2]) -> Vec<bool> {
    tris.iter().map(|t| {
        let right = made[t[0] as usize].x < 0.0;
        booted & if right { RIGHT } else { LEFT } != 0 && t.iter().all(|v| made[*v as usize].z < tops[usize::from(right)] - COLLAR)
    }).collect()
}

/// The sides asked for, and whether they are her socks'. A mask has one or the other: shoes come off before socks.
fn asked(mask: u8) -> (u8, bool) {
    if mask >> SOCKS != 0 { (mask >> SOCKS, true) } else { (mask, false) }
}

/// The faces of the shoes on the sides of `mask`, at every distance. Of what is on her feet the shoes are what reaches
/// lowest: a sock ends inside them. Empty while there are none to be seen.
pub fn of(worn: &[Piece], mask: u8) -> Vec<(Geometry, Words)> {
    let (mask, socks) = asked(mask);
    let feet: Vec<(usize, f32, Shape)> = find(worn).iter().filter_map(|f| {
        let skin = f.models.iter().flat_map(|m| &m.geometries).any(|g| g.streams.iter().any(|s| s.slot == SKIN_ONLY));
        let s = Shape::read(&f.models)?;
        (!skin && on_the_feet(&s.made, &s.tris)).then(|| (f.piece, s.made.iter().fold(f32::MAX, |a, p| a.min(p.z)), s))
    }).collect();
    let Some((shoes, lowest)) = feet.iter().min_by(|a, b| a.1.total_cmp(&b.1)).map(|s| (s.0, s.1)) else { return Vec::new() };
    // Her socks are asked for when the shoes are gone: then they are what reaches lowest.
    if !socks {
        if !still_the_shoes(sole(), lowest) { return Vec::new() }
        *SOLE.lock().unwrap_or_else(|e| e.into_inner()) = Some(lowest);
    }
    let mut out = Vec::new();
    // A sock is drawn whole while one shoe is off (Immersive Bodies shows it), so what is in the other shoe goes from here.
    let booted = if socks { 0 } else { (LEFT | RIGHT) & !mask };
    let top = feet.iter().filter(|s| s.0 == shoes).fold([f32::MIN; 2], |t, s| tops(&s.2.made, t));
    for (piece, _, s) in &feet {
        let shoe = *piece == shoes;
        for (p, made) in s.parts.iter().zip(&s.places) {
            let Some(b) = crate::mem::bytes(p.at.meshlets, p.at.meshlets_len) else { continue };
            let b = as_made(p.at.meshlets, b);
            let Some(tris) = faces(&b, made.len()) else { continue };
            let gone = if shoe { side(made, &tris, mask) } else { inside(made, &tris, booted, top) };
            if let Some(w) = words(&b, &gone).filter(|w| !w.is_empty()) { out.push((p.at.clone(), w)) }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    fn pair() -> (Vec<V3>, Vec<[u32; 3]>) {
        let one = |x: f32| [v3(x, 0.0, -1.0), v3(x + 0.05, 0.0, -1.0), v3(x, 0.1, -0.8)];
        (one(0.1).into_iter().chain(one(-0.15)).collect(), vec![[0, 1, 2], [3, 4, 5]])
    }

    #[test]
    fn a_sock_goes_only_inside_the_shoe_still_on() {
        let (made, tris) = pair();
        let top = tops(&made, [f32::MIN; 2]);
        assert_eq!(inside(&made, &tris, LEFT, top), [false, false], "its top edge shows");
        assert_eq!(inside(&made, &tris, LEFT, [top[0] + 0.3; 2]), [true, false]);
        assert_eq!(inside(&made, &tris, 0, [0.0; 2]), [false, false]);
    }

    #[test]
    fn a_pair_of_shoes_is_told_from_what_reaches_across() {
        let (made, tris) = pair();
        assert!(on_the_feet(&made, &tris));
        assert!(!on_the_feet(&made, &[[0, 1, 3]]));
        assert!(!on_the_feet(&made[..3], &tris[..1]));
    }

    #[test]
    fn socks_are_asked_for_four_bits_up() {
        assert_eq!(asked(RIGHT), (RIGHT, false));
        assert_eq!(asked(RIGHT << SOCKS), (RIGHT, true));
        assert_eq!(asked((LEFT | RIGHT) << SOCKS), (LEFT | RIGHT, true));
    }

    #[test]
    fn a_sock_is_not_taken_for_the_shoe_that_left() {
        assert!(still_the_shoes(None, -1.011), "nothing known yet");
        assert!(still_the_shoes(Some(-1.015), -1.015));
        assert!(!still_the_shoes(Some(-1.015), -1.011), "the sock, 4 mm above the sole");
        assert!(still_the_shoes(Some(-1.011), -1.015), "a shoe after all");
    }

    #[test]
    fn each_side_is_left_out_on_its_own() {
        let (made, tris) = pair();
        assert_eq!(side(&made, &tris, LEFT), [true, false]);
        assert_eq!(side(&made, &tris, RIGHT), [false, true]);
        assert_eq!(side(&made, &tris, LEFT | RIGHT), [true, true]);
    }
}
