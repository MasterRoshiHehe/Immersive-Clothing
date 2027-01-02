//! The straps of a taut suit lie on her skin and never in it (user 2027-01-01). Pulling the front straight, and the straps
//! with it, left the cups' top corners where a strap meets them inside the breast: whatever is inside comes out, as far as
//! just over the skin, and what is next to it comes along so that no kink is left.
use ogc::contact::Body;
use ogc::math::V3;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// As made: from the top of the cups up.
pub const FROM: f32 = 0.26;
/// So far up from there it comes in.
const FADE: f32 = 0.03;
/// Off the skin.
pub const OVER: f32 = 0.0035;
/// The skin is looked for so far from a point.
const REACH: f32 = 0.04;
/// The near mesh is not looked for further out than this.
pub const MOST: f32 = 0.02;
/// So far around, as made, the cloth comes along.
const AROUND: f32 = 0.02;

/// Skin points this near to a point of the strap count for how far the near mesh is out there.
const BY: f32 = 0.015;

/// From here up, as made, it is strap: vi_body dents her breasts under it where it is drawn ([`say`]), so it is not moved
/// off the skin, which would bend it.
pub const STRAP: f32 = 0.32;
/// So often a strap is told of along each side of a face.
const EVERY: f32 = 0.004;
/// What is older than this is not given out: nothing is being worked out.
const STALE: Duration = Duration::from_millis(500);

static SAID: Mutex<Option<(Instant, Vec<[f32; 3]>)>> = Mutex::new(None);

/// Places along the straps of a garment, each between two of its points.
pub fn along(made: &[V3], tris: &[[u32; 3]]) -> Vec<(u32, u32, f32)> {
    let strap = |v: u32| { let p = made[v as usize]; p.z >= STRAP && p.y < 0.0 };
    let mut sides: Vec<(u32, u32)> = tris.iter().flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]).map(|(a, b)| (a.min(b), a.max(b))).filter(|(a, b)| strap(*a) && strap(*b)).collect();
    sides.sort_unstable();
    sides.dedup();
    sides.into_iter().flat_map(|(a, b)| {
        let n = ((made[a as usize] - made[b as usize]).norm() / EVERY).ceil().max(1.0) as usize;
        (0..=n).map(move |k| (a, b, k as f32 / n as f32))
    }).collect()
}

/// Where the straps are drawn now, as made.
pub fn say(places: Vec<[f32; 3]>) {
    *SAID.lock().unwrap_or_else(|e| e.into_inner()) = (!places.is_empty()).then(|| (Instant::now(), places));
}

/// Writes x, y and z of each place along a strap, as bits. Gives the words written, 0 when there is nothing to say or `out`
/// is too short.
///
/// # Safety
/// `out` must be good for `words` words.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogc_cloth_straps(out: *mut u32, words: u32) -> u32 {
    if out.is_null() { return 0 }
    let said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    let Some((when, places)) = said.as_ref() else { return 0 };
    let n = places.len() * 3;
    if when.elapsed() > STALE || n > words as usize { return 0 }
    let out = unsafe { std::slice::from_raw_parts_mut(out, n) };
    out.iter_mut().zip(places.iter().flatten()).for_each(|(o, v)| *o = v.to_bits());
    n as u32
}

/// Where a strap meets the cup both go this much forward and up, as made (user 2027-01-02, with a picture).
const LIFT: V3 = V3 { x: 0.0, y: -0.012, z: 0.012 };

/// The way a point of the suit goes for that, by where it is as made: all of it just over the cups, none in the middle
/// between the breasts and none up by the shoulder.
pub fn lift(p: V3) -> V3 {
    let ease = |t: f32| { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
    if p.y >= 0.0 { return V3::ZERO }
    LIFT * (ease((p.z - 0.27) / 0.055) * ease((0.43 - p.z) / 0.07) * ease((p.x.abs() - 0.04) / 0.04))
}

/// How much of a point is strap that is to lie on her, by where it is as made: none of the cup below, and none up on the
/// shoulder, where it hangs as it did.
pub fn strap(p: V3) -> f32 {
    let ease = |t: f32| { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
    if p.y >= 0.0 { return 0.0 }
    ease((p.z - 0.28) / 0.025) * ease((0.445 - p.z) / 0.02) * ease((p.x.abs() - 0.07) / 0.025)
}

/// The way each point of `points` is to go, in the pose. `made` and `x`: all points of the garment, as made and in the pose.
pub fn out(skin: &Body, (at, short): (&[V3], &[f32]), made: &[V3], points: &[usize], x: &[V3]) -> Vec<V3> {
    let near: Vec<Option<(V3, f32)>> = points.iter().map(|&v| {
        let (on, up, _) = skin.nearest(x[v], REACH)?;
        let out = at.iter().zip(short).filter(|(p, s)| **s > 0.0 && (**p - on).norm2() < BY * BY).fold(0.0f32, |a, (_, s)| a.max(*s)).min(MOST);
        Some((up, (OVER + out - (x[v] - on).dot(up)) * ((made[v].z - FROM) / FADE).clamp(0.0, 1.0) * ((STRAP + 0.01 - made[v].z) / 0.01).clamp(0.0, 1.0)))
    }).collect();
    let short: Vec<(V3, f32)> = points.iter().zip(&near).filter_map(|(&v, n)| n.filter(|n| n.1 > 0.0).map(|n| (made[v], n.1))).collect();
    let mut by = vec![V3::ZERO; x.len()];
    for (&v, n) in points.iter().zip(&near) {
        let Some((up, _)) = n else { continue };
        let far = short.iter().fold(0.0f32, |most, (m, d)| {
            let t = (1.0 - (made[v] - *m).norm() / AROUND).max(0.0);
            most.max(d * t * t * (3.0 - 2.0 * t))
        });
        by[v] = *up * far;
    }
    by
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_strap_goes_forward_and_up_where_it_meets_the_cup() {
        let at = super::lift(ogc::math::v3(0.11, -0.07, 0.345));
        assert!((at.y + 0.012).abs() < 1e-6 && (at.z - 0.012).abs() < 1e-6);
        assert_eq!(super::lift(ogc::math::v3(0.0, -0.07, 0.345)), V3::ZERO);
        assert_eq!(super::lift(ogc::math::v3(0.11, -0.01, 0.44)), V3::ZERO);
    }

    use super::*;
    use ogc::math::v3;

    #[test]
    fn what_is_in_the_skin_comes_out_and_what_is_over_it_stays() {
        let p = [v3(-1.0, 0.0, -1.0), v3(1.0, 0.0, -1.0), v3(0.0, 0.0, 1.0)];
        let skin = Body::new(3, &[[0, 1, 2]], &p);
        let up = skin.nearest(v3(0.0, 0.005, 0.0), 0.04).unwrap().1;
        let made = [v3(0.0, 0.0, 0.3), v3(0.1, 0.0, 0.3)];
        let x = [up * -0.01, up * 0.02 + v3(0.1, 0.0, 0.0)];
        let by = out(&skin, (&p, &[0.0; 3]), &made, &[0, 1], &x);
        assert!(((x[0] + by[0]).dot(up) - OVER).abs() < 1e-4);
        assert_eq!(by[1], V3::ZERO);
    }
}
