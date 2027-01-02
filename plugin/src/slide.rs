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
/// Over the crotch, m, across which a pair of shorts goes from round both legs to each leg of them round its own.
const FORK: f32 = 0.08;
/// This close to her middle, m, a point of the shorts goes between the two legs: the seam and what is next to it.
const BETWEEN: f32 = 0.09;
/// That far where they part, and only this far from this much below on, so a leg stays round.
const BESIDE: f32 = 0.03;
const BELOW: f32 = 0.10;
/// This close to it, m, their lowest point is where the legs part.
const SEAM: f32 = 0.01;

/// A top: its middle comes down to her navel, at this height of her as made, m; how much of a strap's height is left above
/// its top edge; how far below the navel it goes before it bunches; and how much looser than her it may hang.
const NAVEL: f32 = 0.05;
const STRAP: f32 = 0.12;
const LOWEST: f32 = 0.07;
const LOOSE: f32 = 0.03;

/// How much a top has gone over from its fitted shape to hanging, at `u` of `goes`: nothing up to HUNG_FROM of the way down
/// (vi_body lets go of her breasts at 0.6), all of it from HUNG_TO on.
const HUNG_FROM: f32 = 0.6;
const HUNG_TO: f32 = 0.9;

pub(crate) fn hung(u: f32) -> f32 {
    let way = u * u * (3.0 - 2.0 * u);
    let x = ((way - HUNG_FROM) / (HUNG_TO - HUNG_FROM)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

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

/// The bottoms of hers that can slide, by their points (which tells them apart when her clothes are built anew): whether one is
/// of cloth, and how low it reaches. Of those, the ones a mod has taken off and left undrawn, in the order it did; and the one
/// the mod's hands have now (0: none yet).
#[derive(Default)]
pub struct Bottoms { pub worn: Vec<(usize, u8, bool, f32)>, pub hidden: Vec<usize>, aim: usize }

impl Bottoms {
    /// What lies outermost of those still drawn.
    pub fn outer(&self) -> Option<usize> {
        let shown: Vec<(usize, u8, bool, f32)> = self.worn.iter().filter(|w| !self.hidden.contains(&w.0)).copied().collect();
        outer(&shown, |w| (w.1, w.2, w.3)).map(|i| shown[i].0)
    }

    /// Hands take hold, the garment `amount` down: one coming back up is the last taken off, one going down the outermost.
    fn take(&mut self, amount: f32) {
        self.aim = if amount > 0.5 { self.hidden.last().copied() } else { self.outer() }.unwrap_or(0);
    }

    pub fn wanted(&self, points: usize) -> bool {
        if self.aim != 0 { self.aim == points } else { self.outer() == Some(points) }
    }

    /// 2: the one in her hands is gone (else the outermost). 3: the last one gone is drawn again. 4: all are.
    pub fn change(&mut self, on: i32) {
        match on {
            2 => if let Some(p) = Some(self.aim).filter(|a| *a != 0 && !self.hidden.contains(a) && self.worn.iter().any(|w| w.0 == *a)).or_else(|| self.outer()) { self.hidden.push(p) },
            3 => { self.hidden.pop(); }
            4 => self.hidden.clear(),
            _ => {}
        }
    }

    /// Her clothes are built: what is no longer among them is forgotten.
    pub fn now_worn(&mut self, worn: Vec<(usize, u8, bool, f32)>) {
        self.hidden.retain(|h| worn.iter().any(|w| w.0 == *h));
        if !worn.iter().any(|w| w.0 == self.aim) { self.aim = 0 }
        self.worn = worn;
    }
}

pub static BOTTOMS: std::sync::Mutex<Bottoms> = std::sync::Mutex::new(Bottoms { worn: Vec::new(), hidden: Vec::new(), aim: 0 });

pub fn bottoms() -> std::sync::MutexGuard<'static, Bottoms> {
    BOTTOMS.lock().unwrap_or_else(|e| e.into_inner())
}

/// For Immersive Undress: the waistband is `amount` of the way down, 0 as made to 1 at her ankles. Said on every tick while it
/// holds the skirt. Below 0: let go.
#[unsafe(no_mangle)]
pub extern "system" fn ogc_cloth_slide(amount: f32) {
    if !(amount >= 0.0) { DRIVEN.store(0, Relaxed); return }
    let at = DRIVEN.load(Relaxed);
    if at == 0 || now() - at >= HELD { bottoms().take(amount) }
    DRIVE.store(amount.min(1.0).to_bits(), Relaxed);
    DRIVEN.store(now(), Relaxed);
}

/// The `u` that `goes` turns into `way` of the travel.
pub(crate) fn unsmooth(way: f32) -> f32 {
    0.5 - ((1.0 - 2.0 * way.clamp(0.0, 1.0)).asin() / 3.0).sin()
}

/// Said by the swing each frame a skirt is on its way or down.
pub fn seen() {
    SEEN.store(now(), Relaxed);
}

/// Whether a skirt is off its place now.
pub fn off() -> bool {
    let at = SEEN.load(Relaxed);
    at != 0 && now() - at < 500
}

/// For vi_body: 1 while a skirt is off its place, so that the skin it covers as made is to be drawn.
#[unsafe(no_mangle)]
pub extern "system" fn ogc_cloth_slid() -> i32 {
    (off() || crate::hide::GONE.load(Relaxed)) as i32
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
    /// Which points of her skin are at that height and way around: what is there of the skirt moves as they do.
    by: Vec<[Vec<u32>; AROUND]>,
    travel: f32,
    /// For shorts: how high the legs part as made, and each leg, the one at smaller x first.
    fork: Option<(f32, Box<[Leg; 2]>)>,
    /// For a top: the height of its top edge, and of its lower edge in front.
    top: Option<(f32, f32)>,
}

/// One leg: its middle by height from `low`, and how far it goes from that and by which points, by height and the way around.
#[derive(Clone, Debug)]
struct Leg {
    axis: Vec<[f32; 2]>,
    wall: Vec<[f32; AROUND]>,
    by: Vec<[Vec<u32>; AROUND]>,
}

fn bin(x: f32, y: f32) -> usize {
    ((y.atan2(x) / std::f32::consts::TAU).rem_euclid(1.0) * AROUND as f32) as usize % AROUND
}

impl Slide {
    /// `skin`: all of hers as made, `ids`: which of it without her arms. `middle` and `from`: of the waistband.
    pub fn new(skin: &[V3], ids: impl Iterator<Item = u32>, middle: [f32; 2], from: f32) -> Option<Slide> {
        let mut ids: Vec<u32> = ids.collect();
        ids.sort_unstable();
        ids.dedup();
        let low = ids.iter().map(|v| skin[*v as usize].z).fold(f32::MAX, f32::min);
        if !(from - low > 0.3) { return None }
        let mut wall = vec![[0.0f32; AROUND]; ((from - low + 0.15) / HIGH) as usize + 1];
        let mut by: Vec<[Vec<u32>; AROUND]> = (0..wall.len()).map(|_| Default::default()).collect();
        for v in ids {
            let p = skin[v as usize];
            let (x, y) = (p.x - middle[0], p.y - middle[1]);
            let h = ((p.z - low) / HIGH) as usize;
            // Not what is far out: that is no leg and no hip.
            if h < wall.len() && x.hypot(y) < 0.35 { let k = bin(x, y); wall[h][k] = wall[h][k].max(x.hypot(y)); by[h][k].push(v) }
        }
        Some(Slide { middle, low, wall, by, travel: from - low - ANKLE, fork: None, top: None })
    }

    /// The same for shorts. `worn`: their points as made, whose lowest between the legs is where these part.
    pub fn legs(mut self, skin: &[V3], ids: impl Iterator<Item = u32>, worn: &[V3]) -> Slide {
        let mx = self.middle[0];
        let crotch = worn.iter().filter(|p| (p.x - mx).abs() < SEAM).map(|p| p.z).fold(f32::MAX, f32::min);
        if !(crotch < self.low + self.travel + ANKLE) { return self }
        let mut ids: Vec<u32> = ids.collect();
        ids.sort_unstable();
        ids.dedup();
        let rows = self.wall.len();
        let leg = |side: f32| -> Leg {
            let mine: Vec<(u32, usize, V3)> = ids.iter().filter_map(|v| {
                let p = skin[*v as usize];
                let h = ((p.z - self.low) / HIGH) as usize;
                (h < rows && (p.x - mx) * side > 0.0 && (p.x - mx).hypot(p.y - self.middle[1]) < 0.35).then_some((*v, h, p))
            }).collect();
            // The middle of what is furthest out each way, so that a side with more points does not pull it over.
            let mut ends = vec![[f32::MAX, f32::MIN, f32::MAX, f32::MIN]; rows];
            for (_, h, p) in &mine { let e = &mut ends[*h]; *e = [e[0].min(p.x), e[1].max(p.x), e[2].min(p.y), e[3].max(p.y)] }
            let found: Vec<Option<[f32; 2]>> = ends.iter().map(|e| (e[0] <= e[1]).then(|| [(e[0] + e[1]) / 2.0, (e[2] + e[3]) / 2.0])).collect();
            let axis: Vec<[f32; 2]> = (0..rows).map(|h| (0..rows).find_map(|d| found.get(h + d).copied().flatten().or_else(|| h.checked_sub(d).and_then(|j| found[j]))).unwrap_or(self.middle)).collect();
            let mut wall = vec![[0.0f32; AROUND]; rows];
            let mut by: Vec<[Vec<u32>; AROUND]> = (0..rows).map(|_| Default::default()).collect();
            for (v, h, p) in mine {
                let (x, y) = (p.x - axis[h][0], p.y - axis[h][1]);
                let k = bin(x, y);
                wall[h][k] = wall[h][k].max(x.hypot(y));
                by[h][k].push(v);
            }
            Leg { axis, wall, by }
        };
        self.fork = Some((crotch, Box::new([leg(-1.0), leg(1.0)])));
        self
    }

    /// This is the way of a top: see [`crate::lower`].
    pub fn top(mut self, cup: f32, edge: f32) -> Slide {
        self.top = Some((cup, edge));
        self
    }

    /// A top on its way: down by the height of its cups, so that all of them come to lie under her breasts. What is above
    /// its top edge, the straps, gathers on that edge. It keeps as far off her as it was made, round whatever is there.
    fn goes_under(&self, p: V3, u: f32, cup: f32, edge: f32) -> V3 {
        let travel = ((cup + edge) / 2.0 - NAVEL).max(0.05);
        let to = if p.z > cup { cup - travel + (p.z - cup) * STRAP } else { p.z - travel };
        let floor = NAVEL - LOWEST;
        let to = if to < floor { floor + (to - floor) * BUNCHED } else { to };
        let z = p.z + (to - p.z) * u;
        let (x, y) = (p.x - self.middle[0], p.y - self.middle[1]);
        let r = x.hypot(y).max(1e-3);
        let k = bin(x, y);
        let off = (r - self.wall(&self.wall, p.z, k)).clamp(0.0, LOOSE);
        let there = self.wall(&self.wall, z, k) + OFF;
        let out = (r + (there + off - r) * u).max(self.wall(&self.wall, z, k) + OFF * (u * 8.0).min(1.0));
        V3 { x: self.middle[0] + x * out / r, y: self.middle[1] + y * out / r, z }
    }

    fn row(&self, z: f32) -> usize {
        (((z - self.low) / HIGH).max(0.0) as usize).min(self.wall.len() - 1)
    }

    /// For a point as made: how much it goes with the legs rather than round both, and how much of each of the two.
    fn of_leg(&self, p: V3) -> (f32, [f32; 2]) {
        let soft = |x: f32| { let x = x.clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) };
        let Some((crotch, _)) = &self.fork else { return (0.0, [0.0; 2]) };
        let across = BETWEEN + (BESIDE - BETWEEN) * ((crotch - p.z) / BELOW).clamp(0.0, 1.0);
        let right = soft((p.x - self.middle[0] + across) / (2.0 * across));
        (soft((crotch + FORK - p.z) / FORK), [1.0 - right, right])
    }

    /// How her skin hangs in each place round her, in this pose. `on`: that of each point of it. A place takes from those next to
    /// it, so nothing tears between her legs; one with no skin near takes from further off.
    fn carried(by: &[[Vec<u32>; AROUND]], on: &[Aff]) -> Vec<[Aff; AROUND]> {
        let none = Aff { m: [V3::ZERO; 3], t: V3::ZERO };
        let sums: Vec<[(Aff, f32); AROUND]> = by.iter().map(|row| std::array::from_fn(|k| {
            let mut a = (none, 0.0f32);
            for v in &row[k] { a.0.add(&on[*v as usize], 1.0); a.1 += 1.0 }
            if a.1 > 0.0 { let mut mean = none; mean.add(&a.0, 1.0 / a.1); (mean, 1.0) } else { (none, 0.0) }
        })).collect();
        let rows = sums.len();
        (0..rows).map(|h| std::array::from_fn(|k| {
            for reach in 1..AROUND.max(rows) {
                let mut a = (none, 0.0f32);
                for j in h.saturating_sub(reach)..(h + reach + 1).min(rows) {
                    for d in 0..(2 * reach + 1).min(AROUND) {
                        let (mean, w) = &sums[j][(k + AROUND * 2 + d - reach.min(AROUND / 2)) % AROUND];
                        let w = *w / (1.0 + (j.abs_diff(h) + d.abs_diff(reach)) as f32);
                        a.0.add(mean, w);
                        a.1 += w;
                    }
                }
                if a.1 > 0.0 { let mut mean = none; mean.add(&a.0, 1.0 / a.1); return mean }
            }
            none
        })).collect()
    }

    /// The same between the places, for the point `q` as made.
    fn hangs(&self, carried: &[[Aff; AROUND]], middle: [f32; 2], q: V3) -> Aff {
        let h = ((q.z - self.low) / HIGH - 0.5).clamp(0.0, (carried.len() - 1) as f32);
        let k = ((q.y - middle[1]).atan2(q.x - middle[0]) / std::f32::consts::TAU).rem_euclid(1.0) * AROUND as f32 - 0.5;
        let (h0, up) = (h as usize, h.fract());
        let (k0, side) = ((k.floor() as i32).rem_euclid(AROUND as i32) as usize, k - k.floor());
        let (h1, k1) = ((h0 + 1).min(carried.len() - 1), (k0 + 1) % AROUND);
        let mut a = Aff { m: [V3::ZERO; 3], t: V3::ZERO };
        for (h, k, w) in [(h0, k0, (1.0 - up) * (1.0 - side)), (h0, k1, (1.0 - up) * side), (h1, k0, up * (1.0 - side)), (h1, k1, up * side)] { a.add(&carried[h][k], w) }
        a
    }

    fn wall(&self, of: &[[f32; AROUND]], z: f32, k: usize) -> f32 {
        let h = self.row(z);
        let mut most = 0.0f32;
        for h in h.saturating_sub(1)..(h + 2).min(of.len()) {
            for k in [(k + AROUND - 1) % AROUND, k, (k + 1) % AROUND] { most = most.max(of[h][k]) }
        }
        most
    }

    /// Where a point as made is when it is `u` of the way down, as made.
    pub fn goes(&self, p: V3, u: f32) -> V3 {
        let u = u * u * (3.0 - 2.0 * u);
        if let Some((cup, edge)) = self.top { return self.goes_under(p, u, cup, edge) }
        let (x, y) = (p.x - self.middle[0], p.y - self.middle[1]);
        let r = x.hypot(y).max(1e-3);
        let floor = self.low + ANKLE;
        let mut z = p.z - u * self.travel;
        if z < floor { z = floor + (z - floor) * BUNCHED }
        // Wider where she is, and folds where it lies.
        let folds = if p.z - u * self.travel < floor { 0.02 * (7.0 * y.atan2(x) + 23.0 * p.z).sin() * u } else { 0.0 };
        let out = r.max(self.wall(&self.wall, z, bin(x, y)) + OFF * (u * 8.0).min(1.0)) + folds;
        let Some((_, legs)) = &self.fork else { return V3 { x: self.middle[0] + x * out / r, y: self.middle[1] + y * out / r, z } };
        // Shorts keep their shape: each leg goes down whole along its own leg. Pushed out round the legs point by point they
        // tore apart on the way (her marks of 2027-01-02).
        let (own, share) = self.of_leg(p);
        let mut by = V3::ZERO;
        for (leg, w) in legs.iter().zip(share) {
            let (from, to) = (leg.axis[self.row(p.z)], leg.axis[self.row(z)]);
            by = by + V3 { x: to[0] - from[0], y: to[1] - from[1], z: 0.0 } * w;
        }
        let mut q = V3 { x: p.x, y: p.y, z } + by * own * u;
        // Above where the legs part it still goes round her: pushed out to her between the places, not in steps.
        let (x, y) = (q.x - self.middle[0], q.y - self.middle[1]);
        let r = x.hypot(y).max(1e-3);
        let w = self.between(&self.wall, z, x, y) + OFF * (u * 8.0).min(1.0);
        if own < 1.0 && r < w {
            let k = 1.0 + (w / r - 1.0) * (1.0 - own);
            q.x = self.middle[0] + x * k;
            q.y = self.middle[1] + y * k;
        }
        // And out of her legs, no further than to the skin: the inside of a leg of the shorts went through the other side of the thigh.
        // Which leg and how much of it by where the point has come to, not where it was made.
        let (own, share) = self.of_leg(q);
        for (leg, w) in legs.iter().zip(share) {
            let at = leg.axis[self.row(z)];
            let (x, y) = (q.x - at[0], q.y - at[1]);
            let r = x.hypot(y).max(1e-3);
            let wall = self.between(&leg.wall, z, x, y) + OFF * (u * 8.0).min(1.0);
            if r < wall {
                let k = (wall / r - 1.0) * own * w;
                q.x += x * k;
                q.y += y * k;
            }
        }
        q
    }

    /// How far she goes from the middle at height `z` toward (x, y), between the places.
    fn between(&self, wall: &[[f32; AROUND]], z: f32, x: f32, y: f32) -> f32 {
        let h = ((z - self.low) / HIGH - 0.5).clamp(0.0, (wall.len() - 1) as f32);
        let k = (y.atan2(x) / std::f32::consts::TAU).rem_euclid(1.0) * AROUND as f32 - 0.5;
        let (h0, up, k0, side) = (h as usize, h.fract(), (k.floor() as i32).rem_euclid(AROUND as i32) as usize, k - k.floor());
        let (h1, k1) = ((h0 + 1).min(wall.len() - 1), (k0 + 1) % AROUND);
        // Between the most of those round each place, so that it neither steps nor cuts into her.
        let most = |h: usize, k: usize| self.wall(wall, self.low + (h as f32 + 0.5) * HIGH, k);
        (most(h0, k0) * (1.0 - side) + most(h0, k1) * side) * (1.0 - up) + (most(h1, k0) * (1.0 - side) + most(h1, k1) * side) * up
    }

    /// Sets the ways `out`, as made, of the points `made`, which hang by `hang`, round her whose skin hangs by `on`. Where a
    /// point has got to it moves as her skin there does, hip, thigh or shin, not as where it was made.
    pub fn set(&self, u: f32, on: &[Aff], made: &[V3], hang: impl Fn(usize) -> Aff + Sync, out: &mut [V3]) {
        let take = (u * 6.0).min(1.0);
        let carried = Self::carried(&self.by, on);
        let legs = self.fork.as_ref().map(|(_, l)| [Self::carried(&l[0].by, on), Self::carried(&l[1].by, on)]);
        out.par_iter_mut().zip(made).enumerate().with_min_len(256).for_each(|(v, (o, p))| {
            let a = hang(v);
            let (own, share) = self.of_leg(*p);
            // Where her skin carries a point of the shorts made at `x`: round both legs above where they part, with its leg below.
            let skin = |x: V3| {
                let mut at = self.hangs(&carried, self.middle, x).point(x);
                if own > 0.0 && let (Some(c), Some((_, l))) = (&legs, &self.fork) {
                    let on = (0..2).filter(|k| share[*k] > 0.0).fold(V3::ZERO, |a, k| a + self.hangs(&c[k], l[k].axis[self.row(x.z)], x).point(x) * share[k]);
                    at = at * (1.0 - own) + on * own;
                }
                at
            };
            // A top that has come a little way keeps the shape it was fitted to her with and moves down in it: where the way
            // has it now, less where the way has it before it moves. Only once she is free of it does it go over to its
            // shape as made, which hangs. (Laid as made at once it snapped off her, with gaps over her pressed breasts.)
            if self.top.is_some() {
                let by = |u: f32| a.undo_way(skin(self.goes(*p, u)) - a.point(*p)).filter(|d| d.is_finite() && d.norm() < 1.5);
                if let (Some(d), Some(d0)) = (by(u), by(0.0)) {
                    let w = hung(u);
                    *o = (*o + (d - d0)) * (1.0 - w) + d * w;
                }
                return
            }
            let q = self.goes(*p, u);
            let mut at = skin(q);
            // Shorts set off from where they are, not from where the skin round about would have them: that cut into her thighs.
            if self.fork.is_some() { at = at + (a.point(*p) - skin(*p)) * (1.0 - u * 2.0).max(0.0) }
            let by = at - a.point(*p);
            if let Some(d) = a.undo_way(by).filter(|d| d.is_finite() && d.norm() < 1.5) { *o = *o * (1.0 - take) + d * take }
        });
    }
}

/// Of her bottoms that can slide only the outer one does, or the underwear went down with the shorts over it: by what kind
/// each is, then cloth over what is tight on her skin, and of two alike the one that reaches further down. Layer, `cloth`
/// and how low it reaches.
pub fn outer<T>(all: &[T], low: impl Fn(&T) -> (u8, bool, f32)) -> Option<usize> {
    (0..all.len()).min_by(|a, b| { let (a, b) = (low(&all[*a]), low(&all[*b])); b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.total_cmp(&b.2)) })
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
        let s = Slide::new(&skin, 0..skin.len() as u32, [0.0, 0.0], 0.98).unwrap();
        let waist = v3(0.12, 0.0, 0.98);
        assert!((s.goes(waist, 0.0) - waist).norm() < 0.06);
        // Halfway the waistband is at her hips or below, and not in her.
        let half = s.goes(waist, 0.3);
        assert!(half.z < 0.9 && half.x >= 0.17, "{half:?}");
        let down = s.goes(waist, 1.0);
        assert!(down.z < 0.15 && down.z > 0.05, "{down:?}");
        assert!(s.goes(v3(0.14, 0.0, 0.6), 1.0).z < down.z);
    }

    #[test]
    fn where_it_has_got_to_it_moves_as_her_skin_there_does() {
        let skin = legs();
        let s = Slide::new(&skin, 0..skin.len() as u32, [0.0, 0.0], 0.98).unwrap();
        // Her shins are 20 cm forward, her hips where they were.
        let still = Aff { m: [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)], t: V3::ZERO };
        let on: Vec<Aff> = skin.iter().map(|p| if p.z < 0.5 { Aff { t: v3(0.0, 0.2, 0.0), ..still } } else { still }).collect();
        let waist = [v3(0.12, 0.0, 0.98)];
        for (u, forward) in [(0.2, 0.0), (1.0, 0.2)] {
            let mut out = [V3::ZERO];
            s.set(u, &on, &waist, |_| still, &mut out);
            let at = waist[0] + out[0];
            assert!((at.y - forward).abs() < 0.01, "{u}: {at:?}");
        }
    }

    /// Two legs that part at 0.7 under one pair of hips.
    fn forked() -> Vec<V3> {
        let ring = |cx: f32, r: f32, z: f32| (0..24).map(move |i| { let a = i as f32 / 24.0 * std::f32::consts::TAU; v3(cx + r * a.cos(), r * a.sin(), z) });
        (0..60).flat_map(|h| { let z = h as f32 * 0.02; if z > 0.7 { ring(0.0, 0.17, z).collect::<Vec<_>>() } else { ring(-0.09, 0.07, z).chain(ring(0.09, 0.07, z)).collect() } }).collect()
    }

    #[test]
    fn bottoms_come_off_and_go_back_in_layers() {
        let mut b = Bottoms::default();
        // Underwear of 500 points under pants of 3000.
        b.now_worn(vec![(500, 0, false, -0.1), (3000, 0, true, -0.9)]);
        b.take(0.0);
        assert!(b.wanted(3000) && !b.wanted(500));
        b.change(2);
        b.take(0.0);
        assert!(b.wanted(500) && !b.wanted(3000));
        b.change(2);
        assert_eq!(b.hidden, [3000, 500]);
        // Back: the underwear first, then the pants.
        b.take(1.0);
        assert!(b.wanted(500));
        b.change(3);
        b.take(1.0);
        assert!(b.wanted(3000));
        b.change(3);
        assert!(b.hidden.is_empty());
        b.change(2);
        b.now_worn(vec![(500, 0, false, -0.1)]);
        assert!(b.hidden.is_empty() && b.wanted(500));
    }

    #[test]
    fn only_the_outer_bottom_slides() {
        assert_eq!(outer(&[(1, false, -0.1), (1, false, -0.25)], |l| *l), Some(1));
        assert_eq!(outer(&[(1, false, -0.3), (1, true, -0.2)], |l| *l), Some(1));
        // Short hot pants over long tights.
        assert_eq!(outer(&[(1, false, -0.8), (3, false, -0.1)], |l| *l), Some(1));
        assert_eq!(outer(&[(0, false, -0.1)], |l| *l), Some(0));
        assert_eq!(outer::<(u8, bool, f32)>(&[], |l| *l), None);
    }

    #[test]
    fn shorts_stay_round_each_leg_on_the_way_down() {
        let skin = forked();
        let shorts: Vec<V3> = (0..24).flat_map(|i| { let a = i as f32 / 24.0 * std::f32::consts::TAU; [-0.09f32, 0.09].map(|cx| v3(cx + 0.08 * a.cos(), 0.08 * a.sin(), 0.6)) }).chain([v3(0.0, 0.0, 0.7), v3(0.18, 0.0, 0.9)]).collect();
        let s = Slide::new(&skin, 0..skin.len() as u32, [0.0, 0.0], 0.9).unwrap().legs(&skin, 0..skin.len() as u32, &shorts);
        for p in &shorts[..48] {
            let (q, cx) = (s.goes(*p, 0.5), 0.09f32.copysign(p.x));
            let r = (q.x - cx).hypot(q.y);
            assert!(q.z < p.z && (0.07..0.11).contains(&r), "{p:?} {q:?}");
        }
        // The waistband still goes round both.
        assert!(s.goes(shorts[49], 1.0).x > 0.15);
    }
}
