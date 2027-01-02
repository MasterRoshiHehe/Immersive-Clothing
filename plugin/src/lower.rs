//! A top a mod pulls down: it goes to her navel and hangs round her stomach, still worn. Its straps come off her
//! shoulders and hang with it. Which top: the one vi_body was told to let go of (`vi_body_let_go`), so that her breasts are
//! free of it. How far: `ogc_cloth_lower`, said by the mod; it stays there until the mod says otherwise.
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use ogc::math::V3;

use crate::slide::Slide;

/// The metres of the whole way, as Immersive Undress has them: its middle to her navel.
const TRAVEL: f32 = 0.175;

static AMOUNT: AtomicU32 = AtomicU32::new(0);
/// The drawables vi_body was letting go of while one was down: kept until it is all up, so that vi_body may hold her
/// again before the top has quite arrived.
static LATCH: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// For Immersive Undress: the top is `amount` of the way down, 0 as made to 1 hanging at her navel. Returns 1.
#[unsafe(no_mangle)]
pub extern "system" fn ogc_cloth_lower(amount: f32) -> i32 {
    let amount = if amount >= 0.0 { amount.min(1.0) } else { 0.0 };
    AMOUNT.store(amount.to_bits(), Relaxed);
    if amount == 0.0 { LATCH.lock().unwrap_or_else(|e| e.into_inner()).clear() }
    1
}

pub fn amount() -> f32 {
    f32::from_bits(AMOUNT.load(Relaxed))
}

/// For vi_body, from any thread: how many metres the pulled down top has slid.
#[unsafe(no_mangle)]
pub extern "system" fn ogc_cloth_pulled() -> f32 { amount() * TRAVEL }

#[cfg(windows)]
fn let_go(drawable: usize) -> bool {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    type Ask = extern "system" fn(u64) -> i32;
    let m = unsafe { GetModuleHandleA(c"vi_body.asi".as_ptr().cast()) };
    let at = if m.is_null() { None } else { unsafe { GetProcAddress(m, c"vi_body_let_go_drawable".as_ptr().cast()) } };
    at.is_some_and(|f| unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, Ask>(f) }(drawable as u64) != 0)
}

#[cfg(not(windows))]
fn let_go(drawable: usize) -> bool {
    std::env::var("LETGO").ok().and_then(|v| v.parse().ok()) == Some(drawable)
}

/// Whether a garment of these drawables is the one that is down.
pub fn takes(drawables: &[usize]) -> bool {
    if amount() == 0.0 { return false }
    let mut latch = LATCH.lock().unwrap_or_else(|e| e.into_inner());
    if drawables.iter().any(|d| latch.contains(d)) { return true }
    let yes = drawables.iter().any(|d| let_go(*d));
    if yes { latch.extend_from_slice(drawables) }
    yes
}

/// The height below which `share` of the area of these faces lies.
fn height(made: &[V3], tris: &[[u32; 3]], share: f32, which: impl Fn(V3) -> bool) -> Option<f32> {
    let mut faces: Vec<(f32, f32)> = tris.iter().filter_map(|t| {
        let [a, b, c] = t.map(|v| made[v as usize]);
        let middle = (a + b + c) * (1.0 / 3.0);
        which(middle).then(|| (middle.z, (b - a).cross(c - a).norm()))
    }).collect();
    faces.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut left = faces.iter().map(|f| f.1).sum::<f32>() * share;
    faces.iter().find(|f| { left -= f.1; left <= 0.0 }).or(faces.last()).map(|f| f.0)
}

/// The way down of one top. `skin`: all of hers as made, `ids`: which of it without her arms. `made` and `tris`: the
/// garment's own points and faces.
pub fn way(skin: &[V3], ids: impl Iterator<Item = u32>, made: &[V3], tris: &[[u32; 3]]) -> Option<Slide> {
    if made.is_empty() { return None }
    let (lo, hi) = made.iter().fold((made[0], made[0]), |a, p| (a.0.min(*p), a.1.max(*p)));
    let middle = [(lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0];
    // The top edge of its cups or band: straps hold next to none of its area. Its lower edge in front, where her breasts
    // meet her ribs. Her front is -y.
    let cup = height(made, tris, 0.9, |_| true)?;
    let low = height(made, tris, 0.05, |p| p.y < middle[1])?;
    Some(Slide::new(skin, ids, middle, hi.z + 0.02)?.top(cup, low))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    /// A round tube: points and faces, rings from `from` to `to`.
    fn tube(radius: f32, from: f32, to: f32) -> (Vec<V3>, Vec<[u32; 3]>) {
        let (rows, round) = (((to - from) / 0.02).round() as u32 + 1, 48u32);
        let points = (0..rows * round).map(|i| {
            let a = (i % round) as f32 / round as f32 * std::f32::consts::TAU;
            v3(radius * a.cos(), radius * a.sin(), from + (i / round) as f32 * (to - from) / (rows - 1) as f32)
        }).collect();
        let tris = (0..(rows - 1) * round).flat_map(|i| {
            let (a, b) = (i, i / round * round + (i + 1) % round);
            [[a, b, a + round], [b, b + round, a + round]]
        }).collect();
        (points, tris)
    }

    #[test]
    fn it_ends_under_where_it_was_with_its_straps_on_its_edge_and_outside_her() {
        let (skin, _) = tube(0.13, -0.44, 0.56);
        // As made, she stands round 0 at her hips. A band from 0.18 to 0.30 and a thin strap up to 0.46.
        let (mut made, mut tris) = tube(0.135, 0.18, 0.30);
        let at = made.len() as u32;
        made.extend([v3(0.06, -0.125, 0.30), v3(0.065, -0.125, 0.30), v3(0.06, -0.125, 0.46), v3(0.065, -0.125, 0.46)]);
        tris.extend([[at, at + 1, at + 2], [at + 1, at + 3, at + 2]]);
        let way = way(&skin, 0..skin.len() as u32, &made, &tris).unwrap();
        for p in &made {
            let q = way.goes(*p, 1.0);
            assert!(q.z < 0.13, "{p:?} -> {q:?}");
            assert!(q.z > -0.05, "{p:?} -> {q:?}");
            assert!(q.x.hypot(q.y) > 0.13, "{p:?} -> {q:?}");
            let h = way.goes(*p, 0.5);
            assert!(h.z <= p.z + 1e-5 && h.z >= q.z - 1e-5);
        }
        // The strap lies down on the top edge.
        assert!(way.goes(made[at as usize + 2], 1.0).z - way.goes(made[at as usize], 1.0).z < 0.03);
    }

    #[test]
    fn a_little_way_down_it_keeps_its_fit_and_far_down_it_hangs() {
        let (skin, _) = tube(0.13, -0.44, 0.56);
        let (made, tris) = tube(0.135, 0.18, 0.30);
        let way = way(&skin, 0..skin.len() as u32, &made, &tris).unwrap();
        let one = crate::bones::Aff { m: [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)], t: V3::ZERO };
        let still = vec![one; skin.len()];
        // Pressed 2 cm in towards her middle, as a tight top is over her breasts.
        let fit: Vec<V3> = made.iter().map(|p| v3(-p.x, -p.y, 0.0) * (0.02 / 0.135)).collect();
        let run = |amount: f32| {
            let mut out = fit.clone();
            way.set(crate::slide::unsmooth(amount), &still, &made, |_| one, &mut out);
            out
        };
        for (o, f) in run(0.01).iter().zip(&fit) {
            assert!((*o - *f).norm() < 0.004, "a slip of 2 mm moved a point {}", (*o - *f).norm());
        }
        for (o, f) in run(0.3).iter().zip(&fit) {
            assert!((o.x - f.x).abs() < 0.006 && (o.y - f.y).abs() < 0.006, "still as tight round her: {o:?} {f:?}");
            assert!(o.z < f.z - 0.02, "and further down");
        }
        for (o, p) in run(1.0).iter().zip(&made) {
            assert!((*p + *o).z < 0.13, "all the way down: {p:?} {o:?}");
        }
    }

    #[test]
    fn only_what_was_let_go_of_goes_down_and_stays_chosen_till_it_is_up() {
        unsafe { std::env::set_var("LETGO", "7") }
        ogc_cloth_lower(0.5);
        assert!(takes(&[5, 7]) && !takes(&[8]));
        unsafe { std::env::set_var("LETGO", "0") }
        assert!(takes(&[7]), "held though vi_body has her again");
        ogc_cloth_lower(0.0);
        assert!(!takes(&[7]));
        unsafe { std::env::remove_var("LETGO") }
    }
}
