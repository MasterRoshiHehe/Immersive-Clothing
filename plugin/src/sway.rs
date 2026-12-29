//! Cloth that hangs free swings: it stays behind when the body under it moves, comes after it and settles. Each point does so by
//! itself, on a spring to where its bones and the contact have it, and all of a garment on the same one, so that it moves as one
//! cloth. How far it may, by how free it hangs: not at all at the top, most at the hem, and never on an arm.
//!
//! A test so far: only the garments in `KNOWN` do.
use std::collections::HashMap;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use ogc::contact::Body;
use ogc::math::V3;
use rayon::prelude::*;

use crate::bones::Aff;
use crate::lift::{Lift, Up};
use crate::wear::Shape;

/// How a kind of cloth swings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kind {
    /// Swings a second, and how soon they die down: 1 is without coming back.
    pub often: f32,
    pub calm: f32,
    /// No further than this, in metres.
    pub most: f32,
    /// How high it begins to hang free, as made. `None`: this far below its own top.
    pub from: Option<f32>,
    /// How soon below that it is wholly free.
    pub bend: f32,
    /// Whether all of it goes up when she falls, see `lift`.
    pub lifts: bool,
}

/// Stiff denim: a few cm, and quickly still again.
const JACKET: Kind = Kind { often: 2.0, calm: 0.35, most: 0.045, from: Some(0.32), bend: 1.4, lifts: false };
/// Light, in pleats.
const SKIRT: Kind = Kind { often: 1.6, calm: 0.25, most: 0.060, from: None, bend: 1.2, lifts: true };
const BELT: f32 = 0.05;

/// Points and faces of the mesh worked with: jacketdenim_fr1_007 and skirtpencil_fr1_008.
const KNOWN: [([usize; 2], Kind); 2] = [([5220, 5390], JACKET), ([1902, 1781], SKIRT)];

/// So far off what is under it it stays, m.
const OFF: f32 = 0.003;
/// How free cloth is that lies on something, of what it would be with this much room under it.
const LIES: f32 = 0.25;
const HANGS: f32 = 0.020;
/// Cloth further from her than this hangs over nothing.
const REACH: f32 = 0.15;
/// Right over her skin it stays this far off, and the middle of a face so much less. How deep in her it is looked for, and how often.
const CLEARS: f32 = 0.008;
const MIDDLE: f32 = 0.001;
const DEEP: f32 = 0.04;
const CLOSE: f32 = 0.012;
const ROUNDS: usize = 3;
const WITHIN: f32 = 0.008;
const ALIKE: f32 = 0.2;
/// What lies so near to each other goes in by the same, or a lining would come through.
const TOGETHER: f32 = 0.025;
/// Faster than this no cloth is taken along, m/s, and a frame longer than this is a pause.
const FAST: f32 = 4.0;
const PAUSE: f32 = 0.12;

static ON: AtomicBool = AtomicBool::new(true);
/// It is new: after a fault anywhere clothes are taken on without it, until the game is started again.
static FAULT: AtomicBool = AtomicBool::new(false);

pub fn fault() {
    FAULT.store(true, Relaxed);
}

fn is_on() -> bool {
    ON.load(Relaxed) && !FAULT.load(Relaxed)
}

pub fn on(is: bool) {
    ON.store(is, Relaxed);
}

pub fn kind(s: &Shape) -> Option<Kind> {
    if !is_on() { return None }
    KNOWN.iter().find(|k| k.0 == [s.made.len(), s.tris.len()]).map(|k| k.1)
}

struct Point {
    v: usize,
    /// How free it is, 0 to 1.
    free: f32,
    /// As made: away from her, and how much room there is to what is under it.
    out: V3,
    room: f32,
}

/// The free cloth of one garment.
pub struct Sway {
    kind: Kind,
    points: Vec<Point>,
    hers: Option<Hers>,
    /// Its place among all clothes, and how it goes up.
    mine: Range<usize>,
    lift: Option<Lift>,
}

/// The skin under cloth that lies right over it, and which of her points that is made of. A leg comes forward under it and cloth
/// slides over the rounding of a hip: where it ends up she is not to come through it.
struct Hers {
    skin: Body,
    low: Vec<u32>,
    /// The cloth itself, and then the meshes seen from close by that follow it, by their place among those.
    cloth: Over,
    near: Vec<(usize, Over)>,
}

struct Over {
    /// The points that hang free: which, which way is out as made, how much of it to give to what is next to it, and how far off
    /// her it is to stay.
    points: Vec<(usize, V3, f32, f32)>,
    /// Their faces, and which are next to each other, by place in `points`.
    tris: Vec<[u32; 3]>,
    ring: Vec<Vec<u32>>,
}

impl Over {
    /// `free`: how free a point is, and which way is out there.
    fn new(skin: &Body, made: &[V3], tris: &[[u32; 3]], free: impl Fn(usize) -> Option<(f32, V3)>) -> Over {
        // Some cloth is made to go through her or across, such as what closes a skirt at its top: that stays as it is.
        let lies = |t: &&[u32; 3]| {
            let [a, b, c] = t.map(|v| made[v as usize]);
            let (mid, n) = ((a + b + c) * (1.0 / 3.0), (b - a).cross(c - a).normalized());
            skin.nearest(mid, REACH).is_none_or(|(q, up, _)| (mid - q).dot(up) > -WITHIN && n.dot(up).abs() > ALIKE)
        };
        let tris: Vec<[u32; 3]> = tris.iter().filter(lies).copied().collect();
        let mut seen = vec![false; made.len()];
        tris.iter().flatten().for_each(|v| seen[*v as usize] = true);
        // A little free, a little off: at its top it stays as made.
        let points: Vec<(usize, V3, f32, f32)> = (0..made.len()).filter(|v| seen[*v]).filter_map(|v| {
            let (free, out) = free(v)?;
            let share = soft(free * 20.0);
            (skin.height(made[v], DEEP).is_none_or(|h| h > -WITHIN)).then_some((v, out, 0.5 * share, CLEARS * share))
        }).collect();
        let place: HashMap<u32, u32> = points.iter().enumerate().map(|(i, p)| (p.0 as u32, i as u32)).collect();
        let tris: Vec<[u32; 3]> = tris.iter().filter_map(|t| Some([*place.get(&t[0])?, *place.get(&t[1])?, *place.get(&t[2])?])).collect();
        let mut ring = vec![Vec::new(); points.len()];
        tris.iter().for_each(|t| (0..3).for_each(|k| ring[t[k] as usize].extend([t[(k + 1) % 3], t[(k + 2) % 3]])));
        ring.iter_mut().for_each(|r| { r.sort_unstable(); r.dedup() });
        Over { points, tris, ring }
    }

    /// `body`: her skin in this pose, looked for no further than `deep` away. `hang`: how a point hangs, `x`: where the cloth would
    /// be, as made. What it is to be moved by, as made too.
    fn clear(&self, body: &Body, deep: f32, hang: impl Fn(usize) -> Aff + Sync, x: impl Fn(usize) -> V3 + Sync, mut give: impl FnMut(usize, V3)) {
        let hung: Vec<(Aff, V3, V3)> = self.points.par_iter().with_min_len(256).map(|p| { let a = hang(p.0); (a, a.point(x(p.0)), a.way(p.1).normalized()) }).collect();
        let mut p: Vec<V3> = hung.iter().map(|h| h.1).collect();
        // Hers under the cloth looks the way it does. A hand on her hip looks back at her.
        let lift = |p: V3, up: V3, off: f32| body.nearest(p, deep).and_then(|(q, n, d)| {
            // From within, straight up only: beside an open rim of the skin inside and outside mean nothing.
            let h = (p - q).dot(n);
            (h < off && n.dot(up) > ALIKE && (h > -1e-3 || h < -0.7 * d)).then_some((off - h, n))
        });
        for _ in 0..ROUNDS {
            let mut out: Vec<(f32, V3)> = p.par_iter().zip(&hung).zip(&self.points).with_min_len(64).map(|((p, h), own)| lift(*p, h.2, own.3).unwrap_or((0.0, V3::ZERO))).collect();
            let mid: Vec<Option<(f32, V3)>> = self.tris.par_iter().with_min_len(64).map(|t| {
                let [a, b, c] = t.map(|v| v as usize);
                lift((p[a] + p[b] + p[c]) * (1.0 / 3.0), (hung[a].2 + hung[b].2 + hung[c].2) * (1.0 / 3.0), (self.points[a].3 + self.points[b].3 + self.points[c].3) / 3.0 - MIDDLE)
            }).collect();
            for (t, (h, n)) in self.tris.iter().zip(mid).filter_map(|(t, m)| Some((t, m?))) {
                for v in t.iter().map(|v| *v as usize) { if h > out[v].0 { out[v] = (h, if out[v].0 > 0.0 { out[v].1 } else { n }) } }
            }
            if out.iter().all(|o| o.0 <= 0.0) { break }
            // What is next to it comes along halfway, or it would stick out.
            let ways: Vec<V3> = out.iter().map(|(h, n)| *n * *h).collect();
            p.iter_mut().enumerate().for_each(|(v, p)| {
                let around = self.ring[v].iter().fold(V3::ZERO, |a, o| a + ways[*o as usize]) * (self.points[v].2 / self.ring[v].len().max(1) as f32);
                *p += if around.norm2() > ways[v].norm2() { around } else { ways[v] };
            });
        }
        for ((own, (a, was, _)), p) in self.points.iter().zip(&hung).zip(&p).filter(|x| *x.1 != x.0.1.1) {
            if let Some(d) = a.undo_way(*p - *was).filter(|d| d.is_finite() && d.norm() < 2.0 * DEEP) { give(own.0, d) }
        }
    }
}

fn soft(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

impl Sway {
    /// `mine`: its points in `made`. `tied`: how much a point is held by an arm, or by the game. `under`: all it lies over.
    pub fn new(kind: Kind, made: &[V3], mine: Range<usize>, tied: impl Fn(usize) -> f32 + Sync, under: &Body) -> Option<Sway> {
        let loose: Vec<usize> = mine.clone().filter(|v| tied(*v) < 0.99).collect();
        let (low, high) = loose.iter().fold((f32::MAX, f32::MIN), |a, v| (a.0.min(made[*v].z), a.1.max(made[*v].z)));
        let from = kind.from.unwrap_or(high - BELT);
        if from - low < 0.05 { return None }
        let near: Vec<(V3, f32)> = loose.par_iter().map(|v| {
            let p = made[*v];
            under.nearest(p, REACH).map_or((V3::ZERO, REACH), |(q, n, d)| {
                let h = (p - q).dot(n);
                (if d > 1e-4 { (p - q) * (h.signum() / d) } else { n }, (h - OFF).max(0.0))
            })
        }).collect();
        let points = loose.par_iter().enumerate().filter_map(|(i, &v)| {
            let down = ((from - made[v].z) / (from - low)).clamp(0.0, 1.0);
            let free = down.powf(kind.bend) * soft(1.0 - tied(v));
            if free < 0.01 { return None }
            let (mut out, mut room) = near[i];
            loose.iter().zip(&near).filter(|(o, _)| (made[**o] - made[v]).norm2() < TOGETHER * TOGETHER).for_each(|(_, n)| { out += n.0; room = room.min(n.1) });
            Some(Point { v, free, out: out.normalized(), room })
        }).collect::<Vec<_>>();
        (!points.is_empty()).then_some(Sway { kind, points, hers: None, lift: if kind.lifts { Lift::new(made, mine.clone(), mine.end..made.len()) } else { None }, mine })
    }

    /// `skin`: all of hers as made, `body`: its faces without the arms. `made` and `tris`: of all clothes. `near`: of each mesh seen
    /// from close by its points as made, its faces, and which points of `made` each follows.
    pub fn over<'a>(mut self, skin: &[V3], body: &[[u32; 3]], made: &[V3], tris: &[[u32; 3]], near: impl Iterator<Item = (&'a [V3], &'a [[u32; 3]], &'a [([u32; 3], [f32; 3])])>) -> Sway {
        let (lo, hi) = self.points.iter().map(|p| made[p.v]).fold((made[self.points[0].v], made[self.points[0].v]), |a, p| (a.0.min(p), a.1.max(p)));
        let room = V3 { x: REACH, y: REACH, z: REACH };
        let (lo, hi) = (lo - room, hi + room);
        let close = |v: u32| { let p = skin[v as usize]; p.max(lo) == p && p.min(hi) == p };
        let mut at = HashMap::new();
        let mut low = Vec::new();
        let faces: Vec<[u32; 3]> = body.iter().filter(|t| t.iter().all(|v| close(*v))).map(|t| t.map(|v| *at.entry(v).or_insert_with(|| { low.push(v); low.len() as u32 - 1 }))).collect();
        if faces.is_empty() { return self }
        let skin = Body::new(low.len(), &faces, &low.iter().map(|v| skin[*v as usize]).collect::<Vec<_>>());
        let place: HashMap<usize, &Point> = self.points.iter().map(|p| (p.v, p)).collect();
        let cloth = Over::new(&skin, made, tris, |v| place.get(&v).map(|p| (p.free, p.out)));
        let near = near.enumerate().filter_map(|(i, (made, tris, of))| {
            let over = Over::new(&skin, made, tris, |v| {
                let (free, out) = of[v].0.iter().zip(of[v].1).filter(|o| o.1 > 0.0).filter_map(|(o, w)| Some((place.get(&(*o as usize))?, w))).fold((0.0, V3::ZERO), |a, (p, w)| (a.0 + p.free * w, a.1 + p.out * w));
                (free >= 0.01).then(|| (free, out.normalized()))
            });
            (!over.points.is_empty()).then_some((i, over))
        }).collect();
        self.hers = Some(Hers { skin, low, cloth, near });
        self
    }

    /// Takes what hangs free out of her skin. `skin`: hers in this pose, `x`: where the clothes would be, as made; `by`: what is
    /// added to that, as made too. Her skin in this pose, for the meshes that follow.
    pub fn clear(&self, hang: &[Aff], skin: &[V3], x: impl Fn(usize) -> V3 + Sync, by: &mut [V3]) -> Option<Body> {
        let o = self.hers.as_ref()?;
        let mut body = o.skin.clone();
        body.set(&o.low.iter().map(|v| skin[*v as usize]).collect::<Vec<_>>());
        let was = by.to_vec();
        o.cloth.clear(&body, DEEP, |v| hang[v], |v| x(v) + was[v], |v, d| by[v] += d);
        Some(body)
    }

    /// The same for the `i`th mesh seen from close by, after it came along: it was not wholly alike before.
    pub fn clear_near(&self, i: usize, body: &Body, hang: impl Fn(usize) -> Aff + Sync, made: &[V3], by: &mut [V3]) {
        let Some((_, o)) = self.hers.as_ref().and_then(|h| h.near.iter().find(|n| n.0 == i)) else { return };
        let was = by.to_vec();
        o.clear(body, CLOSE, hang, |v| made[v] + was[v], |v, d| by[v] += d);
    }

    /// Goes up with the air when she falls, last of all. `fall`: how fast, m/s. `made`, `hang` and `out` are of all clothes, and
    /// `near` the same of each mesh seen from close by, with which points of `made` each of its points follows.
    pub fn lift<'a>(&self, x: &mut Swing, fall: f32, dt: f32, made: &[V3], hang: &[Aff], out: &mut [V3], near: impl Iterator<Item = (&'a [V3], usize, Box<dyn Fn(usize) -> Aff + Sync + 'a>, &'a mut [V3])>) {
        let Some(l) = &self.lift else { return };
        if !is_on() { x.1 = Up::default(); return }
        x.1.go_with(fall, l.upright(hang), dt.min(PAUSE));
        if !x.1.is() { return }
        let bent = l.bend(&x.1, hang);
        let r = self.mine.clone();
        bent.add(&made[r.clone()], |v| hang[r.start + v], &mut out[r.clone()]);
        near.filter(|n| r.contains(&n.1)).for_each(|(made, _, hang, out)| bent.add(made, hang, out));
    }

    /// Whether this point is of a garment that goes up.
    pub fn lifts_at(&self, v: usize) -> bool {
        self.lift.is_some() && self.mine.contains(&v)
    }

    /// How long the part is that goes up, cm.
    pub fn lifts(&self) -> Option<f32> {
        self.lift.as_ref().map(Lift::long)
    }

    /// How many of its points swing, and how many cm the middle one of the freest tenth may go in.
    pub fn count(&self) -> (usize, f32) {
        let mut r: Vec<f32> = self.points.iter().filter(|p| p.free > 0.8).map(|p| p.room * 100.0).collect();
        r.sort_by(f32::total_cmp);
        (self.points.len(), r.get(r.len() / 2).copied().unwrap_or(0.0))
    }
}

/// One garment's swing: of each point how far it is from where it hangs, how fast that changes, where that was and how fast it went.
#[derive(Default)]
pub struct Swing(Vec<[V3; 4]>, Up);

/// What a spring makes of a way and a speed in `h` seconds, without any force: exact, so that it never runs away.
fn spring(k: &Kind, h: f32) -> [f32; 4] {
    let w = k.often * std::f32::consts::TAU;
    let (d, r) = (k.calm * w, w * (1.0 - k.calm * k.calm).sqrt());
    let (e, s, c) = ((-d * h).exp(), (r * h).sin() / r, (r * h).cos());
    [e * (c + d * s), e * s, -e * w * w * s, e * (c - d * s)]
}

impl Swing {
    /// How far up it is, 0 to 1, and how upright her hips are, 1 to -1.
    pub fn up(&self) -> (f32, f32) {
        (self.1.u, self.1.upright)
    }

    /// The same after a cut: only that is kept.
    pub fn anew(&self) -> Swing {
        Swing(Vec::new(), self.1)
    }

    /// `hang`: how each point hangs on its bones, `game`: where, `moved`: how far contact has it from there. Adds the ways, as made.
    pub fn go(&mut self, s: &Sway, hang: &[Aff], game: &[V3], moved: &[V3], dt: f32, out: &mut [V3]) {
        if !is_on() { self.0.clear(); return }
        let new = self.0.len() != s.points.len() || !(1e-4..PAUSE).contains(&dt);
        if new { self.0 = s.points.iter().map(|p| [V3::ZERO, V3::ZERO, game[p.v], V3::ZERO]).collect() }
        let dt = if new { 1.0 } else { dt };
        let [a, b, c, d] = spring(&s.kind, dt);
        // As far as her own weight would draw it out, turned from how it was made: she bends, and it hangs down.
        let fall = 9.81 / (s.kind.often * std::f32::consts::TAU).powi(2);
        let ways: Vec<V3> = self.0.par_iter_mut().zip(&s.points).with_min_len(512).map(|(x, p)| {
            let (now, m) = (game[p.v], &hang[p.v]);
            if !new {
                let mut speed = (now - x[2]) * (1.0 / dt);
                if speed.norm() > FAST { speed = V3::ZERO; x[3] = V3::ZERO }
                x[1] -= speed - x[3];
                (x[0], x[1]) = (x[0] * a + x[1] * b, x[0] * c + x[1] * d);
                (x[2], x[3]) = (now, speed);
                if !x[0].is_finite() || !x[1].is_finite() { *x = [V3::ZERO, V3::ZERO, now, V3::ZERO] }
            }
            let down = m.way(V3 { x: 0.0, y: 0.0, z: -1.0 }).normalized();
            let way = x[0] + (V3 { x: 0.0, y: 0.0, z: -1.0 } - down) * fall;
            // Contact has used up as much of the room as it moved the cloth. What lies on her is held there: it would slide over
            // her breast and into the rounding.
            let (n, room) = (m.way(p.out).normalized(), (p.room - moved[p.v].norm()).max(0.0));
            let free = p.free * (LIES + (1.0 - LIES) * soft(room / HANGS));
            let mut way = way * (free / (1.0 + way.norm2() / (s.kind.most * s.kind.most)).sqrt());
            let deep = -way.dot(n) - room;
            if deep > 0.0 { way += n * deep }
            m.undo_way(way).filter(|w| w.is_finite()).unwrap_or(V3::ZERO)
        }).collect();
        s.points.iter().zip(ways).for_each(|(p, w)| out[p.v] = out[p.v] + w);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    fn still() -> Aff { Aff { m: [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)], t: V3::ZERO } }

    /// A curtain in front of a wall, 25 mm off it, its top at 0.3.
    fn curtain() -> (Vec<V3>, Sway) {
        let wall = [v3(-1.0, 0.0, -1.0), v3(1.0, 0.0, -1.0), v3(0.0, 0.0, 2.0)];
        let made: Vec<V3> = (0..31).map(|i| v3(0.0, -0.025, 0.3 - i as f32 * 0.01)).collect();
        let s = Sway::new(JACKET, &made, 0..31, |_| 0.0, &Body::new(3, &[[0, 1, 2]], &wall)).unwrap();
        (made, s)
    }

    fn run(dt: f32, seconds: f32, move_to: impl Fn(f32) -> V3) -> Vec<V3> {
        let (made, s) = curtain();
        let mut w = Swing::default();
        (0..(seconds / dt) as usize).map(|i| {
            let by = move_to(i as f32 * dt);
            let mut out = vec![V3::ZERO; made.len()];
            w.go(&s, &vec![still(); made.len()], &made.iter().map(|p| *p + by).collect::<Vec<_>>(), &vec![V3::ZERO; made.len()], dt, &mut out);
            assert!(out[0].norm() < 0.01 && out[30].norm() <= JACKET.most);
            out[30]
        }).collect()
    }

    #[test]
    fn the_hem_stays_behind_comes_after_and_settles() {
        for dt in [0.008, 0.033] {
            // 10 cm to the side in 0.2 s.
            let x = run(dt, 2.0, |t| v3((t / 0.2).min(1.0) * 0.1, 0.0, 0.0));
            let (least, most) = x.iter().fold((0.0f32, 0.0f32), |a, p| (a.0.min(p.x), a.1.max(p.x)));
            assert!(least < -0.015 && most > 0.004, "{dt}: {least} {most}");
            assert!(x[(1.3 / dt) as usize..].iter().all(|p| p.norm() < 0.002), "{dt}: not still in time");
        }
    }

    #[test]
    fn it_never_goes_into_what_is_under_it_and_stands_when_she_does() {
        let x = run(0.016, 2.0, |t| v3(0.0, -0.1 * (t * 9.0).sin(), 0.0));
        let (deep, out) = x.iter().fold((0.0f32, 0.0f32), |a, p| (a.0.max(p.y), a.1.min(p.y)));
        assert!(deep <= 0.0221 && out < -0.02, "{deep} {out}");
        assert!(run(0.016, 1.0, |_| V3::ZERO).iter().all(|p| *p == V3::ZERO));
    }

    #[test]
    fn a_jump_and_a_pause_do_not_throw_it() {
        let x = run(0.016, 1.0, |t| v3(if t > 0.5 { 3.0 } else { 0.0 }, 0.0, 0.0));
        assert!(x.iter().all(|p| p.norm() < 1e-4));
        let (made, s) = curtain();
        let mut w = Swing::default();
        for (dt, x) in [(0.016, 0.0), (0.016, 0.02), (0.5, 0.3), (0.016, 0.3)] {
            let mut out = vec![V3::ZERO; made.len()];
            w.go(&s, &vec![still(); made.len()], &made.iter().map(|p| *p + v3(x, 0.0, 0.0)).collect::<Vec<_>>(), &vec![V3::ZERO; made.len()], dt, &mut out);
            if x == 0.3 { assert!(out[30].norm() < 1e-4) }
        }
    }
}
