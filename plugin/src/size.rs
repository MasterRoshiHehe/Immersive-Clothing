//! Tops in another size. vi_body knows what the user set for a worn piece, `fit` where its cloth comes to lie. Here the cloth is
//! moved there as made, and says what size it has on screen, so that the skin is pressed for the same one.
use std::collections::HashMap;
use std::sync::Mutex;

use ogc::contact::Body;
use ogc::math::{V3, v3};
use rayon::prelude::*;

use crate::fit::{Cut, Fit, Tune};
use crate::wear::{Shape, Worn};

/// Cloth further off than this is not what lay there.
const LAY: f32 = 0.015;
/// Where such a top goes with her breasts: from and to this height, and up to this far round to her sides, softly.
const WITH_HER: [f32; 6] = [0.06, 0.12, 0.34, 0.41, 0.95, 1.48];
/// Cloth so far off her does so fully, and from there on less, to not at all.
const OFF_HER: [f32; 2] = [0.030, 0.070];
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

/// What the user set for a piece on how it gets smaller. The usual with a vi_body that has no such thing.
pub fn tune(drawables: &[usize]) -> Tune {
    let Some(ask) = ask_tune() else { return Tune::default() };
    drawables.iter().map(|d| Tune { push: push_of(*d), ..Tune::unpack(ask(*d as u64)) }).find(|t| *t != Tune::default()).unwrap_or_default()
}

/// [`Tune::push`] of a piece, which the eight parts have no room for. 0 with a vi_body that has no such thing.
#[cfg(all(windows, feature = "top-size"))]
fn push_of(drawable: usize) -> f32 {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    let m = unsafe { GetModuleHandleA(c"vi_body.asi".as_ptr().cast()) };
    let at = if m.is_null() { None } else { unsafe { GetProcAddress(m, c"vi_body_top_push".as_ptr().cast()) } };
    let Some(at) = at else { return 0.0 };
    let ask = unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, extern "system" fn(u64) -> u32>(at) };
    (ask(drawable as u64) as f32 / 100.0).clamp(0.0, Tune::MOST)
}

#[cfg(not(all(windows, feature = "top-size")))]
fn push_of(_: usize) -> f32 {
    0.0
}

#[cfg(all(windows, feature = "top-size"))]
fn ask_tune() -> Option<extern "system" fn(u64) -> u64> {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    let m = unsafe { GetModuleHandleA(c"vi_body.asi".as_ptr().cast()) };
    let at = if m.is_null() { None } else { unsafe { GetProcAddress(m, c"vi_body_top_fit2".as_ptr().cast()) } }?;
    Some(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, extern "system" fn(u64) -> u64>(at) })
}

#[cfg(not(all(windows, feature = "top-size")))]
fn ask_tune() -> Option<extern "system" fn(u64) -> u64> {
    None
}

/// All that is set for a piece, as one number.
pub fn set(drawables: &[usize]) -> u64 {
    let size = (chosen(drawables) * 200.0).round() as u64;
    crate::recall::number(std::iter::once(size).chain(format!("{:?}", tune(drawables)).bytes().map(u64::from)))
}

/// Whether vi_body knows yet what was set for the piece: it finds out which item it is a moment after it was put on.
#[cfg(windows)]
pub fn is_known(drawables: &[usize]) -> bool {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    let m = unsafe { GetModuleHandleA(c"vi_body.asi".as_ptr().cast()) };
    let at = if m.is_null() { None } else { unsafe { GetProcAddress(m, c"vi_body_top_known".as_ptr().cast()) } };
    let Some(at) = at else { return true };
    let ask = unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, extern "system" fn(u64) -> i32>(at) };
    drawables.iter().any(|d| ask(*d as u64) != 0)
}

/// How big her breasts are, in twentieths of the game's own. 0: nobody says.
#[cfg(windows)]
pub fn breasts() -> u32 {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    let m = unsafe { GetModuleHandleA(c"vi_body.asi".as_ptr().cast()) };
    let at = if m.is_null() { None } else { unsafe { GetProcAddress(m, c"vi_body_breasts".as_ptr().cast()) } };
    at.map_or(0, |at| unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, extern "system" fn() -> u32>(at) }())
}

#[cfg(not(windows))]
pub fn breasts() -> u32 {
    0
}

/// The drawables that are loaded of what is being put on her, before she shows them.
#[cfg(windows)]
pub fn coming() -> Vec<usize> {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    let m = unsafe { GetModuleHandleA(c"vi_body.asi".as_ptr().cast()) };
    let at = if m.is_null() { None } else { unsafe { GetProcAddress(m, c"vi_body_coming".as_ptr().cast()) } };
    let Some(at) = at else { return Vec::new() };
    let ask = unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, extern "system" fn(*mut u64, u32) -> u32>(at) };
    let mut all = [0u64; 96];
    let n = ask(all.as_mut_ptr(), all.len() as u32) as usize;
    all[..n.min(all.len())].iter().map(|d| *d as usize).collect()
}

/// Whether the piece is shown in the size that is set.
#[cfg(feature = "top-size")]
pub fn is_there(drawables: &[usize]) -> bool {
    let want = chosen(drawables);
    drawables.iter().any(|d| (ogc_cloth_size(*d as u64) - want).abs() < 0.01)
}

#[cfg(not(feature = "top-size"))]
pub fn is_there(_: &[usize]) -> bool {
    true
}

/// The same for everything worn, piece by piece.
pub fn tunes(worn: &Worn) -> Vec<Tune> {
    worn.skin.iter().chain(&worn.cloth).map(|s| if s.trunk { Tune::default() } else { tune(&s.drawables) }).collect()
}

/// What everything worn is set to, piece by piece.
pub fn all(worn: &Worn) -> Vec<f32> {
    worn.skin.iter().chain(&worn.cloth).map(|s| if s.trunk { 1.0 } else { chosen(&s.drawables) }).collect()
}

/// The pieces of `worn` in these sizes.
pub fn sized(worn: &Worn, sizes: &[f32]) -> Worn {
    worn.skin.iter().chain(&worn.cloth).for_each(|s| crate::drop::seen(&s.drawables, &s.made, &s.tris));
    let mut out = worn.clone();
    let layers = crate::over::order(&worn.skin.iter().chain(&worn.cloth).collect::<Vec<_>>());
    let towels = worn.skin.iter().chain(&worn.cloth).any(|s| towel(s).is_some());
    let loosened = tunes(worn).iter().any(|t| t.loosens());
    if sizes.iter().all(|s| *s == 1.0) && !layers.iter().any(|l| l.1) && !towels && !loosened { return out }
    let trunk = worn.skin.iter().find(|s| s.trunk).map(|s| (Body::new(s.made.len(), &s.tris, &s.made), s));
    let outer = |i: usize| layers.iter().any(|l| *l == (i, true));
    out.skin.iter_mut().chain(&mut out.cloth).zip(sizes).enumerate().filter(|(i, _)| !outer(*i)).for_each(|(_, (s, size))| {
        let as_ = shown(s, *size);
        if as_ != 1.0 || (!s.trunk && tune(&s.drawables).loosens()) { resize(s, as_, trunk.as_ref()) }
        if let Some(k) = towel(s) { shorten(s, k.short * ((1.0 - *size) / 0.5).clamp(0.0, 1.0)) }
    });
    // From the inside outwards, each over what is there by then.
    for (k, &(i, _)) in layers.iter().enumerate().filter(|l| l.1.1) {
        let all: Vec<&Shape> = out.skin.iter().chain(&out.cloth).collect();
        let under = layers[..k].iter().map(|l| all[l.0]).chain(worn.skin.iter().chain(&worn.cloth).filter(|s| s.trunk || !s.chest));
        let way = crate::over::Way::new(all[i], sizes[i], under);
        let s = out.skin.iter_mut().chain(&mut out.cloth).nth(i).unwrap();
        s.own = put_over(&way, &mut s.made, &s.hang);
        if let Some(n) = &mut s.near { n.own = put_over(&way, &mut n.made, &n.hang) }
    }
    out
}

fn towel(s: &Shape) -> Option<crate::sway::Kind> {
    crate::sway::kind(s).filter(|k| k.press > 0.0)
}

/// The size a piece is shown in when the user set `size`: a towel is always pressed into her breasts alike.
pub fn shown(s: &Shape, size: f32) -> f32 {
    towel(s).map_or(size, |k| k.press)
}

/// Above this a towel stays as it is: its band around her breasts.
const BAND: f32 = 0.15;

/// The hem of a towel `rise` higher: all below the band closes up towards it, on the surface it had there.
fn shorten(s: &mut Shape, rise: f32) {
    let low = s.made.iter().map(|p| p.z).fold(f32::MAX, f32::min);
    if rise <= 0.0 || BAND - low <= rise { return }
    let keep = (BAND - low - rise) / (BAND - low);
    let up = |made: &mut Vec<V3>, tris: &[[u32; 3]], hang: &mut Hangs| {
        let cloth = Body::new(made.len(), tris, made);
        let to: Vec<V3> = made.par_iter().with_min_len(64).map(|p| {
            if p.z >= BAND { return *p }
            let at = v3(p.x, p.y, BAND - (BAND - p.z) * keep);
            cloth.on(at, 0.1).map_or(at, |(t, w)| t.iter().zip(w).fold(V3::ZERO, |a, (v, w)| a + made[*v as usize] * w))
        }).collect();
        rehung(to, &cloth, made, hang)
    };
    let own = up(&mut s.made, &s.tris, &mut s.hang);
    s.own = s.own.take().or(own);
    if let Some(n) = &mut s.near {
        let own = up(&mut n.made, &n.tris, &mut n.hang);
        n.own = n.own.take().or(own);
    }
}

fn put_over(way: &crate::over::Way, made: &mut Vec<V3>, hang: &Hangs) -> Option<Own> {
    let to: Vec<V3> = made.par_iter().with_min_len(512).map(|p| way.moved(*p)).collect();
    (to != *made).then(|| (std::mem::replace(made, to), hang.clone()))
}

fn resize(s: &mut Shape, size: f32, her: Option<&(Body, &Shape)>) {
    let cut = Cut { size, tune: tune(&s.drawables) };
    let fit = Fit::new(&s.made.iter().map(|p| [p.x, p.y, p.z]).collect::<Vec<_>>(), &s.tris, cut);
    if fit == Fit::default() {
        return;
    }
    s.own = moved(&fit, &mut s.made, &s.tris, &mut s.hang);
    s.high = fit.lifts_front > 0.0;
    if let Some(n) = &mut s.near { n.own = moved(&fit, &mut n.made, &n.tris, &mut n.hang) }
    if let Some(her) = her.filter(|_| size < 1.0) { with_her(s, size, her) }
}

fn with_her(s: &mut Shape, size: f32, her: &(Body, &Shape)) {
    let share = ((1.0 - size) / 0.5).clamp(0.0, 1.0);
    if s.own.is_some() { s.with_her = goes_with_her(share, &s.made, &mut s.hang, &mut s.names, her) }
    if let Some(n) = s.near.as_mut().filter(|n| n.own.is_some()) { goes_with_her(share, &n.made, &mut n.hang, &mut n.names, her); }
}

/// A small top goes where her breasts go: its cloth there hangs on the bones of the skin under it, by `share`. On its
/// own bones it would stay out in front when they are pushed in, and let them through when they swing. Gives how much each point does.
fn goes_with_her(share: f32, made: &[V3], hang: &mut Hangs, names: &mut Vec<u32>, (body, skin): &(Body, &Shape)) -> Vec<f32> {
    let soft = |from: f32, to: f32, x: f32| { let x = ((x - from) / (to - from)).clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) };
    let its: Vec<u16> = skin.names.iter().map(|n| names.iter().position(|m| m == n).unwrap_or_else(|| { names.push(*n); names.len() - 1 }) as u16).collect();
    hang.par_iter_mut().zip(made).with_min_len(64).map(|(h, p)| {
        let turn = p.x.abs().atan2(-p.y);
        let here = share * soft(WITH_HER[0], WITH_HER[1], p.z) * (1.0 - soft(WITH_HER[2], WITH_HER[3], p.z)) * (1.0 - soft(WITH_HER[4], WITH_HER[5], turn));
        if here <= 0.0 { return 0.0 }
        let Some((t, w)) = body.on(*p, OFF_HER[1]) else { return 0.0 };
        let there = t.iter().zip(w).fold(V3::ZERO, |a, (v, w)| a + skin.made[*v as usize] * w);
        let here = here * (1.0 - soft(OFF_HER[0], OFF_HER[1], (there - *p).norm()));
        let under = mixed(t.map(|v| skin.hang[v as usize]), w).map(|h| if h.1 > 0.0 { (its[h.0 as usize], h.1) } else { (0, 0.0) });
        *h = mixed([*h, under, *h], [1.0 - here, here, 0.0]);
        here
    }).collect()
}

/// Moves the points, and hangs each on the bones of the cloth that lay where it comes to lie. What it was before, if any moved.
fn moved(fit: &Fit, made: &mut Vec<V3>, tris: &[[u32; 3]], hang: &mut Hangs) -> Option<Own> {
    let to: Vec<V3> = made.par_iter().with_min_len(512).map(|p| { let [x, y, z] = fit.moved([p.x, p.y, p.z]); v3(x, y, z) }).collect();
    if to == *made {
        return None;
    }
    let cloth = Body::new(made.len(), tris, made);
    rehung(to, &cloth, made, hang)
}

fn rehung(to: Vec<V3>, cloth: &Body, made: &mut Vec<V3>, hang: &mut Hangs) -> Option<Own> {
    if to == *made {
        return None;
    }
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
/// at full size, 2 when a jacket over a top does, 3 for both. Both while clothes are looked after: a jacket must not change
/// her size. Any thread.
#[unsafe(no_mangle)]
pub extern "system" fn ogc_cloth_full_size() -> i32 {
    3 * i32::from(ON.load(std::sync::atomic::Ordering::Relaxed))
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
    fn a_towel_hem_goes_up_and_its_band_stays() {
        let made: Vec<V3> = (0..72).map(|i| v3((i % 2) as f32 * 0.1, 0.0, 0.3 - (i / 2) as f32 * 0.02)).collect();
        let tris: Vec<[u32; 3]> = (0..35).flat_map(|k| [[2 * k, 2 * k + 1, 2 * k + 2], [2 * k + 1, 2 * k + 3, 2 * k + 2]]).collect();
        let low = made.iter().map(|p| p.z).fold(f32::MAX, f32::min);
        let mut s = Shape { hang: vec![[(0, 0.0); 8]; made.len()], made: made.clone(), tris, ..Default::default() };
        shorten(&mut s, 0.25);
        let now = s.made.iter().map(|p| p.z).fold(f32::MAX, f32::min);
        assert!((now - low - 0.25).abs() < 0.002, "hem {now}");
        assert!(s.made.iter().zip(&made).all(|(a, b)| b.z < BAND || a == b));
        assert!(s.own.as_ref().is_some_and(|o| o.0 == made));
    }

    #[test]
    fn what_is_on_screen_is_said_until_it_is_gone() {
        show([(vec![0x10, 0x20], 0.7)].into_iter());
        assert_eq!((ogc_cloth_size(0x20), ogc_cloth_size(0x30)), (0.7, 1.0));
        show([(vec![0x10, 0x20], 1.0)].into_iter());
        assert_eq!(ogc_cloth_size(0x10), 1.0);
    }
}
