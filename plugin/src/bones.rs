//! Bones: where they are now, and where they were when skin and clothes were made around them.
use std::collections::HashMap;

use ogc::math::{V3, v3};

use crate::mem::{bytes, pointer, read};

/// A turn (x, y, z, w), a place and a size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trs {
    pub q: [f32; 4],
    pub t: V3,
    pub s: V3,
}

/// Columns of a 3x3 matrix, and a move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aff {
    pub m: [V3; 3],
    pub t: V3,
}

impl Aff {
    pub const ZERO: Aff = Aff { m: [V3::ZERO; 3], t: V3::ZERO };

    pub fn point(&self, p: V3) -> V3 {
        self.way(p) + self.t
    }

    pub fn way(&self, p: V3) -> V3 {
        self.m[0] * p.x + self.m[1] * p.y + self.m[2] * p.z
    }

    /// First `o`, then this.
    pub fn after(&self, o: &Aff) -> Aff {
        Aff { m: o.m.map(|c| self.way(c)), t: self.point(o.t) }
    }

    pub fn add(&mut self, o: &Aff, w: f32) {
        (0..3).for_each(|k| self.m[k] += o.m[k] * w);
        self.t += o.t * w;
    }

    pub fn det(&self) -> f32 {
        self.m[0].dot(self.m[1].cross(self.m[2]))
    }

    /// The 3x3 part turned back. `None` when it flattens what it moves.
    pub fn undo_way(&self, p: V3) -> Option<V3> {
        let d = self.det();
        let [a, b, c] = self.m;
        (d.abs() > 1e-3).then(|| v3(p.dot(b.cross(c)), p.dot(c.cross(a)), p.dot(a.cross(b))) / d)
    }

    pub fn inverse(&self) -> Option<Aff> {
        let m = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)].map(|e| self.undo_way(e));
        let i = Aff { m: [m[0]?, m[1]?, m[2]?], t: V3::ZERO };
        Some(Aff { t: -i.way(self.t), ..i })
    }

    /// Largest distance between where the two take points of a box of 1 m around the origin.
    pub fn differs(&self, o: &Aff) -> f32 {
        (self.t - o.t).norm() + (0..3).map(|k| (self.m[k] - o.m[k]).norm()).fold(0.0, f32::max)
    }
}

impl Trs {
    pub fn new(v: &[f32]) -> Option<Trs> {
        let s = Trs { q: [v[0], v[1], v[2], v[3]], t: v3(v[4], v[5], v[6]), s: v3(v[8], v[9], v[10]) };
        let n: f32 = s.q.iter().map(|v| v * v).sum();
        ((0.9..1.1).contains(&n) && s.t.is_finite() && s.t.norm() < 100.0 && s.s.is_finite() && s.s.norm() < 100.0).then_some(s)
    }

    pub fn matrix(&self) -> Aff {
        let [x, y, z, w] = self.q;
        let n = 2.0 / (x * x + y * y + z * z + w * w);
        Aff {
            m: [
                v3(1.0 - n * (y * y + z * z), n * (x * y + z * w), n * (x * z - y * w)) * self.s.x,
                v3(n * (x * y - z * w), 1.0 - n * (x * x + z * z), n * (y * z + x * w)) * self.s.y,
                v3(n * (x * z + y * w), n * (y * z - x * w), 1.0 - n * (x * x + y * y)) * self.s.z,
            ],
            t: self.t,
        }
    }

    /// A matrix without shear as turn, place and size.
    pub fn of(a: &Aff) -> Trs {
        let mut s = v3(a.m[0].norm(), a.m[1].norm(), a.m[2].norm());
        if a.det() < 0.0 {
            s.z = -s.z;
        }
        let [c0, c1, c2] = [a.m[0] / s.x, a.m[1] / s.y, a.m[2] / s.z];
        let trace = c0.x + c1.y + c2.z;
        let q = if trace > 0.0 {
            let k = (trace + 1.0).sqrt() * 2.0;
            [(c1.z - c2.y) / k, (c2.x - c0.z) / k, (c0.y - c1.x) / k, k / 4.0]
        } else if c0.x > c1.y && c0.x > c2.z {
            let k = (1.0 + c0.x - c1.y - c2.z).sqrt() * 2.0;
            [k / 4.0, (c1.x + c0.y) / k, (c2.x + c0.z) / k, (c1.z - c2.y) / k]
        } else if c1.y > c2.z {
            let k = (1.0 + c1.y - c0.x - c2.z).sqrt() * 2.0;
            [(c1.x + c0.y) / k, k / 4.0, (c2.y + c1.z) / k, (c2.x - c0.z) / k]
        } else {
            let k = (1.0 + c2.z - c0.x - c1.y).sqrt() * 2.0;
            [(c2.x + c0.z) / k, (c2.y + c1.z) / k, k / 4.0, (c0.y - c1.x) / k]
        };
        Trs { q, t: a.t, s }
    }

    /// `u` of the way to `o`.
    pub fn toward(&self, o: &Trs, u: f32) -> Trs {
        let dot: f32 = self.q.iter().zip(&o.q).map(|(a, b)| a * b).sum();
        let (side, dot) = (if dot < 0.0 { -1.0 } else { 1.0 }, dot.abs().min(1.0));
        let angle = dot.acos();
        let (a, b) = if angle < 1e-3 { (1.0 - u, u) } else { (((1.0 - u) * angle).sin() / angle.sin(), (u * angle).sin() / angle.sin()) };
        let mut q = [0.0; 4];
        (0..4).for_each(|k| q[k] = self.q[k] * a + o.q[k] * b * side);
        Trs { q, t: self.t + (o.t - self.t) * u, s: self.s + (o.s - self.s) * u }
    }
}

/// The game's hash of a name, letter by letter.
pub const fn joaat(name: &str) -> u32 {
    let (b, mut h, mut i) = (name.as_bytes(), 0u32, 0);
    while i < b.len() {
        h = h.wrapping_add(b[i].to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// A bone as made: the bone it hangs on, and its place there.
#[derive(Clone, Copy, Debug)]
pub struct Made {
    pub parent: Option<u32>,
    pub local: Trs,
}

const RECORD: usize = 0x50;

/// The records of a skeleton: a list the person has, or one of those that come with a garment. Both are laid out alike:
/// +0x28 the records, +0x40 the number of each one's parent, +0x70 how many. A record holds turn, place, name, size,
/// and the name of its parent where that is in another list.
pub fn records(at: usize, count: Option<usize>) -> Option<Vec<(u32, Made)>> {
    let n = count.or_else(|| read::<u16>(at + 0x70).map(usize::from)).filter(|n| (1..=2048).contains(n))?;
    let all = bytes(pointer(at + 0x28)?, n * RECORD)?;
    let parents = bytes(pointer(at + 0x40)?, n * 2)?;
    let word = |i: usize, o: usize| u32::from_le_bytes(all[i * RECORD + o..i * RECORD + o + 4].try_into().unwrap());
    (0..n)
        .map(|i| {
            let mut v = [0.0; 11];
            (0..7).for_each(|k| v[k] = f32::from_bits(word(i, 4 * k)));
            (0..3).for_each(|k| v[8 + k] = f32::from_bits(word(i, 0x20 + 4 * k)));
            let up = i16::from_le_bytes([parents[2 * i], parents[2 * i + 1]]);
            let parent = if up >= 0 && (up as usize) < i { Some(word(up as usize, 0x1C)) } else { Some(word(i, 0x2C)).filter(|p| *p != 0) };
            Some((word(i, 0x1C), Made { parent, local: Trs::new(&v)? }))
        })
        .collect()
}

/// The blocks of memory a list of records is made of, for a copy of it.
pub fn blocks(at: usize, take: &mut dyn FnMut(usize, usize)) {
    let Some(n) = read::<u16>(at + 0x70).map(usize::from).filter(|n| (1..=2048).contains(n)) else { return };
    take(at, 0x80);
    for (o, size) in [(0x28, RECORD), (0x30, 64), (0x40, 2)] {
        if let Some(list) = pointer(at + o) { take(list, n * size) }
    }
}

/// How far the records are from the matrices +0x30 of the same list, which undo each bone's place as made in the space of
/// the whole. `None` when something cannot be read.
pub fn check(at: usize, all: &[(u32, Made)], rest: &Rest) -> Option<f32> {
    let list = pointer(at + 0x30)?;
    let mut off = 0.0f32;
    for (i, (name, _)) in all.iter().enumerate() {
        let m = read::<[f32; 16]>(list + 64 * i)?;
        let c = |k: usize| v3(m[4 * k], m[4 * k + 1], m[4 * k + 2]);
        off = off.max(rest.whole(*name)?.inverse()?.differs(&Aff { m: [c(0), c(1), c(2)], t: c(3) }));
    }
    Some(off)
}

/// Bones as made, by name.
#[derive(Clone, Debug, Default)]
pub struct Rest(pub HashMap<u32, Made>);

impl Rest {
    /// In the space of the person. `None` when it hangs on a bone that is not known.
    pub fn whole(&self, name: u32) -> Option<Aff> {
        let mut made = self.0.get(&name)?;
        let mut a = made.local.matrix();
        for _ in 0..64 {
            let Some(up) = made.parent else { return Some(a) };
            made = self.0.get(&up)?;
            a = made.local.matrix().after(&a);
        }
        None
    }

    /// Whether a bone is one of these or hangs on such, by way of others too.
    pub fn below(&self, name: u32, of: &[u32]) -> bool {
        std::iter::successors(Some(name), |n| self.0.get(n)?.parent).take(64).any(|n| of.contains(&n))
    }
}

/// How a person's skeleton is laid out (as in VICBBE's `jiggle.rs`, GPL-3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skeleton {
    pub at: usize,
    pub data: usize,
    pub own: usize,
    places: usize,
    slots: usize,
}

impl Skeleton {
    pub fn read(at: usize) -> Option<Skeleton> {
        let slots = read::<i32>(at + 0x1D8).filter(|n| (1..=4096).contains(n))? as usize;
        let own = read::<i32>(at + 0x1D0).filter(|n| (1..=4096).contains(n))? as usize;
        Some(Skeleton { at, data: pointer(at + 0x18)?, own, places: pointer(at)?, slots })
    }

    /// The slot of a bone in the lists of places.
    pub fn slot(&self, bone: i32) -> Option<usize> {
        let at = self.places + self.slots * 0x60 + 0x30 + usize::try_from(bone).ok()? * 2;
        read::<i16>(at).filter(|s| *s >= 0 && (*s as usize) < self.slots).map(|s| s as usize)
    }

    /// The slots of all bones by their numbers, read at once.
    pub fn table(&self) -> Option<Vec<Option<usize>>> {
        let n = read::<i32>(self.at + 0x1D4).filter(|n| (1..=4096).contains(n))? as usize;
        let all = bytes(self.places + self.slots * 0x60 + 0x30, 2 * n)?;
        Some(all.chunks_exact(2).map(|b| usize::try_from(i16::from_le_bytes([b[0], b[1]])).ok().filter(|s| *s < self.slots)).collect())
    }

    /// The blocks of memory it is made of, for a copy of it.
    pub fn blocks(&self, take: &mut dyn FnMut(usize, usize)) {
        take(self.at, 0x400);
        take(self.places, self.slots * 0x60 + 0x60 + 2 * read::<i32>(self.at + 0x1D4).unwrap_or(0).clamp(0, 4096) as usize);
        blocks(self.data, take);
    }

    /// Where all bones are now, in the person's space, by slot. What `one` makes of.
    pub fn now(&self) -> Option<Vec<u8>> {
        bytes(self.places + (self.slots + 1) * 0x30, self.slots * 0x30)
    }

    pub fn one(all: &[u8], slot: usize) -> Option<Trs> {
        let b = all.get(slot * 0x30..slot * 0x30 + 44)?;
        let mut v = [0.0; 11];
        b.chunks_exact(4).zip(&mut v).for_each(|(b, v)| *v = f32::from_le_bytes(b.try_into().unwrap()));
        Trs::new(&v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrices_and_turns_agree() {
        let mut r = 7u32;
        let mut f = || { r = r.wrapping_mul(1664525).wrapping_add(1013904223); (r >> 8) as f32 / 8388608.0 - 1.0 };
        for _ in 0..1000 {
            let q = [f(), f(), f(), f()];
            let n = q.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-3);
            let a = Trs { q: q.map(|v| v / n), t: v3(f(), f(), f()), s: v3(1.5 + f(), 1.5 + f(), 1.5 + f()) };
            let m = a.matrix();
            assert!(m.differs(&Trs::of(&m).matrix()) < 1e-4, "{a:?}");
            assert!(m.differs(&a.toward(&a, 0.3).matrix()) < 1e-4);
            let one = m.after(&m.inverse().unwrap());
            assert!((one.point(v3(0.1, 0.2, 0.3)) - v3(0.1, 0.2, 0.3)).norm() < 1e-4);
        }
        assert_eq!(joaat("SKEL_Spine3"), 0x2B3F_A955);
    }
}
