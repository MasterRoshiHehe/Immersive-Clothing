//! Tops in another size. vi_body knows what the user set for a worn piece, `fit` where its cloth comes to lie. Here the cloth is
//! moved there as made, and says what size it has on screen, so that the skin is pressed for the same one.
use std::collections::HashMap;
use std::sync::Mutex;

use ogc::contact::Body;
use ogc::math::{V3, v3};
use rayon::prelude::*;

use crate::fit::Fit;
use crate::wear::{Shape, Worn};

/// Cloth further off than this is not what lay there.
const LAY: f32 = 0.015;
/// Sizes closer than this are the same.
pub const SAME: f32 = 0.004;

static SHOWN: Mutex<Option<HashMap<usize, f32>>> = Mutex::new(None);

type Hangs = Vec<[(u16, f32); 8]>;
/// A mesh's points and bones as the game has them.
pub type Own = (Vec<V3>, Hangs);

/// Not before it is tried: vi_body takes the bulge off a top as soon as `ogc_cloth_size` is there.
#[cfg(all(windows, not(feature = "top-size")))]
fn ask() -> Option<extern "system" fn(u64) -> f32> {
    None
}

#[cfg(all(windows, feature = "top-size"))]
fn ask() -> Option<extern "system" fn(u64) -> f32> {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    let m = unsafe { GetModuleHandleA(c"vi_body.asi".as_ptr().cast()) };
    let at = if m.is_null() { None } else { unsafe { GetProcAddress(m, c"vi_body_top_size".as_ptr().cast()) } }?;
    Some(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, extern "system" fn(u64) -> f32>(at) })
}

/// Tests: SIZE is what the user set for everything.
#[cfg(not(windows))]
fn ask() -> Option<extern "system" fn(u64) -> f32> {
    extern "system" fn say(_: u64) -> f32 { std::env::var("SIZE").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0) }
    Some(say)
}

/// The size the user set for a piece, 1 as made.
pub fn chosen(drawables: &[usize]) -> f32 {
    let Some(ask) = ask() else { return 1.0 };
    drawables.iter().map(|d| ask(*d as u64)).find(|s| s.is_finite() && (s - 1.0).abs() > SAME).map_or(1.0, |s| s.clamp(0.5, 1.3))
}

/// What everything worn is set to, piece by piece.
pub fn all(worn: &Worn) -> Vec<f32> {
    worn.skin.iter().chain(&worn.cloth).map(|s| if s.trunk { 1.0 } else { chosen(&s.drawables) }).collect()
}

/// The pieces of `worn` in these sizes.
pub fn sized(worn: &Worn, sizes: &[f32]) -> Worn {
    let mut out = worn.clone();
    out.skin.iter_mut().chain(&mut out.cloth).zip(sizes).filter(|s| *s.1 != 1.0).for_each(|(s, size)| resize(s, *size));
    out
}

fn resize(s: &mut Shape, size: f32) {
    let fit = Fit::new(&s.made.iter().map(|p| [p.x, p.y, p.z]).collect::<Vec<_>>(), &s.tris, size);
    if fit == Fit::default() {
        return;
    }
    s.own = moved(&fit, &mut s.made, &s.tris, &mut s.hang);
    if let Some(n) = &mut s.near { n.own = moved(&fit, &mut n.made, &n.tris, &mut n.hang) }
}

/// Moves the points, and hangs each on the bones of the cloth that lay where it comes to lie. What it was before, if any moved.
fn moved(fit: &Fit, made: &mut Vec<V3>, tris: &[[u32; 3]], hang: &mut Hangs) -> Option<Own> {
    let to: Vec<V3> = made.par_iter().with_min_len(512).map(|p| { let [x, y, z] = fit.moved([p.x, p.y, p.z]); v3(x, y, z) }).collect();
    if to == *made {
        return None;
    }
    let cloth = Body::new(made.len(), tris, made);
    let on: Hangs = to.par_iter().zip(&*made).zip(&*hang).with_min_len(64).map(|((to, was), own)| {
        if to == was { return *own }
        cloth.on(*to, LAY).map_or(*own, |(t, w)| mixed(t.map(|v| hang[v as usize]), w))
    }).collect();
    Some((std::mem::replace(made, to), std::mem::replace(hang, on)))
}

/// The bones of a place on a face: the eight with the largest shares.
fn mixed(of: [[(u16, f32); 8]; 3], w: [f32; 3]) -> [(u16, f32); 8] {
    let mut all: Vec<(u16, f32)> = Vec::with_capacity(24);
    for (b, s) in of.iter().zip(w).flat_map(|(h, w)| h.iter().map(move |h| (h.0, h.1 * w))).filter(|h| h.1 > 0.0) {
        match all.iter_mut().find(|a| a.0 == b) { Some(a) => a.1 += s, None => all.push((b, s)) }
    }
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    all.truncate(8);
    let sum: f32 = all.iter().map(|a| a.1).sum();
    std::array::from_fn(|k| all.get(k).map_or((0, 0.0), |a| (a.0, a.1 / sum)))
}

/// The meshes of these pieces have these sizes on screen from now on.
pub fn show(pieces: impl Iterator<Item = (Vec<usize>, f32)>) {
    let mut all = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    let all = all.get_or_insert_default();
    pieces.for_each(|(d, size)| d.into_iter().for_each(|d| if size == 1.0 { all.remove(&d); } else { all.insert(d, size); }));
}

/// For vi_body: the size the mesh of this drawable has on screen, 1 as made. Any thread.
#[cfg(feature = "top-size")]
#[unsafe(no_mangle)]
pub extern "system" fn ogc_cloth_size(drawable: u64) -> f32 {
    SHOWN.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|s| s.get(&(drawable as usize)).copied()).unwrap_or(1.0)
}

static ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether clothes are looked after at all.
pub fn on(is: bool) {
    ON.store(is, std::sync::atomic::Ordering::Relaxed);
}

/// For vi_body, which makes her breasts smaller under clothes that can't hold them: 1 when what is worn in one layer holds them
/// at full size, 2 when a jacket over a top does, 3 for both. Jackets do not yet. Any thread.
#[unsafe(no_mangle)]
pub extern "system" fn ogc_cloth_full_size() -> i32 {
    i32::from(ON.load(std::sync::atomic::Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_on_a_face_hangs_on_the_bones_of_its_corners() {
        let one = |b: u16| { let mut h = [(0, 0.0); 8]; h[0] = (b, 1.0); h };
        let h = mixed([one(3), one(4), one(3)], [0.5, 0.25, 0.25]);
        assert!(h[0].0 == 3 && (h[0].1 - 0.75).abs() < 1e-6 && h[1].0 == 4 && (h[1].1 - 0.25).abs() < 1e-6 && h[2].1 == 0.0);
    }

    #[test]
    fn what_is_on_screen_is_said_until_it_is_gone() {
        show([(vec![0x10, 0x20], 0.7)].into_iter());
        assert_eq!((ogc_cloth_size(0x20), ogc_cloth_size(0x30)), (0.7, 1.0));
        show([(vec![0x10, 0x20], 1.0)].into_iter());
        assert_eq!(ogc_cloth_size(0x10), 1.0);
    }
}
