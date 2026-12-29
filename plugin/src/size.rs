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
/// Where such a top goes with her breasts: from and to this height, and up to this far round to her sides, softly.
const WITH_HER: [f32; 6] = [0.06, 0.12, 0.34, 0.41, 0.95, 1.48];
/// Cloth so far off her does so fully, and from there on less, to not at all.
const OFF_HER: [f32; 2] = [0.030, 0.070];
/// A shirt whose hem is this high closes below her breasts, from none to all of it: a longer one can't be looked up into.
const SHORT: [f32; 2] = [0.0, 0.060];
/// Up to the first height all of it, from the second on nothing. Round to her back less and less.
const UNDER: [f32; 2] = [0.205, 0.255];
/// Up to this height, as made, such a shirt goes in under the breasts: at half its size, and as made.
const IN_UNDER: [f32; 2] = [0.165, 0.215];
const ROUND: [f32; 2] = [1.30, 1.90];
/// It lies this far off her there, and what was further off so much of that more. Skin is looked for this far away.
const LIES: f32 = 0.005;
const CLOSE: f32 = 0.20;
const FROM_HER: f32 = 0.090;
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
    let trunk = worn.skin.iter().find(|s| s.trunk).map(|s| (Body::new(s.made.len(), &s.tris, &s.made), s));
    out.skin.iter_mut().chain(&mut out.cloth).zip(sizes).for_each(|(s, size)| {
        let closes = if s.trunk { 0.0 } else { closes_below(s) };
        if *size != 1.0 { resize(s, *size, trunk.as_ref()) }
        // Small, it lies on breasts that are pressed lower: more of it has to stay in front of them.
        s.closes = [closes, IN_UNDER[0] + (IN_UNDER[1] - IN_UNDER[0]) * ((size - 0.5) / 0.5).clamp(0.0, 1.0)];
        if let Some(her) = trunk.as_ref().filter(|_| closes > 0.0) { close_below(closes, s, her) }
    });
    out
}

fn resize(s: &mut Shape, size: f32, her: Option<&(Body, &Shape)>) {
    let fit = Fit::new(&s.made.iter().map(|p| [p.x, p.y, p.z]).collect::<Vec<_>>(), &s.tris, size);
    if fit == Fit::default() {
        return;
    }
    s.own = moved(&fit, &mut s.made, &s.tris, &mut s.hang);
    if let Some(n) = &mut s.near { n.own = moved(&fit, &mut n.made, &n.tris, &mut n.hang) }
    let Some(her) = her else { return };
    let share = ((1.0 - size) / 0.5).clamp(0.0, 1.0);
    if s.own.is_some() { s.with_her = goes_with_her(share, &s.made, &mut s.hang, &mut s.names, her) }
    if let Some(n) = s.near.as_mut().filter(|n| n.own.is_some()) { goes_with_her(share, &n.made, &mut n.hang, &mut n.names, her); }
}

/// A small top goes where her breasts go: its cloth there hangs on the bones of the skin under it, by `share`. On its
/// own bones it would stay out in front when they are pushed in, and let them through when they swing. Gives how much each point does.
fn goes_with_her(share: f32, made: &[V3], hang: &mut Hangs, names: &mut Vec<u32>, (body, skin): &(Body, &Shape)) -> Vec<f32> {
    let its = names_of(skin, names);
    hang.par_iter_mut().zip(made).with_min_len(64).map(|(h, p)| {
        let turn = p.x.abs().atan2(-p.y);
        let here = share * soft(WITH_HER[0], WITH_HER[1], p.z) * (1.0 - soft(WITH_HER[2], WITH_HER[3], p.z)) * (1.0 - soft(WITH_HER[4], WITH_HER[5], turn));
        if here <= 0.0 { return 0.0 }
        let Some((t, w)) = body.on(*p, OFF_HER[1]) else { return 0.0 };
        let there = t.iter().zip(w).fold(V3::ZERO, |a, (v, w)| a + skin.made[*v as usize] * w);
        let here = here * (1.0 - soft(OFF_HER[0], OFF_HER[1], (there - *p).norm()));
        *h = mixed([*h, under(skin, &its, t, w), *h], [1.0 - here, here, 0.0]);
        here
    }).collect()
}

/// How much a shirt that ends under her breasts is to close there, 0 to 1. A large breast carries its front out, away from her
/// ribs, and one looked up into it: at the inside of its hem and at the skin over that.
fn closes_below(s: &Shape) -> f32 {
    if s.across != Some(true) { return 0.0 }
    let points: Vec<[f32; 3]> = s.made.iter().map(|p| [p.x, p.y, p.z]).collect();
    let fit = Fit::new(&points, &s.tris, 0.5);
    if fit.snug <= 0.0 || fit.hem > UNDER[1] { return 0.0 }
    ((fit.hem - SHORT[0]) / (SHORT[1] - SHORT[0])).clamp(0.0, 1.0)
}

/// Below the breasts such a shirt lies on her, on the bones of the skin there, whatever its size.
fn close_below(share: f32, s: &mut Shape, (body, skin): &(Body, &Shape)) {
    let lay = |made: &mut Vec<V3>, hang: &mut Hangs, names: &mut Vec<u32>, own: &mut Option<Own>| -> Vec<f32> {
        let was = (made.clone(), hang.clone());
        let its = names_of(skin, names);
        let much: Vec<f32> = made.par_iter_mut().zip(&mut *hang).with_min_len(64).map(|(p, h)| {
            let turn = p.x.abs().atan2(-p.y);
            let here = share * (1.0 - soft(UNDER[0], UNDER[1], p.z)) * (1.0 - soft(ROUND[0], ROUND[1], turn));
            if here <= 0.0 { return 0.0 }
            let Some((t, w)) = body.on(*p, FROM_HER) else { return 0.0 };
            let there = t.iter().zip(w).fold(V3::ZERO, |a, (v, w)| a + skin.made[*v as usize] * w);
            let off = *p - there;
            let far = off.norm();
            // What is inside of it stays inside, only closer.
            if far > LIES && body.nearest(*p, FROM_HER).is_some_and(|n| off.dot(n.1) > 0.0) {
                *p = there + off * (1.0 + ((LIES + (far - LIES) * CLOSE) / far - 1.0) * here);
            }
            *h = mixed([*h, under(skin, &its, t, w), *h], [1.0 - here, here, 0.0]);
            here
        }).collect();
        if own.is_none() && much.iter().any(|m| *m > 0.0) { *own = Some(was) }
        much
    };
    let much = lay(&mut s.made, &mut s.hang, &mut s.names, &mut s.own);
    if s.with_her.is_empty() { s.with_her = much } else { s.with_her.iter_mut().zip(much).for_each(|(a, b)| *a = 1.0 - (1.0 - *a) * (1.0 - b)) }
    if let Some(n) = &mut s.near { lay(&mut n.made, &mut n.hang, &mut n.names, &mut n.own); }
}

fn soft(from: f32, to: f32, x: f32) -> f32 {
    let x = ((x - from) / (to - from)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The numbers her bones have among `names`, which gets those it lacks.
fn names_of(skin: &Shape, names: &mut Vec<u32>) -> Vec<u16> {
    skin.names.iter().map(|n| names.iter().position(|m| m == n).unwrap_or_else(|| { names.push(*n); names.len() - 1 }) as u16).collect()
}

/// The bones of a place on her skin, by those numbers.
fn under(skin: &Shape, its: &[u16], t: [u32; 3], w: [f32; 3]) -> [(u16, f32); 8] {
    mixed(t.map(|v| skin.hang[v as usize]), w).map(|h| if h.1 > 0.0 { (its[h.0 as usize], h.1) } else { (0, 0.0) })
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
    fn a_close_top_hangs_on_the_bones_of_the_skin_under_it() {
        let on = |b: u16| { let mut h = [(0, 0.0); 8]; h[0] = (b, 1.0); h };
        let face = |y: f32| vec![v3(-0.1, y, 0.2), v3(0.1, y, 0.2), v3(0.0, y, 0.3)];
        let skin = Shape { made: face(-0.2), tris: vec![[0, 1, 2]], hang: vec![on(0); 3], names: vec![77], trunk: true, ..Default::default() };
        let her = (Body::new(3, &skin.tris, &skin.made), &skin);
        // One lies 10 mm off her, one 90, and one is on her back.
        let made = [v3(0.0, -0.21, 0.24), v3(0.0, -0.29, 0.24), v3(0.0, 0.2, 0.24)];
        let (mut hang, mut names) = (vec![on(0); 3], vec![5]);
        let much = goes_with_her(1.0, &made, &mut hang, &mut names, &her);
        assert_eq!(names, [5, 77]);
        assert!(much[0] > 0.999 && much[1] == 0.0 && much[2] == 0.0, "{much:?}");
        assert!(hang[0][0].0 == 1 && hang[0][0].1 > 0.999 && hang[1] == on(0) && hang[2] == on(0));
        // At half the size only half of it goes with her.
        let (mut hang, mut names) = (vec![on(0); 3], vec![5]);
        assert!((goes_with_her(0.5, &made, &mut hang, &mut names, &her)[0] - 0.5).abs() < 1e-3);
        assert!((hang[0][0].1 - 0.5).abs() < 1e-3 && (hang[0][1].1 - 0.5).abs() < 1e-3);
    }

    #[test]
    fn what_is_on_screen_is_said_until_it_is_gone() {
        show([(vec![0x10, 0x20], 0.7)].into_iter());
        assert_eq!((ogc_cloth_size(0x20), ogc_cloth_size(0x30)), (0.7, 1.0));
        show([(vec![0x10, 0x20], 1.0)].into_iter());
        assert_eq!(ogc_cloth_size(0x10), 1.0);
    }
}
