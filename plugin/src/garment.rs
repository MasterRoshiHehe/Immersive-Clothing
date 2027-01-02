//! What a person wears, as the game holds it: pieces, their drawables, models and geometries.
//!
//! The layout of a drawable is the one of the game's own files (vicerpf's docs/FORMAT.md, MIT, Ethan Aldrich; VicePeds,
//! MIT, FrosttysBots; JUNKYARD's part.py, GPL-3): the game loads such a file in one block and only turns the offsets in
//! it into addresses. How a person leads to the pieces is Modmee's work (GPL-3).
use crate::mem::{bytes, plain, pointer, read};

const DRAW_HANDLER: usize = 0x28;
const LOOK: usize = 0x150;
const PIECE: usize = 0x50;
const MAX_PIECES: u32 = 64;
/// Lists of models in a drawable, one for each level of detail.
pub const LEVELS: [usize; 4] = [0x50, 0x58, 0x60, 0x68];
pub const HEADER: usize = 0x80;
/// Where the box of the packed positions is in the header: offset, order of the axes, scale. The points come right after.
pub const BOX: usize = 0x60;
/// The same in words of 8 bytes.
pub const BOX_WORDS: usize = (HEADER - BOX) / 8;
/// Stream numbers in a declaration.
pub const POSITION: u8 = 0;
pub const STREAMS: usize = 52;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stream {
    pub slot: u8,
    pub at: u32,
    pub size: u8,
    pub format: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub at: usize,
    pub buffer: usize,
    /// Header and streams of the points.
    pub points: usize,
    pub points_len: usize,
    pub count: usize,
    pub streams: Vec<Stream>,
    /// Meshlets, triangles and point numbers.
    pub meshlets: usize,
    pub meshlets_len: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    pub at: usize,
    pub level: usize,
    /// Name hashes of the bones, in the order the points number them.
    pub bones: Vec<u32>,
    pub geometries: Vec<Geometry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub words: [usize; PIECE / 8],
}

/// Pieces a person shows.
pub fn pieces(person: usize) -> Vec<Piece> {
    let list = || {
        let look = pointer(pointer(person + DRAW_HANDLER)? + LOOK)?;
        let count = read::<u32>(look + 0x28).filter(|&n| n > 0 && n <= MAX_PIECES)?;
        let at = pointer(look + 0x30)?;
        (0..count as usize).map(|i| read(at + i * PIECE).map(|words| Piece { words })).collect::<Option<Vec<_>>>()
    };
    list().unwrap_or_default()
}

/// Regions of a skin, by number.
pub type Regions = [u64; 4];
/// Her body from the waist down.
pub const LOWERS: u32 = 0x4492_5BFD;

/// The regions of this part of a person that the game leaves out because clothes cover them, at any distance. `None`: not
/// understood. How it is kept is Immersive Bodies' work (`top_press/bare.rs`, GPL-3).
pub fn left_out(person: usize, slot: u32) -> Option<Regions> {
    const PART_INFO: usize = 0x110;
    const NEAR: usize = 36;
    const LIST: usize = 0xA8;
    let look = pointer(pointer(person + DRAW_HANDLER)? + LOOK)?;
    let count = |at: usize| read::<u32>(look + at).filter(|n| (1..=MAX_PIECES).contains(n));
    let (parts, info) = (count(0x0C)?.min(count(0x1C)?) as usize, pointer(look + 0x20)?);
    let part = (0..parts).find(|i| read::<u32>(info + i * PART_INFO + 0x1C) == Some(slot))?;
    let part = pointer(look + 0x10)? + part * 0x10;
    // `Some(None)`: this part has no such list, nothing is left out by it.
    let list = |number: usize, lists: usize, count: usize, size: usize| -> Option<Option<usize>> {
        let number = read::<u32>(part + number)?;
        if number == u32::MAX { return Some(None) }
        let (lists, n) = (pointer(look + lists)?, read::<u16>(look + count).filter(|n| u32::from(*n) <= MAX_PIECES)?);
        (0..usize::from(n)).map(|i| lists + i * size).find(|l| read::<u32>(*l) == Some(number)).map(Some)
    };
    let mut out = Regions::default();
    let mut and = |at: usize| read::<Regions>(at).map(|r| out.iter_mut().zip(r).for_each(|(o, r)| *o |= r));
    if let Some(l) = list(0x04, 0x60, 0x68, NEAR)? { and(l + 4)? }
    if let Some(l) = list(0, 0x78, 0x80, LIST)? {
        let (levels, n) = (pointer(l + 0x10)?, read::<u8>(l + 0x0C).filter(|n| *n <= 8)?);
        for i in 0..usize::from(n) { and(levels + i * NEAR + 4)? }
    }
    Some(out)
}

pub fn geometry(at: usize) -> Option<Geometry> {
    let buffer = pointer(at + 8)?;
    let points = pointer(buffer + 0x18)?;
    let points_len = read::<u32>(buffer + 8)? as usize * (read::<u32>(buffer + 0xC)? & 0xFFF) as usize;
    let declaration = pointer(buffer + 0x40)?;
    let d = bytes(declaration, 0x140)?;
    let word = |o: usize| u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]);
    let count = (word(0x138) >> 10) as usize;
    let mut streams: Vec<Stream> = (0..STREAMS)
        .filter(|s| d[0xD0 + s] != 0)
        .map(|s| Stream { slot: s as u8, at: word(4 * s), size: d[0xD0 + s], format: d[0x104 + s] })
        .collect();
    streams.sort_by_key(|s| s.at);
    let list = pointer(pointer(at + 0x40)?)?;
    let meshlets = pointer(list + 0x18)?;
    let meshlets_len = read::<u32>(list + 8)? as usize * (read::<u16>(list + 0xC)? & 0xFFF) as usize;
    let sane = (1..=0x1_0000).contains(&count)
        && !streams.is_empty()
        && (HEADER..=16 << 20).contains(&points_len)
        && (12..=16 << 20).contains(&meshlets_len)
        && streams.iter().all(|s| s.at as usize + s.size as usize * count <= points_len);
    sane.then_some(Geometry { at, buffer, points, points_len, count, streams, meshlets, meshlets_len })
}

pub fn model(at: usize, level: usize) -> Option<Model> {
    let list = pointer(at + 8)?;
    let n = read::<u16>(at + 0x36).filter(|&n| n > 0 && n <= 256)?;
    let geometries = (0..n as usize).map(|i| geometry(pointer(list + 8 * i)?)).collect::<Option<Vec<_>>>()?;
    let n = read::<u16>(at + 0x14)?;
    let bones = match pointer(at + 0x28) {
        Some(list) if (1..=1024).contains(&n) => bytes(list, 4 * usize::from(n))?.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect(),
        _ => Vec::new(),
    };
    Some(Model { at, level, bones, geometries })
}

/// The models of a drawable at every level, `None` where there is no drawable.
pub fn drawable(at: usize) -> Option<Vec<Model>> {
    let mut out = Vec::new();
    for (level, o) in LEVELS.into_iter().enumerate() {
        let Some(list) = pointer(at + o) else { continue };
        let n = read::<u16>(list + 8).filter(|&n| n > 0 && n <= 64)?;
        let first = pointer(list)?;
        for i in 0..n as usize {
            out.push(model(pointer(first + 8 * i)?, level)?);
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Drawables a word of a piece leads to: the word itself, or one named in the first bytes of what it names. With the
/// offset in between, `None` for none.
pub fn drawables(word: usize) -> Vec<(Option<usize>, usize, Vec<Model>)> {
    if !plain(word) {
        return Vec::new();
    }
    if let Some(m) = drawable(word) {
        return vec![(None, word, m)];
    }
    (0..0x400).step_by(8).filter_map(|o| pointer(word + o).and_then(|at| drawable(at).map(|m| (Some(o), at, m)))).collect()
}

/// The three packed axes of a position stream: x, y and z of the model, from `offset + scale * number`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Packing {
    offset: [f32; 3],
    scale: [f32; 3],
    /// The axis each of the three packed numbers holds.
    axis: [usize; 3],
}

impl Packing {
    pub fn read(header: &[u8]) -> Option<Packing> {
        let word = |o: usize| header.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
        let three = |o: usize| Some([word(o)?, word(o + 4)?, word(o + 8)?].map(f32::from_bits));
        let (offset, scale) = (three(0x60)?, three(0x70)?);
        let axis = [[2, 1, 0], [2, 0, 1], [0, 1, 2]].get(word(0x6C)? as usize).copied()?;
        let sane = offset.iter().all(|v| v.is_finite() && v.abs() < 100.0) && scale.iter().all(|v| v.is_finite() && *v > 0.0);
        sane.then_some(Packing { offset, scale, axis })
    }

    /// The same with room for `by` more on every side.
    pub fn wider(&self, by: f32) -> Packing {
        let mut p = *self;
        for (k, most) in [16_777_215.0, 16_777_215.0, 65_535.0f32].into_iter().enumerate() {
            p.offset[k] -= by;
            p.scale[k] += 2.0 * by / most;
        }
        p
    }

    /// The words of a header at `BOX`, with this box in place of the one that is there.
    pub fn header(&self, old: [u64; BOX_WORDS]) -> [u64; BOX_WORDS] {
        let two = |a: f32, b: u32| u64::from(a.to_bits()) | u64::from(b) << 32;
        let (o, s) = (self.offset, self.scale);
        [two(o[0], o[1].to_bits()), two(o[2], (old[1] >> 32) as u32), two(s[0], s[1].to_bits()), two(s[2], (old[3] >> 32) as u32)]
    }

    pub fn unpack(&self, q: u64) -> [f64; 3] {
        let f = [q >> 8 & 0xFF_FFFF, (q >> 32 & 0xFFFF) << 8 | q & 0xFF, q >> 48];
        let mut p = [0.0; 3];
        (0..3).for_each(|k| p[self.axis[k]] = f[k] as f64 * f64::from(self.scale[k]) + f64::from(self.offset[k]));
        p
    }

    /// Clamped to the box the header gives; the second value tells whether that was needed.
    pub fn pack(&self, p: [f64; 3]) -> (u64, bool) {
        let mut out = false;
        let mut f = |k: usize, most: f64| {
            let v = ((p[self.axis[k]] - f64::from(self.offset[k])) / f64::from(self.scale[k])).round();
            out |= !(0.0..=most).contains(&v);
            v.clamp(0.0, most) as u64
        };
        let (a, b, c) = (f(0, 16_777_215.0), f(1, 16_777_215.0), f(2, 65_535.0));
        (b & 0xFF | a << 8 | (b >> 8) << 32 | c << 48, out)
    }
}

#[cfg(test)]
mod left_out_tests {
    use super::*;

    #[test]
    fn regions_left_out_from_near_and_far_are_put_together() {
        fn put<T: Copy>(b: &mut [u64], at: usize, v: T) { unsafe { b.as_mut_ptr().cast::<u8>().add(at).cast::<T>().write_unaligned(v) } }
        let of = |b: &Vec<u64>| b.as_ptr() as usize;
        let [mut person, mut handler, mut look, mut info, mut lists, mut near, mut far, mut levels] = [0x40usize, 0x160, 0x90, 0x330, 0x40, 0x60, 0x160, 0x60].map(|n| vec![0u64; n / 8]);
        put(&mut person, DRAW_HANDLER, of(&handler));
        put(&mut handler, LOOK, of(&look));
        for (at, v) in [(0x0C, 3u32), (0x1C, 3)] { put(&mut look, at, v) }
        for (at, v) in [(0x10, &lists), (0x20, &info), (0x60, &near), (0x78, &far)] { put(&mut look, at, of(v)) }
        for at in [0x68, 0x80] { put(&mut look, at, 2u16) }
        put(&mut info, 2 * 0x110 + 0x1C, LOWERS);
        put(&mut lists, 0x20, 8u32);
        put(&mut lists, 0x24, 5u32);
        put(&mut near, 36, 5u32);
        put(&mut near, 40, [1u64, 0, 0, 0]);
        put(&mut far, 0xA8, 8u32);
        put(&mut far, 0xA8 + 0x0C, 2u8);
        put(&mut far, 0xA8 + 0x10, of(&levels));
        put(&mut levels, 4, [0u64, 2, 0, 0]);
        put(&mut levels, 40, [0u64, 0, 0, 1 << 63]);
        let at = of(&person);
        assert_eq!(left_out(at, LOWERS), Some([1, 2, 0, 1 << 63]));
        assert_eq!(left_out(at, 7), None);
        // No list from near by.
        put(&mut lists, 0x24, u32::MAX);
        assert_eq!(left_out(at, LOWERS), Some([0, 2, 0, 1 << 63]));
        // A list that is not there is not understood.
        put(&mut lists, 0x20, 9u32);
        assert_eq!(left_out(at, LOWERS), None);
    }
}
