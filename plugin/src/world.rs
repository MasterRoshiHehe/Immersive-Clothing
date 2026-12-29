//! How a person goes through the world, seen from herself. Her bones are only known in her own space, where she never leaves
//! her place and never turns: cloth that hangs on her would not know that she starts, stops or turns.
use std::f32::consts::{PI, TAU};

use ogc::math::V3;

/// Where she is in the world, and how far the axes of her bones are turned against it, as an angle around the upward one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub turn: f32,
}

/// Her own way and turn, as seen in the space of her bones, where she looks along y: m/s, and radians a second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Goes {
    pub v: V3,
    pub w: f32,
}

impl Goes {
    /// How fast what is at `p` goes because of it.
    pub fn at(&self, p: V3) -> V3 {
        V3 { x: self.v.x - self.w * p.y, y: self.v.y + self.w * p.x, z: 0.0 }
    }
}

/// The frames are not taken at even times, and a wrong time is a wrong speed.
const SMOOTH: f32 = 0.08;
/// Faster than this no one goes or turns: she was put elsewhere.
const FAST: f32 = 60.0;
const SPINS: f32 = 25.0;
const PAUSE: f32 = 0.2;
/// Nothing tugs harder at cloth than this, m/s2.
const TUGS: f32 = 30.0;

#[derive(Clone, Copy, Debug, Default)]
pub struct Moves {
    last: Option<Place>,
    /// In the world, and how fast she turns.
    v: [f32; 2],
    w: f32,
    turn: f32,
}

/// From one turn to another, the short way.
pub fn between(a: f32, b: f32) -> f32 {
    (b - a + PI).rem_euclid(TAU) - PI
}

/// How the axes of her bones are turned against her own in the world: by a whole number of quarters, which one is found out.
#[derive(Clone, Debug, Default)]
pub struct Axes {
    seen: Vec<f32>,
    pub by: Option<f32>,
}

const LOOKS: usize = 12;
/// All of them within this much of the same quarter, or it is not known.
const SURE: f32 = 0.35;

impl Axes {
    pub fn open(&self) -> bool {
        self.seen.len() < LOOKS
    }

    /// One look: the way between two of her bones in the world and in their own space, and how she is turned. True when it is
    /// done.
    pub fn look(&mut self, world: f32, own: f32, turn: f32) -> bool {
        self.seen.push(between(own + turn, world));
        if self.open() { return false }
        let quarter = (self.seen[0] / (PI / 2.0)).round() * PI / 2.0;
        self.by = self.seen.iter().all(|s| between(quarter, *s).abs() < SURE).then_some(quarter);
        true
    }
}

impl Moves {
    /// `None`: not known, or in a car.
    pub fn next(&mut self, place: Option<Place>, dt: f32) -> Goes {
        let share = 1.0 - (-dt.min(PAUSE) / SMOOTH).exp();
        // What is not known comes to rest: at once would be a tug.
        let Some(p) = place else {
            self.last = None;
            (self.v, self.w) = (self.v.map(|v| v * (1.0 - share)), self.w * (1.0 - share));
            return self.seen()
        };
        self.turn = p.turn;
        if dt > PAUSE { self.last = Some(p) }
        if dt > 1e-3 && let Some(o) = self.last.replace(p) {
            let v = [((p.x - o.x) as f32) / dt, ((p.y - o.y) as f32) / dt];
            let w = between(o.turn, p.turn) / dt;
            if v[0].hypot(v[1]) > FAST || w.abs() > SPINS || dt > PAUSE { return self.seen() }
            let by = [(v[0] - self.v[0]) * share, (v[1] - self.v[1]) * share];
            let less = (TUGS * dt / by[0].hypot(by[1]).max(1e-6)).min(1.0);
            (self.v[0], self.v[1]) = (self.v[0] + by[0] * less, self.v[1] + by[1] * less);
            self.w += (w - self.w) * share;
        } else { self.last = Some(p) }
        self.seen()
    }

    fn seen(&self) -> Goes {
        let (s, c) = self.turn.sin_cos();
        Goes { v: V3 { x: c * self.v[0] + s * self.v[1], y: c * self.v[1] - s * self.v[0], z: 0.0 }, w: self.w }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_axes_are_found_or_not_used() {
        let mut a = Axes::default();
        for i in 0..LOOKS { a.look(0.3 + 0.1 * i as f32 + PI, 0.25, 0.1 * i as f32); }
        assert!(between(a.by.unwrap(), PI).abs() < 1e-3 && !a.open());
        let mut a = Axes::default();
        for i in 0..LOOKS { a.look(i as f32, 0.0, 0.0); }
        assert_eq!(a.by, None);
    }

    #[test]
    fn her_way_is_seen_from_herself_and_a_jump_is_none() {
        let (mut m, dt) = (Moves::default(), 1.0 / 30.0);
        let mut g = Goes::default();
        // To the east, with her own x to the north: to her own right hand, which is -y.
        for i in 0..40 { g = m.next(Some(Place { x: 4000.0 + 3.0 * f64::from(i) / 30.0, y: 0.0, turn: PI / 2.0 }), dt) }
        assert!((g.v - V3 { x: 0.0, y: -3.0, z: 0.0 }).norm() < 0.02, "{g:?}");
        let was = g;
        assert_eq!(m.next(Some(Place { x: 0.0, y: 0.0, turn: PI / 2.0 }), dt), was);
        for i in 0..40 { g = m.next(Some(Place { x: 0.0, y: 0.0, turn: 3.0 + 0.1 * i as f32 }), dt) }
        assert!((g.w - 3.0).abs() < 0.05 && g.at(V3 { x: 0.0, y: -0.2, z: 0.0 }).x > 0.5, "{g:?}");
        for _ in 0..40 { g = m.next(None, dt) }
        assert!(g.w.abs() < 0.01 && g.v.norm() < 0.01);
    }
}
