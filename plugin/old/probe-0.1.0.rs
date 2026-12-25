//! Looks at what the player wears, once per outfit, and measures what it would cost to change it every frame. Changes
//! nothing: the refresh is called for points that are as they were.
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Instant;

use crate::garment::{Piece, drawables, pieces};
use crate::mem::{bytes, plain, read};
#[cfg(windows)]
use crate::renderer::Renderer;

const OUTFITS: usize = 12;
const TIMED: usize = 4;
/// An outfit must stay this long before it is looked at.
const STILL_MS: u128 = 4_000;
const START_MS: u128 = 20_000;
const FRAMES: usize = 240;

pub struct Log(pub PathBuf);

impl Log {
    pub fn say(&self, text: &str) {
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(self.0.join("ogc-probe.log")) {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let _ = writeln!(f, "{:02}:{:02}:{:02}Z {text}", t / 3600 % 24, t / 60 % 60, t % 60);
        }
    }
}

/// A buffer to be refreshed: the cell that names it, the buffer and its length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub cell: usize,
    pub at: usize,
    pub len: usize,
    pub points: usize,
}

/// Blocks of memory in one file: `at u64, length u64, bytes` for each, so that addresses in them can be followed later.
struct Blocks(Vec<u8>, usize);

impl Blocks {
    fn put(&mut self, at: usize, len: usize) -> bool {
        if self.0.len() + len > 192 << 20 {
            return false;
        }
        let Some(b) = bytes(at, len) else { return false };
        self.0.extend((at as u64).to_le_bytes());
        self.0.extend((len as u64).to_le_bytes());
        self.0.extend(b);
        self.1 += 1;
        true
    }

    /// As much as can be read up to the end of a page.
    fn some(&mut self, at: usize, len: usize) {
        let page = 0x1000 - (at & 0xFFF);
        let _ = self.put(at, len) || (page < len && self.put(at, page));
    }
}

/// Reads all pieces and writes them to `folder`. On a thread of its own.
pub fn look(worn: &[Piece], skeleton: Option<usize>, folder: &Path, name: &str) -> (String, Vec<Target>) {
    let clock = Instant::now();
    let mut say = String::new();
    let mut out = Blocks(Vec::new(), 0);
    let mut targets = Vec::new();
    for (i, piece) in worn.iter().enumerate() {
        let _ = writeln!(say, "  piece {i}: {:x?}", piece.words);
        let mut seen = Vec::new();
        for (w, &word) in piece.words.iter().enumerate() {
            if !plain(word) || seen.contains(&word) {
                continue;
            }
            seen.push(word);
            out.some(word, 0x400);
            for (by, at, models) in drawables(word) {
                let _ = writeln!(say, "    word {w} by {by:x?}: drawable {at:#x}, {} models", models.len());
                out.some(at, 0x200);
                for m in &models {
                    out.some(m.at, 0x100);
                    let _ = writeln!(say, "      level {} model {:#x}: {} bones", m.level, m.at, m.bones.len());
                    if let Some(list) = read::<usize>(m.at + 0x28).filter(|_| !m.bones.is_empty()) {
                        out.put(list, 4 * m.bones.len());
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
                        let before = Instant::now();
                        let whole = out.put(g.points, g.points_len) && out.put(g.meshlets, g.meshlets_len);
                        let _ = writeln!(say, "          read {whole} in {:.3} ms", before.elapsed().as_secs_f64() * 1e3);
                        let t = Target { cell: g.buffer + 0x18, at: g.points, len: 0x80 + 8 * g.count, points: g.count };
                        if m.level == 0 && !targets.contains(&t) {
                            targets.push(t);
                        }
                    }
                }
            }
        }
    }
    if let Some(s) = skeleton {
        out.some(s, 0x400);
        let slots = read::<i32>(s + 0x1D8).unwrap_or(0).clamp(0, 4096) as usize;
        let total = read::<i32>(s + 0x1D4).unwrap_or(0).clamp(0, 4096) as usize;
        if let Some(pose) = read::<usize>(s) {
            out.put(pose, slots * 0x60 + 0x60 + 2 * total);
        }
        let _ = writeln!(say, "  skeleton {s:#x}: {total} bones, {slots} slots");
        // Its data, and what that names: parents, names and the rest pose are among them.
        for data in [read::<usize>(s + 0x18), read::<usize>(s + 0x198)].into_iter().flatten().filter(|&p| plain(p)) {
            out.some(data, 0x400);
            for o in (0..0x100).step_by(8) {
                if let Some(p) = read::<usize>(data + o).filter(|&p| plain(p)) {
                    out.some(p, 0x10000);
                }
            }
        }
    }
    let file = folder.join(name);
    let done = fs::write(&file, &out.0);
    let _ = writeln!(
        say, "  {} blocks, {} bytes to {name}: {}, {:.0} ms", out.1, out.0.len(),
        done.map_or_else(|e| e.to_string(), |_| "ok".to_owned()), clock.elapsed().as_secs_f64() * 1e3,
    );
    (say, targets)
}

fn spread(mut v: Vec<f64>) -> String {
    if v.is_empty() {
        return "nothing".to_owned();
    }
    v.sort_by(f64::total_cmp);
    let at = |q: f64| v[((v.len() - 1) as f64 * q) as usize];
    format!("mean {:.3}, half {:.3}, 95% {:.3}, most {:.3} ms", v.iter().sum::<f64>() / v.len() as f64, at(0.5), at(0.95), at(1.0))
}

/// Script only. Frame times without and with a refresh of all points of the nearest level in every frame.
#[cfg(windows)]
fn time(log: &Log, targets: &[Target], person: usize, worn: &[Piece]) {
    use crate::host;
    let renderer = match Renderer::find(host::base()) {
        Ok(Some(r)) => r,
        Ok(None) => return log.say("the runner's refresh is not there yet"),
        Err(why) => return log.say(&format!("no refresh with this runner: {why}")),
    };
    let same = || {
        host::player() == Some(person)
            && pieces(person) == worn
            && targets.iter().all(|t| read::<usize>(t.cell) == Some(t.at))
    };
    let mut frames: [Vec<f64>; 2] = [Vec::new(), Vec::new()];
    let (mut calls, mut checks, mut single) = (Vec::new(), Vec::new(), vec![0.0f64; targets.len()]);
    // Taking turns, so that a change of view does not count for one side only.
    for turn in 0..8 {
        let on = turn % 2 == 1;
        host::wait(0);
        let mut last = Instant::now();
        for _ in 0..FRAMES / 4 {
            if on {
                let t = Instant::now();
                if !same() {
                    return log.say("the outfit changed, no more timing");
                }
                checks.push(t.elapsed().as_secs_f64() * 1e3);
                let t = Instant::now();
                for (t, s) in targets.iter().zip(&mut single) {
                    let one = Instant::now();
                    if !renderer.show(host::base(), t.at, t.len) {
                        return log.say("the game's window is not there");
                    }
                    *s += one.elapsed().as_secs_f64() * 1e3;
                }
                calls.push(t.elapsed().as_secs_f64() * 1e3);
            }
            host::wait(0);
            frames[usize::from(on)].push(last.elapsed().as_secs_f64() * 1e3);
            last = Instant::now();
        }
    }
    let bytes: usize = targets.iter().map(|t| t.len).sum();
    let [off, on] = frames;
    log.say(&format!("frames as they are: {}", spread(off)));
    log.say(&format!("frames with a refresh of {} buffers, {bytes} bytes: {}", targets.len(), spread(on)));
    log.say(&format!("  the refresh itself: {}; the check before it: {}", spread(calls.clone()), spread(checks)));
    let n = calls.len().max(1) as f64;
    for (t, s) in targets.iter().zip(single) {
        log.say(&format!("  {} points, {} bytes: {:.4} ms", t.points, t.len, s / n));
    }
}

/// The script. Never returns.
#[cfg(windows)]
pub fn run() -> ! {
    use crate::host;
    let Some(folder) = host::folder() else { loop { host::wait(60_000) } };
    let log = Log(folder.clone());
    let start = Instant::now();
    let (mut last, mut since, mut seen): (Option<(usize, Vec<Piece>)>, _, Vec<Vec<Piece>>) = (None, Instant::now(), Vec::new());
    let mut busy: Option<Receiver<(String, Vec<Target>)>> = None;
    loop {
        host::wait(500);
        let now = host::player().map(|p| (p, pieces(p))).filter(|w| !w.1.is_empty());
        if let Some(rx) = &busy {
            let (text, targets) = match rx.try_recv() {
                Ok(found) => found,
                Err(TryRecvError::Empty) => continue,
                Err(TryRecvError::Disconnected) => ("  the look failed".to_owned(), Vec::new()),
            };
            busy = None;
            log.say(&format!("outfit {}\n{text}", seen.len()));
            if let Some((person, worn)) = &last
                && now == last && seen.len() <= TIMED && !targets.is_empty()
            {
                time(&log, &targets, *person, worn);
            }
            since = Instant::now();
            continue;
        }
        if now != last {
            (last, since) = (now, Instant::now());
            continue;
        }
        let Some((person, worn)) = &last else { continue };
        if start.elapsed().as_millis() < START_MS || since.elapsed().as_millis() < STILL_MS || seen.len() >= OUTFITS || seen.contains(worn) {
            continue;
        }
        seen.push(worn.clone());
        let (tx, rx) = channel();
        let (worn, skeleton, folder, name) = (worn.clone(), host::skeleton(*person), folder.clone(), format!("outfit-{:02}.bin", seen.len()));
        std::thread::spawn(move || tx.send(look(&worn, skeleton, &folder, &name)));
        busy = Some(rx);
    }
}
