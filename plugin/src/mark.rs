//! What the mod had before it when the key for a clip report was pressed, for a look at it outside the game: every mesh
//! worn as it is in memory at that moment, the bones, and the game's own points of the meshes that were changed. Nothing
//! leaves the computer. `examples/replay.rs` reads these files.
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;

use ogc::math::{V3, v3};

use crate::bones::Skeleton;
use crate::garment::{Piece, drawables};
use crate::mem::{bytes, plain, read};
use crate::press::Press;
use crate::wear::Part;

/// So many marks are kept, then the first one is written over.
const KEEP: usize = 8;
const MOST: usize = 192 << 20;

/// Blocks of memory in one file: `at u64, length u64, bytes` for each, so that addresses in them can be followed later.
#[derive(Default)]
struct Blocks(Vec<u8>);

impl Blocks {
    fn put(&mut self, at: usize, b: &[u8]) {
        if self.0.len() + b.len() <= MOST {
            self.0.extend((at as u64).to_le_bytes());
            self.0.extend((b.len() as u64).to_le_bytes());
            self.0.extend(b);
        }
    }

    fn take(&mut self, at: usize, len: usize) -> bool {
        bytes(at, len).is_some_and(|b| { self.put(at, &b); true })
    }

    /// As much as can be read up to the end of a page.
    fn some(&mut self, at: usize, len: usize) {
        let page = 0x1000 - (at & 0xFFF);
        let _ = self.take(at, len) || (page < len && self.take(at, page));
    }
}

/// The meshes and bones as they are now, the game's own points of the meshes in `own`, and the slots of the bones in `named`.
pub fn keep(worn: &[Piece], skeleton: Skeleton, own: &[Part], named: &[(u32, usize)], press: &Press, moved: &[crate::tape::Moment], folder: &Path) -> String {
    let folder = folder.join("marks");
    let _ = std::fs::create_dir_all(&folder);
    let list = folder.join("marks.log");
    let old = std::fs::read_to_string(&list).unwrap_or_default();
    let n = old.matches("Z outfit ").count() % 99 % KEEP + 1;
    let (mut say, mut out, mut was) = (String::new(), Blocks::default(), Blocks::default());
    let mut sizes = Vec::new();
    for (i, piece) in worn.iter().enumerate() {
        let _ = writeln!(say, "  piece {i}: {:x?}", piece.words);
        let mut seen = Vec::new();
        for (w, &word) in piece.words.iter().enumerate() {
            if !plain(word) || seen.contains(&word) {
                continue;
            }
            seen.push(word);
            for (by, at, models) in drawables(word) {
                let _ = writeln!(say, "    word {w} by {by:x?}: drawable {at:#x}, {} models", models.len());
                out.some(at, 0x200);
                sizes.push((at as u64, crate::size::chosen(&[at])));
                for s in crate::wear::skeletons(at) {
                    crate::bones::blocks(s, &mut |at, len| { out.take(at, len); });
                    let _ = writeln!(say, "      brings {s:#x}");
                }
                for m in &models {
                    let _ = writeln!(say, "      level {} model {:#x}: {} bones", m.level, m.at, m.bones.len());
                    out.some(m.at, 0x100);
                    if let Some(list) = read::<usize>(m.at + 0x28).filter(|_| !m.bones.is_empty()) {
                        out.take(list, 4 * m.bones.len());
                    }
                    for g in &m.geometries {
                        let _ = writeln!(
                            say, "        geometry {:#x}: {} points at {:#x} ({} bytes), meshlets {:#x} ({}), streams {}",
                            g.at, g.count, g.points, g.points_len, g.meshlets, g.meshlets_len,
                            g.streams.iter().map(|s| format!("{}:{}/{}", s.slot, s.size, s.format)).collect::<Vec<_>>().join(" "),
                        );
                        out.some(g.at, 0x100);
                        out.some(g.buffer, 0x80);
                        if let Some(d) = read::<usize>(g.buffer + 0x40) {
                            out.some(d, 0x140);
                        }
                        out.take(g.points, g.points_len);
                        out.take(g.meshlets, g.meshlets_len);
                    }
                }
            }
        }
    }
    for p in own {
        was.put(p.at.points + crate::garment::BOX, &p.as_was().iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<_>>());
    }
    let _ = writeln!(say, "  skeleton {:#x}", skeleton.at);
    let _ = writeln!(say, "  named {}", named.iter().map(|(n, s)| format!("{n:x}:{s}")).collect::<Vec<_>>().join(" "));
    skeleton.blocks(&mut |at, len| out.some(at, len));
    let write = |name: String, b: &Blocks| std::fs::write(folder.join(name), &b.0).is_ok();
    // What vi_body says at this moment: without it a replay takes her pressed skin for the shape as made.
    let vi = Vi { press: press.clone(), sizes };
    let done = write(format!("outfit-{n:02}.bin"), &out) && write(format!("game-{n:02}.bin"), &was) && std::fs::write(folder.join(format!("vi-{n:02}.bin")), vi.bytes()).is_ok()
        && std::fs::write(folder.join(format!("move-{n:02}.bin")), crate::tape::bytes(moved)).is_ok();
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let text = format!("{:02}:{:02}:{:02}Z outfit {n}\n{say}", t / 3600 % 24, t / 60 % 60, t % 60);
    let kept = std::fs::OpenOptions::new().create(true).append(true).open(&list).and_then(|mut f| f.write_all(text.as_bytes())).is_ok();
    format!("mark {n}: {} bytes, {} points of the skin pressed, {:.1} s of movement, {}", out.0.len() + was.0.len(), press.by.len(), moved.last().map_or(0.0, |m| m.ms as f32 / 1e3), if done && kept { "saved" } else { "not saved" })
}

/// What vi_body said when a mark was made: how the skin was pressed, and the size set for each worn drawable.
#[derive(Debug, Default, PartialEq)]
pub struct Vi {
    pub press: Press,
    pub sizes: Vec<(u64, f32)>,
}

impl Vi {
    pub fn bytes(&self) -> Vec<u8> {
        let p = &self.press;
        let mut out = (p.points as u64).to_le_bytes().to_vec();
        for n in [p.by.len(), p.tucked.len(), self.sizes.len()] {
            out.extend((n as u32).to_le_bytes());
        }
        let three = |out: &mut Vec<u8>, v: V3| [v.x, v.y, v.z].iter().for_each(|f| out.extend(f.to_le_bytes()));
        for (i, v) in &p.by {
            out.extend(i.to_le_bytes());
            three(&mut out, *v);
        }
        p.tucked.iter().for_each(|v| three(&mut out, *v));
        for (at, size) in &self.sizes {
            out.extend(at.to_le_bytes());
            out.extend(size.to_le_bytes());
        }
        out
    }

    pub fn read(mut b: &[u8]) -> Option<Vi> {
        fn take<const N: usize>(b: &mut &[u8]) -> Option<[u8; N]> {
            let (a, rest) = b.split_first_chunk::<N>()?;
            *b = rest;
            Some(*a)
        }
        let word = |b: &mut &[u8]| take(b).map(u32::from_le_bytes);
        let long = |b: &mut &[u8]| take(b).map(u64::from_le_bytes);
        let float = |b: &mut &[u8]| take(b).map(f32::from_le_bytes);
        let three = |b: &mut &[u8]| Some(v3(float(b)?, float(b)?, float(b)?));
        let points = long(&mut b)? as usize;
        let (n, m, s) = (word(&mut b)?, word(&mut b)?, word(&mut b)?);
        let by = (0..n).map(|_| Some((word(&mut b)?, three(&mut b)?))).collect::<Option<Vec<_>>>()?;
        let mut press = Press::new(points, by);
        press.tucked = (0..m).map(|_| three(&mut b)).collect::<Option<Vec<_>>>()?;
        let sizes = (0..s).map(|_| Some((long(&mut b)?, float(&mut b)?))).collect::<Option<Vec<_>>>()?;
        Some(Vi { press, sizes })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_vi_body_said_comes_back() {
        let mut press = Press::new(0x1234_5678_9ABC, vec![(3, v3(0.001, -0.02, 0.003)), (7, v3(0.0, 0.01, 0.0))]);
        press.tucked = vec![v3(0.0, 0.002, 0.0), V3::ZERO];
        let vi = Vi { press, sizes: vec![(0x40, 0.5), (0x80, 1.0)] };
        let b = vi.bytes();
        assert_eq!(Vi::read(&b), Some(vi));
        assert_eq!(Vi::read(&b[..b.len() - 1]), None);
    }
}
