//! A skirt taken off: it slides down her legs, as wide as they are where it passes, and lies bunched at her ankles. Pressed again
//! it comes up. A test before undressing uses it (key in `run`).
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};

use ogc::math::V3;
use rayon::prelude::*;

use crate::bones::Aff;

/// Whether it is to be down.
pub static ON: AtomicBool = AtomicBool::new(false);

/// Seconds down or up.
const TAKES: f32 = 1.4;
const AROUND: usize = 24;
const HIGH: f32 = 0.03;
/// Off her skin, m.
const OFF: f32 = 0.01;
/// The lowest it goes, above the lowest of her, m, and how much of its height is left there.
const ANKLE: f32 = 0.10;
const BUNCHED: f32 = 0.12;

/// Milliseconds of the clock at which something was last seen not as made.
static SEEN: AtomicU64 = AtomicU64::new(0);

fn now() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1
}

/// How far down a mod says it is, and when it last said so (0: it does not).
static DRIVE: AtomicU32 = AtomicU32::new(0);
static DRIVEN: AtomicU64 = AtomicU64::new(0);
/// A mod that stops saying it lets go of the skirt after this long, ms.
const HELD: u64 = 1000;

/// For Immersive Undress: the waistband is `amount` of the way down, 0 as made to 1 at her ankles. Said on every tick while it
/// holds the skirt. Below 0: let go.
#[unsafe(no_mangle)]
pub extern "system" fn ogc_cloth_slide(amount: f32) {
    if !(amount >= 0.0) { DRIVEN.store(0, Relaxed); return }
    DRIVE.store(amount.min(1.0).to_bits(), Relaxed);
    DRIVEN.store(now(), Relaxed);
}

/// The `u` that `goes` turns into `way` of the travel.
fn unsmooth(way: f32) -> f32 {
    0.5 - ((1.0 - 2.0 * way.clamp(0.0, 1.0)).asin() / 3.0).sin()
}

/// Said by the swing each frame a skirt is on its way or down.
pub fn seen() {
    SEEN.store(now(), Relaxed);
}

/// For vi_body: 1 while a skirt is off its place, so that the skin it covers as made is to be drawn.
#[unsafe(no_mangle)]
pub extern "system" fn ogc_cloth_slid() -> i32 {
    let at = SEEN.load(Relaxed);
    (at != 0 && now() - at < 500) as i32
}

/// `u`, 0 as made to 1 all down, `dt` seconds further.
pub fn next(u: f32, dt: f32) -> f32 {
    let at = DRIVEN.load(Relaxed);
    if at != 0 && now() - at < HELD { return unsmooth(f32::from_bits(DRIVE.load(Relaxed))) }
    let step = dt.clamp(0.0, 0.1) / TAKES;
    if ON.load(Relaxed) { (u + step).min(1.0) } else { (u - step).max(0.0) }
}

#[derive(Clone, Debug)]
pub struct Slide {
    middle: [f32; 2],
    low: f32,
    /// How far she goes from the middle, by height from `low` and the way around.
    wall: Vec<[f32; AROUND]>,
    travel: f32,
}

fn bin(x: f32, y: f32) -> usize {
    ((y.atan2(x) / std::f32::consts::TAU).rem_euclid(1.0) * AROUND as f32) as usize % AROUND
}

impl Slide {
    /// `skin`: hers as made, without her arms. `middle` and `from`: of the waistband.
    pub fn new(skin: impl Iterator<Item = V3> + Clone, middle: [f32; 2], from: f32) -> Option<Slide> {
        let low = skin.clone().map(|p| p.z).fold(f32::MAX, f32::min);
        if !(from - low > 0.3) { return None }
        let mut wall = vec![[0.0f32; AROUND]; ((from - low + 0.15) / HIGH) as usize + 1];
        for p in skin {
            let (x, y) = (p.x - middle[0], p.y - middle[1]);
            let h = ((p.z - low) / HIGH) as usize;
            // Not what is far out: that is no leg and no hip.
            if h < wall.len() && x.hypot(y) < 0.35 { let k = bin(x, y); wall[h][k] = wall[h][k].max(x.hypot(y)) }
        }
        Some(Slide { middle, low, wall, travel: from - low - ANKLE })
    }

    fn wall(&self, z: f32, k: usize) -> f32 {
        let h = (((z - self.low) / HIGH).max(0.0) as usize).min(self.wall.len() - 1);
        let mut most = 0.0f32;
        for h in h.saturating_sub(1)..(h + 2).min(self.wall.len()) {
            for k in [(k + AROUND - 1) % AROUND, k, (k + 1) % AROUND] { most = most.max(self.wall[h][k]) }
        }
        most
    }

    /// Where a point as made is when it is `u` of the way down, as made.
    pub fn goes(&self, p: V3, u: f32) -> V3 {
        let u = u * u * (3.0 - 2.0 * u);
        let (x, y) = (p.x - self.middle[0], p.y - self.middle[1]);
        let r = x.hypot(y).max(1e-3);
        let floor = self.low + ANKLE;
        let mut z = p.z - u * self.travel;
        if z < floor { z = floor + (z - floor) * BUNCHED }
        // Wider where she is, and folds where it lies.
        let folds = if p.z - u * self.travel < floor { 0.02 * (7.0 * y.atan2(x) + 23.0 * p.z).sin() * u } else { 0.0 };
        let out = r.max(self.wall(z, bin(x, y)) + OFF * (u * 8.0).min(1.0)) + folds;
        V3 { x: self.middle[0] + x * out / r, y: self.middle[1] + y * out / r, z }
    }

    /// Sets the ways `out`, as made, of the points `made`, which hang by `hang`, on hips that hang by `hips`.
    pub fn set(&self, u: f32, hips: Aff, made: &[V3], hang: impl Fn(usize) -> Aff + Sync, out: &mut [V3]) {
        let take = (u * 6.0).min(1.0);
        out.par_iter_mut().zip(made).enumerate().with_min_len(256).for_each(|(v, (o, p))| {
            let a = hang(v);
            let by = hips.point(self.goes(*p, u)) - a.point(*p);
            if let Some(d) = a.undo_way(by).filter(|d| d.is_finite() && d.norm() < 1.5) { *o = *o * (1.0 - take) + d * take }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    fn legs() -> Vec<V3> {
        (0..1200).map(|i| {
            let (z, a) = ((i / 24) as f32 * 0.02, (i % 24) as f32 / 24.0 * std::f32::consts::TAU);
            let r = if z > 0.8 { 0.17 } else { 0.11 };
            v3(r * a.cos(), r * a.sin(), z)
        }).collect()
    }

    #[test]
    fn a_mod_says_how_far_down_it_is() {
        for way in [0.0f32, 0.1, 0.5, 0.9, 1.0] {
            let u = unsmooth(way);
            assert!((u * u * (3.0 - 2.0 * u) - way).abs() < 1e-4, "{way} {u}");
        }
        ogc_cloth_slide(0.5);
        assert!((next(0.0, 0.01) - 0.5).abs() < 1e-4);
        ogc_cloth_slide(-1.0);
        assert!(next(0.5, 0.01) < 0.5);
    }

    #[test]
    fn it_goes_down_round_her_hips_to_her_ankles() {
        let skin = legs();
        let s = Slide::new(skin.iter().copied(), [0.0, 0.0], 0.98).unwrap();
        let waist = v3(0.12, 0.0, 0.98);
        assert!((s.goes(waist, 0.0) - waist).norm() < 0.06);
        // Halfway the waistband is at her hips or below, and not in her.
        let half = s.goes(waist, 0.3);
        assert!(half.z < 0.9 && half.x >= 0.17, "{half:?}");
        let down = s.goes(waist, 1.0);
        assert!(down.z < 0.15 && down.z > 0.05, "{down:?}");
        assert!(s.goes(v3(0.14, 0.0, 0.6), 1.0).z < down.z);
    }
}
