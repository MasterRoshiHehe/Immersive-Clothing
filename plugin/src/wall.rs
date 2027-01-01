//! How much room a tight top leaves her skin, as it is drawn now. vi_body's soft layer asks for it, so that her breasts
//! come out as far as the cloth and no farther.

use ogc::math::V3;
use rayon::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How far a face of the top may be from a point of her skin, as made, to lie over it.
const NEAR: f32 = 0.04;
/// How far in and out along the skin's way the top is looked for.
const RAY: (f32, f32) = (-0.015, 0.06);
/// What is older than this is not given out: nothing is being worked out.
const STALE: Duration = Duration::from_millis(500);
/// No top over this point.
pub const NONE: f32 = 1.0;

static ON: AtomicBool = AtomicBool::new(true);
static NEXT: AtomicU32 = AtomicU32::new(1);
static SAID: Mutex<Option<(Instant, u32, Vec<[f32; 4]>)>> = Mutex::new(None);

struct Sample {
    /// Its point of the skin, and that point and the faces over it by their places in `used`.
    point: u32,
    at: u32,
    way: V3,
    faces: Vec<[u32; 3]>,
}

/// The points of her skin under a top, and the faces over each. Points are numbered as all that is worked out: the clothes,
/// the skin, and then the near meshes of clothes.
#[derive(Default)]
pub struct Wall {
    id: u32,
    samples: Vec<Sample>,
    /// The points the samples and their faces lie on: each is placed once.
    used: Vec<u32>,
}

/// How far along `way` from `from` the triangle is.
fn hit(from: V3, way: V3, [a, b, c]: [V3; 3]) -> Option<f32> {
    let (u, v) = (b - a, c - a);
    let p = way.cross(v);
    let det = u.dot(p);
    if det.abs() < 1e-12 { return None }
    let s = from - a;
    let x = s.dot(p) / det;
    let q = s.cross(u);
    let y = way.dot(q) / det;
    (x >= -0.02 && y >= -0.02 && x + y <= 1.02).then(|| v.dot(q) / det)
}

impl Wall {
    /// `made`: all points as made. `skin`: the faces of her trunk. `tops`: the faces of the tops at the chest, of the meshes
    /// that are seen from close by.
    pub fn new(made: &[V3], skin: &[[u32; 3]], tops: &[[u32; 3]]) -> Wall {
        if tops.is_empty() { return Wall::default() }
        let mut ways = vec![V3::ZERO; made.len()];
        for t in skin {
            let [a, b, c] = t.map(|v| made[v as usize]);
            let n = (b - a).cross(c - a);
            t.iter().for_each(|&v| ways[v as usize] += n);
        }
        let mid: Vec<V3> = tops.iter().map(|t| t.iter().fold(V3::ZERO, |a, &v| a + made[v as usize]) / 3.0).collect();
        let found: Vec<(u32, V3, Vec<[u32; 3]>)> = (0..made.len()).into_par_iter().filter_map(|i| {
            let n = ways[i].norm();
            if n <= 0.0 { return None }
            let (at, way) = (made[i], ways[i] / n);
            let faces: Vec<[u32; 3]> = tops.iter().zip(&mid).filter(|(_, m)| (**m - at).norm() < NEAR).map(|(t, _)| *t).collect();
            faces.iter().any(|t| hit(at, way, t.map(|v| made[v as usize])).is_some_and(|d| d > RAY.0 && d < RAY.1)).then_some((i as u32, way, faces))
        }).collect();
        let mut place = vec![u32::MAX; made.len()];
        let mut used = Vec::new();
        let mut of = |v: u32| {
            if place[v as usize] == u32::MAX { place[v as usize] = used.len() as u32; used.push(v) }
            place[v as usize]
        };
        let samples = found.into_iter().map(|(point, way, faces)| Sample { point, at: of(point), way, faces: faces.into_iter().map(|t| t.map(&mut of)).collect() }).collect();
        Wall { id: NEXT.fetch_add(1, Relaxed), samples, used }
    }

    pub fn count(&self) -> usize {
        self.samples.len()
    }

    /// For each sample: its point as made, and the room over it now. `placed`: where a point is now. `turned`: which way a
    /// way out of the skin at a point of it goes now.
    pub fn measure(&self, made: &[V3], placed: impl Fn(usize) -> V3 + Sync, turned: impl Fn(usize, V3) -> V3 + Sync) -> Vec<[f32; 4]> {
        let at: Vec<V3> = self.used.par_iter().with_min_len(512).map(|&v| placed(v as usize)).collect();
        self.samples.par_iter().with_min_len(256).map(|s| {
            let from = at[s.at as usize];
            let way = turned(s.point as usize, s.way);
            let way = way / way.norm().max(1e-6);
            // The innermost of what lies over it.
            let room = s.faces.iter().filter_map(|t| hit(from, way, t.map(|v| at[v as usize]))).filter(|d| *d > RAY.0 && *d < RAY.1).fold(NONE, f32::min);
            let p = made[s.point as usize];
            [p.x, p.y, p.z, room]
        }).collect()
    }

    pub fn say(&self, room: Vec<[f32; 4]>) {
        let said = (ON.load(Relaxed) && !room.is_empty()).then(|| (Instant::now(), self.id, room));
        *SAID.lock().unwrap_or_else(|e| e.into_inner()) = said;
    }
}

pub fn on(on: bool) {
    ON.store(on, Relaxed);
}

pub fn is_on() -> bool {
    ON.load(Relaxed)
}

/// Writes the number of the outfit, and then for each sample x, y, z and the room. Gives the words written, 0 when there is
/// nothing to say or `out` is too short.
///
/// # Safety
/// `out` must be good for `words` words.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogc_cloth_wall(out: *mut u32, words: u32) -> u32 {
    if !ON.load(Relaxed) || out.is_null() { return 0 }
    let said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    let Some((when, id, room)) = said.as_ref() else { return 0 };
    let n = 1 + room.len() * 4;
    if when.elapsed() > STALE || n > words as usize { return 0 }
    let out = unsafe { std::slice::from_raw_parts_mut(out, n) };
    out[0] = *id;
    out[1..].iter_mut().zip(room.iter().flatten()).for_each(|(o, v)| *o = v.to_bits());
    n as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_room_under_a_top_is_given() {
        let p = |x, y, z| ogc::math::v3(x, y, z);
        // A patch of skin facing +z, and a top 8 mm over it.
        let made = [p(0.0, 0.0, 0.0), p(0.02, 0.0, 0.0), p(0.0, 0.02, 0.0), p(-0.01, -0.01, 0.008), p(0.04, -0.01, 0.008), p(-0.01, 0.04, 0.008)];
        let w = Wall::new(&made, &[[0, 1, 2]], &[[3, 4, 5]]);
        assert_eq!(w.count(), 3);
        let room = w.measure(&made, |v| if v > 2 { made[v] - p(0.0, 0.0, 0.003) } else { made[v] }, |_, way| way);
        assert!(room.iter().all(|r| (r[3] - 0.005).abs() < 1e-5), "{room:?}");
        w.say(room);
        let mut out = [0u32; 13];
        assert_eq!(unsafe { ogc_cloth_wall(out.as_mut_ptr(), 13) }, 13);
        on(false);
        assert_eq!(unsafe { ogc_cloth_wall(out.as_mut_ptr(), 13) }, 0);
        on(true);
    }
}
