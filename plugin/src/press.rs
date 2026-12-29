//! Skin that another plugin presses in or lets bulge: vi_body moves points of the body's mesh and says here which and how far.
//! It exports `vi_body_top_press`, which gives a block that stays for as long as the game runs. Without it nothing is pressed.
use std::sync::Arc;

use ogc::math::{V3, v3};

use crate::mem::{bytes, read};

/// The block. `turn` is odd while it is written, and goes up by one before and after.
#[repr(C)]
#[derive(Clone, Copy)]
struct Block {
    size: u32,
    turn: u32,
    /// 0: nothing is pressed.
    person: u64,
    /// The point buffer of the body's middle drawable, level 0.
    points: u64,
    count: u32,
    used: u32,
    /// `used` times the number of a point and three `f32`: the way it was moved, in metres, in the space of the mesh as made.
    by: u64,
    /// `used` ways more, or nothing: how much deeper than that each of these points lies in the mesh, out of the way of the
    /// cloth over it. The clothes go by where the skin is said to be. A `vi_body` before 0.12 ends before this.
    tucked: u64,
}

/// The least a block has: all but `tucked`.
const FIRST: usize = 40;

/// Its first words, with what comes after them only when it has that.
fn head(at: usize) -> Option<Block> {
    let size = read::<u32>(at)? as usize;
    if size < FIRST { return None }
    if size >= size_of::<Block>() { return read(at) }
    let mut b = [0u8; size_of::<Block>()];
    b[..FIRST].copy_from_slice(&bytes(at, FIRST)?);
    Some(unsafe { std::ptr::read_unaligned(b.as_ptr().cast()) })
}

/// For vi_body: this one knows about `tucked`.
#[unsafe(no_mangle)]
pub extern "C" fn ogc_cloth_knows_tucked() -> u32 {
    1
}

/// Farther than this no skin is pressed: a number that says so is no way.
const FARTHEST: f32 = 0.15;
/// Times a block that is just being written is looked at again.
const TRIES: usize = 3;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Press {
    turn: u32,
    /// The point buffer this is about.
    pub points: usize,
    /// What is in that buffer now, on top of the shape as made.
    pub by: Vec<(u32, V3)>,
    /// How much deeper than that each of them lies in the buffer. Empty: none does.
    pub tucked: Vec<V3>,
}

impl Press {
    pub fn new(points: usize, by: Vec<(u32, V3)>) -> Press {
        Press { turn: 0, points, by, tucked: Vec::new() }
    }
}

/// The block at `at`, `last` when nothing changed since. `None`: it is being written, or makes no sense.
fn look(at: usize, last: &Arc<Press>) -> Option<Arc<Press>> {
    let b = head(at).filter(|b| b.turn & 1 == 0)?;
    if b.person == 0 || b.used == 0 {
        return Some(if last.by.is_empty() { last.clone() } else { Arc::default() });
    }
    if b.turn == last.turn && b.points as usize == last.points && b.used as usize == last.by.len() {
        return Some(last.clone());
    }
    if b.count > 0x1_0000 || b.used > b.count {
        return None;
    }
    let all = bytes(b.by as usize, 16 * b.used as usize)?;
    let deeper = if b.tucked != 0 { Some(bytes(b.tucked as usize, 12 * b.used as usize)?) } else { None };
    // Written in between: what was read is half one and half the other.
    if head(at)?.turn != b.turn {
        return None;
    }
    let by = all.chunks_exact(16).map(|e| {
        let word = |k: usize| u32::from_le_bytes(e[4 * k..4 * k + 4].try_into().unwrap());
        let by = v3(f32::from_bits(word(1)), f32::from_bits(word(2)), f32::from_bits(word(3)));
        (word(0) < b.count && by.is_finite() && by.norm() < FARTHEST).then_some((word(0), by))
    }).collect::<Option<Vec<_>>>()?;
    let tucked = deeper.map_or(Some(Vec::new()), |all| all.chunks_exact(12).map(|e| {
        let of = |k: usize| f32::from_le_bytes(e[4 * k..4 * k + 4].try_into().unwrap());
        Some(v3(of(0), of(1), of(2))).filter(|t| t.is_finite() && t.norm() < FARTHEST)
    }).collect())?;
    Some(Arc::new(Press { turn: b.turn, points: b.points as usize, by, tucked }))
}

/// How the skin is pressed now. Never waits: while the block is written, `last` stands.
pub fn now(last: &Arc<Press>) -> Arc<Press> {
    match block() {
        Some(at) => (0..TRIES).find_map(|_| look(at, last)).unwrap_or_else(|| last.clone()),
        None => Arc::default(),
    }
}

/// Where the block is.
#[cfg(windows)]
fn block() -> Option<usize> {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    let give = unsafe {
        let module = GetModuleHandleA(c"vi_body.asi".as_ptr().cast());
        if module.is_null() { None } else { GetProcAddress(module, c"vi_body_top_press".as_ptr().cast()) }
    }?;
    let give: extern "C" fn() -> usize = unsafe { std::mem::transmute(give) };
    Some(give()).filter(|&at| crate::mem::plain(at))
}

/// Whether vi_body moves the mesh whose points are there itself: a small piece that lies on her skin. What is put there from
/// here it takes for a change by somebody else, and so do we.
#[cfg(windows)]
pub fn moves(points: usize) -> bool {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    let ask = unsafe {
        let module = GetModuleHandleA(c"vi_body.asi".as_ptr().cast());
        if module.is_null() { None } else { GetProcAddress(module, c"vi_body_moves".as_ptr().cast()) }
    };
    ask.is_some_and(|ask| unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, extern "C" fn(u64) -> u32>(ask) }(points as u64) != 0)
}

#[cfg(unix)]
pub fn moves(_: usize) -> bool {
    false
}

#[cfg(unix)]
fn block() -> Option<usize> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[repr(C)]
    struct Entry(u32, f32, f32, f32);

    fn at(b: &Block) -> usize {
        b as *const Block as usize
    }

    #[test]
    fn a_block_is_taken_whole_or_not_at_all() {
        let mut e = [Entry(3, 0.0, -0.01, 0.0), Entry(7, 0.0, 0.0, 0.02)];
        let mut b = Block { size: 40, turn: 2, person: 1, points: 0x5000_0000, count: 10, used: 2, by: e.as_ptr() as u64, tucked: 0 };
        assert_eq!(size_of::<Block>(), 48);
        let none = Arc::default();
        let one = look(at(&b), &none).unwrap();
        assert_eq!((one.points, &one.by[..]), (0x5000_0000, &[(3, v3(0.0, -0.01, 0.0)), (7, v3(0.0, 0.0, 0.02))][..]));
        // The same turn is not read again.
        assert!(Arc::ptr_eq(&one, &look(at(&b), &one).unwrap()));
        b.turn = 3;
        assert!(look(at(&b), &one).is_none());
        b.turn = 4;
        e[1].0 = 10;
        std::hint::black_box(&e);
        assert!(look(at(&b), &one).is_none(), "a point the mesh does not have");
        e[1] = Entry(7, 0.0, f32::NAN, 0.0);
        std::hint::black_box(&e);
        assert!(look(at(&b), &one).is_none());
        b.used = 11;
        assert!(look(at(&b), &one).is_none());
        b.person = 0;
        assert!(look(at(&b), &one).unwrap().by.is_empty());
        // Points that lie deeper than they are said to: in a block that says so.
        let deep = [[0.0f32, 0.01, 0.0], [0.0, 0.02, 0.0]];
        e[1] = Entry(7, 0.0, 0.0, 0.02);
        std::hint::black_box(&e);
        (b.person, b.used, b.turn, b.tucked) = (1, 2, 6, deep.as_ptr() as u64);
        assert!(look(at(&b), &one).unwrap().tucked.is_empty());
        b.size = 48;
        assert_eq!(look(at(&b), &none).unwrap().tucked, vec![v3(0.0, 0.01, 0.0), v3(0.0, 0.02, 0.0)]);
        b.size = 8;
        assert!(look(at(&b), &one).is_none());
        assert!(look(0x10, &one).is_none());
    }
}
