//! What the mod had before it when the key for a clip report was pressed, for a look at it outside the game: every mesh
//! worn as it is in memory at that moment, the bones, and the game's own points of the meshes that were changed. Nothing
//! leaves the computer. `examples/replay.rs` reads these files.
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;

use crate::bones::Skeleton;
use crate::garment::{Piece, drawables};
use crate::mem::{bytes, plain, read};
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
pub fn keep(worn: &[Piece], skeleton: Skeleton, own: &[Part], named: &[(u32, usize)], folder: &Path) -> String {
    let folder = folder.join("marks");
    let _ = std::fs::create_dir_all(&folder);
    let list = folder.join("marks.log");
    let old = std::fs::read_to_string(&list).unwrap_or_default();
    let n = old.matches("Z outfit ").count() % 99 % KEEP + 1;
    let (mut say, mut out, mut was) = (String::new(), Blocks::default(), Blocks::default());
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
    let done = write(format!("outfit-{n:02}.bin"), &out) && write(format!("game-{n:02}.bin"), &was);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let text = format!("{:02}:{:02}:{:02}Z outfit {n}\n{say}", t / 3600 % 24, t / 60 % 60, t % 60);
    let kept = std::fs::OpenOptions::new().create(true).append(true).open(&list).and_then(|mut f| f.write_all(text.as_bytes())).is_ok();
    format!("mark {n}: {} bytes, {}", out.0.len() + was.0.len(), if done && kept { "saved" } else { "not saved" })
}
