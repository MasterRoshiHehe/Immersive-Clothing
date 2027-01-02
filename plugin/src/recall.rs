//! The fit a garment over her chest had is kept and put back the moment it is worn again: the solver needs half a second and
//! more, and till it is done the garment would show as the game has it.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

use crate::garment::{BOX, Geometry};
#[cfg(windows)]
use crate::garment::{HEADER, Piece};
use crate::lid::Words;
use crate::mem::bytes;
#[cfg(windows)]
use crate::mem::write;

/// A garment as it was set up: one of its meshes each.
#[derive(Clone, Debug)]
pub struct Chest {
    pub points: usize,
    /// Which garment, by how the game has it, and its drawables.
    pub garment: u64,
    pub drawables: Vec<usize>,
    /// Two cups on a string: the solver waits longer before it takes one of these over.
    pub string: bool,
}

/// One mesh as it hung on her.
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    /// From `garment::BOX` on: what the game has there, and what we had there.
    pub was: Vec<u64>,
    pub fitted: Vec<u64>,
    pub garment: u64,
    /// The size and what else was set for it, see `size::set`.
    pub set: u64,
    /// The garments over her chest it was worn with.
    pub with: BTreeSet<u64>,
    /// The faces left out of it.
    pub lid: Option<Words>,
    pub string: bool,
    /// How big her breasts were, see `size::breasts`. 0: kept by a build that did not ask.
    pub breasts: u32,
}

/// What is kept of these garments. The same for what is worn now: as it is, in another size, or it is not known.
#[derive(Debug, PartialEq)]
pub enum Kept {
    Fit(usize),
    /// Kept in another size than is set now, or worn with something else.
    Otherwise,
    Nothing,
}

/// A mesh that holds one.
struct Shown {
    points: usize,
    was: Vec<u64>,
    fitted: Vec<u64>,
    set: u64,
    /// By what was set for it the last time: vi_body did not know yet which item it is.
    guess: bool,
    drawables: Vec<usize>,
    /// She does not wear it yet: when it was last said to come.
    ahead: Option<Instant>,
}

static KEPT: Mutex<Vec<Fit>> = Mutex::new(Vec::new());
/// Meshes that hold a kept fit and are not the solver's yet, by where their points are.
static SHOWN: Mutex<Vec<Shown>> = Mutex::new(Vec::new());
/// So many words of fits are kept, 64 MB: the oldest go first.
const MOST: usize = 8 << 20;
/// What is to be written to disk, and with `false` to go from there.
static DISK: Mutex<Option<mpsc::Sender<(Fit, bool)>>> = Mutex::new(None);
/// The first word of a file, other when it is laid out in another way.
const LAID_OUT: u64 = 0x3130_7469_6663_676f;
/// The words of a piece that name its drawables: near, middle and far.
#[cfg(windows)]
const DRAWABLES: [usize; 3] = [6, 3, 0];

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A number for words, the same each time the game is started.
pub fn number(words: impl Iterator<Item = u64>) -> u64 {
    words.fold(0xcbf2_9ce4_8422_2325, |h, w| (h ^ w).wrapping_mul(0x0000_0100_0000_01b3).rotate_left(29))
}

impl Fit {
    fn len(&self) -> usize { 2 * self.was.len() }

    /// The same for the same mesh in the same size, worn with the same.
    fn key(&self) -> u64 {
        number([self.set].into_iter().chain((self.breasts != 0).then_some(u64::from(self.breasts))).chain(self.with.iter().copied()).chain(self.was.iter().copied()))
    }

    fn file(&self) -> PathBuf { format!("{:016x}.fit", self.key()).into() }

    fn bytes(&self) -> Vec<u8> {
        let lid = self.lid.as_deref().unwrap_or_default();
        let mut all = vec![LAID_OUT, self.garment, self.set, u64::from(self.breasts) << 32 | self.string as u64, self.lid.is_some() as u64, self.with.len() as u64, lid.len() as u64, self.was.len() as u64];
        all.extend(&self.with);
        all.extend(lid.iter().flat_map(|l| [l.0 as u64, u64::from(l.1) << 32 | u64::from(l.2)]));
        all.extend(self.was.iter().chain(&self.fitted));
        all.push(number(all.iter().copied()));
        all.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    /// `None` for anything that is not whole.
    fn of(all: &[u64]) -> Option<Fit> {
        let (sum, all) = all.split_last()?;
        let (&[LAID_OUT, garment, set, string, lid, with, lids, n], rest) = all.split_first_chunk::<8>()? else { return None };
        let [with, lids, n] = [with, lids, n].map(|n| usize::try_from(n).ok().filter(|n| *n <= all.len()));
        let (with, lids, n) = (with?, lids?, n?);
        if number(all.iter().copied()) != *sum || rest.len() != with + 2 * lids + 2 * n { return None }
        let (with, rest) = rest.split_at(with);
        let (lids, rest) = rest.split_at(2 * lids);
        let (was, fitted) = rest.split_at(n);
        let lid = (lid != 0).then(|| lids.chunks_exact(2).map(|l| (l[0] as usize, (l[1] >> 32) as u32, l[1] as u32)).collect());
        Some(Fit { was: was.to_vec(), fitted: fitted.to_vec(), garment, set, with: with.iter().copied().collect(), lid, string: string as u32 != 0, breasts: (string >> 32) as u32 })
    }
}

/// Keeps fits in `folder` from now on, and reads those that are there. Both on threads of ours. `say`: how many there were.
pub fn open(folder: PathBuf, say: impl FnOnce(String) + Send + 'static) {
    let (send, jobs) = mpsc::channel::<(Fit, bool)>();
    *lock(&DISK) = Some(send);
    std::thread::spawn(move || {
        if std::fs::create_dir_all(&folder).is_err() { return }
        let t = std::time::Instant::now();
        let old = read(&folder);
        let n = old.len();
        let mut kept = lock(&KEPT);
        let new = std::mem::replace(&mut *kept, old);
        new.into_iter().for_each(|f| { put(&mut kept, f); });
        drop(kept);
        say(format!("{n} fits kept from before are read, {:.0} ms", t.elapsed().as_secs_f32() * 1e3));
        for (fit, stays) in jobs {
            let at = folder.join(fit.file());
            if !stays { let _ = std::fs::remove_file(at); continue }
            // Whole or not at all, also when the game is closed meanwhile.
            let new = at.with_extension("new");
            if std::fs::write(&new, fit.bytes()).is_ok() { let _ = std::fs::rename(new, at); }
        }
    });
}

/// The fits in `folder`, the newest last. What is not one goes, if it is named like one.
fn read(folder: &Path) -> Vec<Fit> {
    let mut all: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "fit"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    all.sort();
    let (mut fits, mut room) = (Vec::new(), MOST);
    for (_, at) in all.into_iter().rev() {
        let Ok(b) = std::fs::read(&at) else { continue };
        let words: Vec<u64> = b.chunks_exact(8).map(|b| u64::from_le_bytes(b.try_into().unwrap_or_default())).collect();
        match Fit::of(&words).filter(|f| f.len() <= room) {
            Some(f) => { room -= f.len(); fits.push(f) }
            None => { let _ = std::fs::remove_file(at); }
        }
    }
    fits.reverse();
    fits
}

/// What it takes the place of. One for each size of her breasts: she may go back to that body.
fn put(kept: &mut Vec<Fit>, fit: Fit) -> Vec<Fit> {
    let old = kept.extract_if(.., |k| (k.set, &k.with) == (fit.set, &fit.with) && (k.breasts == fit.breasts || k.breasts == 0) && k.was == fit.was).collect();
    kept.push(fit);
    old
}

/// `rough`: it was worn only for a moment. Better than none, but never in place of another.
pub fn keep(fit: Fit, rough: bool) {
    if fit.was.len() != fit.fitted.len() || rough && lock(&KEPT).iter().any(|k| k.set == fit.set && (k.breasts == fit.breasts || k.breasts == 0) && k.was == fit.was) { return }
    let disk = lock(&DISK).clone();
    let tell = |f: &Fit, stays| if let Some(d) = &disk { let _ = d.send((f.clone(), stays)); };
    tell(&fit, true);
    let mut kept = lock(&KEPT);
    let key = fit.key();
    put(&mut kept, fit).iter().filter(|o| o.key() != key).for_each(|o| tell(o, false));
    let mut all: usize = kept.iter().map(Fit::len).sum();
    while all > MOST && kept.len() > 1 {
        let old = kept.remove(0);
        all -= old.len();
        tell(&old, false);
    }
}

fn holds(points: usize, all: &[u64]) -> bool {
    bytes(points + BOX, 8 * all.len()).is_some_and(|b| b.chunks_exact(8).zip(all).all(|(b, w)| b == w.to_le_bytes()))
}

/// Breasts that differ by so many twentieths of the game's own hold a garment much the same.
const ALIKE: u32 = 2;

/// Which of `kept` are for a mesh: `same` those with its points, `set` what is set for it, `worn` the garments there are.
/// `None`: not known yet, it is taken to be as it was the last time. Worn with something else it hangs much the same: far
/// nearer to how it will than as the game has it. So it does on breasts of another size, but one of these is taken first.
fn choose(kept: &[Fit], same: &[usize], set: Option<u64>, worn: &BTreeSet<u64>, breasts: u32) -> Kept {
    let Some(last) = same.last() else { return Kept::Nothing };
    let set = set.unwrap_or(kept[*last].set);
    let with = |k: &Fit| k.with.iter().chain([&k.garment]).collect::<BTreeSet<_>>() == worn.iter().collect();
    let fits = same.iter().copied().filter(|i| kept[*i].set == set);
    // The last of the best.
    match fits.max_by_key(|i| {
        let k = &kept[*i];
        let off = if breasts == 0 || k.breasts == 0 { ALIKE } else { k.breasts.abs_diff(breasts) };
        (off <= ALIKE, with(k), std::cmp::Reverse(off))
    }) {
        Some(i) => Kept::Fit(i),
        None => Kept::Otherwise,
    }
}

/// What came of putting fits back.
#[derive(Default)]
pub struct Back {
    /// So many meshes hold one now, and one of them is of a string top.
    pub meshes: usize,
    pub string: bool,
    /// Some are known, but not in the size they seem to be set to: vi_body may not know yet which items these are.
    pub unsure: bool,
    /// So many were on it before she wore it.
    pub ahead: usize,
    /// It is still being read what she wears.
    pub late: bool,
    /// Faces to leave out with them.
    pub lids: Vec<(Geometry, Words)>,
}

/// A piece, its drawables and their meshes.
#[cfg(windows)]
type Meshes = (Piece, Vec<usize>, Vec<Geometry>);

/// Pieces she wears, as last read.
#[cfg(windows)]
static READ: Mutex<Vec<Meshes>> = Mutex::new(Vec::new());

/// Only the three words that name drawables are followed.
#[cfg(windows)]
fn meshes_of(piece: &Piece) -> Meshes {
    let (mut at, mut all) = (Vec::new(), Vec::new());
    for word in DRAWABLES.map(|w| piece.words[w]).into_iter().filter(|w| crate::mem::plain(*w)) {
        if at.contains(&word) { continue }
        let Some(models) = crate::garment::drawable(word) else { continue };
        at.push(word);
        all.extend(models.into_iter().flat_map(|m| m.geometries));
    }
    (piece.clone(), at, all)
}

/// Reads ahead, on a thread of ours, what she wears: the game's own thread must not wait for it when she changes.
#[cfg(windows)]
pub fn learn(worn: &[Piece]) {
    for p in worn {
        if lock(&READ).iter().any(|l| l.0 == *p) { continue }
        let one = meshes_of(p);
        lock(&READ).push(one);
    }
}

/// So long the game's thread reads itself what came on. What is left then, such as of a whole outfit after a game start, is
/// read by a thread of ours first.
#[cfg(windows)]
const AT_ONCE: Duration = Duration::from_millis(4);

/// Whether enough is read of what she wears. `false`: it is being read, and soon will be.
#[cfg(windows)]
fn ready(worn: &[Piece]) -> bool {
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
    static BUSY: AtomicBool = AtomicBool::new(false);
    // What was read for, also where it had nothing to read.
    static LAST: Mutex<Vec<Piece>> = Mutex::new(Vec::new());
    if BUSY.load(SeqCst) { return false }
    if *lock(&LAST) == worn { return true }
    let mut read = lock(&READ);
    let start = Instant::now();
    let mut new = worn.iter().filter(|p| !read.iter().any(|l| l.0 == **p)).collect::<Vec<_>>().into_iter();
    while start.elapsed() < AT_ONCE {
        let Some(p) = new.next() else { return true };
        read.push(meshes_of(p));
    }
    if new.len() == 0 { return true }
    drop(read);
    BUSY.store(true, SeqCst);
    let worn = worn.to_vec();
    std::thread::spawn(move || { learn(&worn); *lock(&LAST) = worn; BUSY.store(false, SeqCst); });
    false
}

/// The meshes of what she wears: only a piece that came on since is read.
#[cfg(windows)]
fn meshes(worn: &[Piece]) -> Vec<Meshes> {
    let mut read = lock(&READ);
    // Where nothing was it is looked again: it may be there by now.
    *read = worn.iter().map(|p| read.iter().find(|l| l.0 == *p && !l.1.is_empty()).cloned().unwrap_or_else(|| meshes_of(p))).collect();
    read.clone()
}

/// Puts the kept fit on what she wears. `send`: tells the renderer of the first so many bytes of points.
#[cfg(windows)]
pub fn show(worn: &[Piece], send: impl Fn(usize, usize) -> bool) -> Back {
    let kept = lock(&KEPT);
    let mut shown = lock(&SHOWN);
    if kept.is_empty() { lock(&READ).clear(); return Back::default() }
    let hers = |shown: &[Shown]| shown.iter().filter(|s| s.ahead.is_none()).count();
    if !ready(worn) { return Back { meshes: hers(&shown), unsure: true, late: true, ..Back::default() } }
    let mut back = Back::default();
    // What was taken to be as the last time is looked at again once it is known what is set for it.
    shown.retain_mut(|s| {
        if !s.guess || s.ahead.is_some() { return true }
        if !crate::size::is_known(&s.drawables) { back.unsure = true; return true }
        s.guess = false;
        if crate::size::set(&s.drawables) == s.set { return true }
        s.back(&send);
        false
    });
    let found = meshes(worn);
    let mut known: Vec<(&[usize], Geometry, Vec<usize>)> = Vec::new();
    for (at, g) in found.iter().flat_map(|(_, at, all)| all.iter().map(move |g| (&at[..], g))) {
        let there = shown.iter().find(|s| s.points == g.points);
        if there.is_some_and(|s| s.ahead.is_none()) || known.iter().any(|k| k.1.points == g.points) { continue }
        let same = same_as(&kept, g, there);
        if !same.is_empty() { known.push((at, g.clone(), same)) }
    }
    let garments: BTreeSet<u64> = known.iter().flat_map(|k| &k.2).map(|i| kept[*i].garment).collect();
    let breasts = crate::size::breasts();
    for (drawables, g, same) in known {
        let set = crate::size::is_known(drawables).then(|| crate::size::set(drawables));
        back.unsure |= set.is_none();
        // One that was dressed before she wore it is hers from now on.
        let ahead = shown.iter().position(|s| s.points == g.points).map(|i| shown.swap_remove(i));
        match choose(&kept, &same, set, &garments, breasts) {
            Kept::Fit(i) => {
                let fit = &kept[i];
                let there = ahead.as_ref().is_some_and(|s| s.fitted == fit.fitted);
                back.ahead += usize::from(there);
                if there || fit.put_on(&g, &send) {
                    shown.push(fit.shown(&g, set.is_none(), drawables, None));
                    back.string |= fit.string;
                    back.lids.extend(fit.lid.clone().map(|l| (g, l)));
                }
            }
            other => {
                back.unsure |= other == Kept::Otherwise;
                if let Some(s) = ahead { s.back(&send) }
            }
        }
    }
    back.meshes = hers(&shown);
    back
}

/// Those of `kept` that are of this mesh, by its points as the game has them.
#[cfg(windows)]
fn same_as(kept: &[Fit], g: &Geometry, shown: Option<&Shown>) -> Vec<usize> {
    let n = g.count + crate::garment::BOX_WORDS;
    if !kept.iter().any(|k| k.was.len() == n) { return Vec::new() }
    let Some(mut there) = bytes(g.points + BOX, 8 * n).map(|b| b.to_vec()) else { return Vec::new() };
    if let Some(s) = shown && there.chunks_exact(8).zip(&s.fitted).all(|(b, w)| b == w.to_le_bytes()) {
        there = s.was.iter().flat_map(|w| w.to_le_bytes()).collect();
    }
    (0..kept.len()).filter(|i| kept[*i].was.len() == n && there.chunks_exact(8).zip(&kept[*i].was).all(|(b, w)| b == w.to_le_bytes())).collect()
}

/// A garment that is not worn so long after it was last said to come gets the game's own points back.
const COMES: Duration = Duration::from_secs(1);

/// Puts kept fits on what is loaded for her but not worn yet, `coming` its drawables, so that it is right in the first frame it
/// is seen in. On how many meshes.
#[cfg(windows)]
pub fn ahead(coming: &[usize], now: Instant, send: impl Fn(usize, usize) -> bool) -> usize {
    // Looked at once each time they come.
    static SEEN: Mutex<Vec<usize>> = Mutex::new(Vec::new());
    let mut seen = lock(&SEEN);
    let mut shown = lock(&SHOWN);
    if !shown.iter().any(|s| s.ahead.is_some()) && coming.is_empty() { seen.clear(); return 0 }
    shown.retain_mut(|s| {
        let Some(said) = &mut s.ahead else { return true };
        if s.drawables.iter().any(|d| coming.contains(d)) { *said = now }
        if now.saturating_duration_since(*said) < COMES { return true }
        s.back(&send);
        false
    });
    seen.retain(|d| coming.contains(d));
    let new: Vec<usize> = coming.iter().copied().filter(|d| !seen.contains(d)).collect();
    if new.is_empty() { return 0 }
    let kept = lock(&KEPT);
    let worn: Vec<usize> = lock(&READ).iter().flat_map(|r| r.1.clone()).collect();
    let mut known = Vec::new();
    let start = Instant::now();
    for at in new {
        // The rest in the next frame.
        if start.elapsed() > AT_ONCE { break }
        // What she has on is not ours to dress here.
        if worn.contains(&at) { seen.push(at); continue }
        let Some(models) = crate::garment::drawable(at) else { continue };
        seen.push(at);
        for g in models.into_iter().flat_map(|m| m.geometries) {
            if shown.iter().any(|s| s.points == g.points) { continue }
            let same = same_as(&kept, &g, None);
            if !same.is_empty() { known.push((at, g, same)) }
        }
    }
    let garments: BTreeSet<u64> = known.iter().flat_map(|k| &k.2).map(|i| kept[*i].garment).collect();
    let (breasts, before) = (crate::size::breasts(), shown.len());
    for (at, g, same) in known {
        let set = crate::size::is_known(&[at]).then(|| crate::size::set(&[at]));
        if let Kept::Fit(i) = choose(&kept, &same, set, &garments, breasts) && kept[i].put_on(&g, &send) {
            shown.push(kept[i].shown(&g, set.is_none(), &[at], Some(now)));
        }
    }
    shown.len() - before
}

#[cfg(windows)]
impl Fit {
    fn put_on(&self, g: &Geometry, send: &impl Fn(usize, usize) -> bool) -> bool {
        crate::original::keep(g.points, self.was.clone());
        write(g.points + BOX, &self.fitted) && send(g.points, HEADER + 8 * g.count)
    }

    fn shown(&self, g: &Geometry, guess: bool, drawables: &[usize], ahead: Option<Instant>) -> Shown {
        Shown { points: g.points, was: self.was.clone(), fitted: self.fitted.clone(), set: self.set, guess, drawables: drawables.to_vec(), ahead }
    }
}

/// The solver reads the game's own points, not the fit shown on them.
pub fn original(points: usize, all: &mut [u8]) {
    if let Some(s) = lock(&SHOWN).iter().find(|s| s.points == points) {
        swap(all, &s.was, &s.fitted);
    }
}

fn swap(all: &mut [u8], was: &[u64], fitted: &[u64]) {
    let Some(there) = all.get_mut(BOX..BOX + 8 * fitted.len()) else { return };
    if there.chunks_exact(8).zip(fitted).all(|(b, w)| b == w.to_le_bytes()) {
        there.chunks_exact_mut(8).zip(was).for_each(|(b, w)| b.copy_from_slice(&w.to_le_bytes()));
    }
}

/// The mesh is the solver's from now on: what it holds, if it held a kept fit.
pub fn take(points: usize) -> Option<Vec<u64>> {
    let mut shown = lock(&SHOWN);
    let i = shown.iter().position(|s| s.points == points)?;
    let fitted = shown.swap_remove(i).fitted;
    holds(points, &fitted).then_some(fitted)
}

/// The game's own points again wherever the solver has not taken over. Not on what comes: [`ahead`] sees to that.
#[cfg(windows)]
pub fn undo(send: impl Fn(usize, usize) -> bool) {
    lock(&SHOWN).retain(|s| { if s.ahead.is_none() { s.back(&send) } s.ahead.is_some() });
}

#[cfg(windows)]
impl Shown {
    fn back(&self, send: &impl Fn(usize, usize) -> bool) {
        if holds(self.points, &self.fitted) && write(self.points + BOX, &self.was) { send(self.points, HEADER + 8 * (self.was.len() - crate::garment::BOX_WORDS)); }
        crate::original::forget(self.points);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fit_is_only_for_the_same_size_and_what_it_was_worn_with() {
        let fit = |garment, set, with: &[u64]| Fit { was: vec![garment], fitted: vec![0], garment, set, with: with.iter().copied().collect(), lid: None, string: false, breasts: 0 };
        let kept = [fit(1, 50, &[]), fit(1, 70, &[]), fit(1, 50, &[2]), fit(2, 50, &[1])];
        let worn = |g: &[u64]| g.iter().copied().collect::<BTreeSet<u64>>();
        let same = [0, 1, 2];
        assert_eq!(choose(&kept, &same, Some(50), &worn(&[1]), 0), Kept::Fit(0));
        assert_eq!(choose(&kept, &same, Some(70), &worn(&[1]), 0), Kept::Fit(1));
        assert_eq!(choose(&kept, &same, Some(50), &worn(&[1, 2]), 0), Kept::Fit(2), "under the jacket");
        assert_eq!(choose(&kept, &same, Some(70), &worn(&[1, 2]), 0), Kept::Fit(1), "with something it was not worn with yet");
        assert_eq!(choose(&kept, &same, None, &worn(&[1]), 0), Kept::Fit(0), "the size of the last time");
        assert_eq!(choose(&kept, &same, Some(60), &worn(&[1]), 0), Kept::Otherwise);
        assert_eq!(choose(&kept, &[3], Some(50), &worn(&[2]), 0), Kept::Fit(3), "the jacket without the top");
        assert_eq!(choose(&kept, &[], Some(50), &worn(&[1]), 0), Kept::Nothing);
    }

    #[test]
    fn a_fit_for_breasts_of_her_size_goes_first() {
        let fit = |breasts, with: &[u64]| Fit { was: vec![0xB0D1, 1], fitted: vec![u64::from(breasts), with.len() as u64], garment: 902, set: 50, with: with.iter().copied().collect(), lid: None, string: false, breasts };
        let worn = |g: &[u64]| g.iter().copied().collect::<BTreeSet<u64>>();
        let all = [fit(20, &[]), fit(30, &[]), fit(0, &[7]), fit(31, &[7])];
        let of = |breasts, w: &[u64]| choose(&all, &[0, 1, 2, 3], Some(50), &worn(w), breasts);
        assert_eq!(of(20, &[902]), Kept::Fit(0), "back to the body before");
        assert_eq!(of(30, &[902]), Kept::Fit(1));
        assert_eq!(of(30, &[902, 7]), Kept::Fit(3), "under the jacket");
        assert_eq!(of(50, &[902, 7]), Kept::Fit(2), "better one of nobody knows who than of another");
        // Each body keeps its own, and one of nobody knows who makes room.
        let kept = || lock(&KEPT).iter().filter(|k| k.was == [0xB0D1, 1]).map(|k| k.breasts).collect::<Vec<_>>();
        keep(fit(0, &[]), false);
        keep(fit(20, &[]), false);
        keep(fit(30, &[]), true);
        keep(fit(30, &[]), false);
        keep(fit(20, &[]), false);
        assert_eq!(kept(), [30, 20]);
        assert_eq!(all.iter().map(Fit::file).collect::<BTreeSet<_>>().len(), 4, "a file each");
    }

    #[test]
    fn a_fit_of_a_moment_never_takes_the_place_of_a_settled_one() {
        // Points no other test keeps.
        let fit = |fitted, with: &[u64]| Fit { was: vec![0x5EED, 1], fitted: vec![fitted, 0], garment: 901, set: 50, with: with.iter().copied().collect(), lid: None, string: false, breasts: 0 };
        let kept = || lock(&KEPT).iter().filter(|k| k.was == [0x5EED, 1]).map(|k| k.fitted[0]).collect::<Vec<_>>();
        keep(fit(1, &[]), true);
        assert_eq!(kept(), [1], "better than none");
        keep(fit(2, &[]), true);
        assert_eq!(kept(), [1], "no better than the one there is");
        keep(fit(3, &[]), false);
        assert_eq!(kept(), [3], "worn for longer");
        keep(fit(4, &[7]), true);
        assert_eq!(kept(), [3], "nor beside one worn with something else");
        keep(fit(5, &[7]), false);
        assert_eq!(kept(), [3, 5]);
    }

    #[test]
    fn a_fit_is_there_again_after_a_start() {
        let folder = std::env::temp_dir().join(format!("ogc-fits-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let fit = |garment, set, lid| Fit { was: vec![garment, 2, 3], fitted: vec![4, 5, u64::MAX], garment, set, with: [8, 9].into(), lid, string: true, breasts: garment as u32 - 1 };
        let all = [fit(1, 50, Some(vec![(12, 7, u32::MAX), (16, u32::MAX, 3)])), fit(2, 60, None), fit(3, 60, Some(vec![]))];
        for (i, f) in all.iter().enumerate() {
            let at = folder.join(f.file());
            std::fs::write(&at, f.bytes()).unwrap();
            std::fs::File::options().write(true).open(&at).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(100 - i as u64)).unwrap();
        }
        // Cut short, with one bit changed, and somebody else's.
        std::fs::write(folder.join("cut.fit"), &all[0].bytes()[..80]).unwrap();
        let mut b = all[0].bytes();
        b[90] ^= 1;
        std::fs::write(folder.join("changed.fit"), b).unwrap();
        std::fs::write(folder.join("note.txt"), "x").unwrap();
        let back = read(&folder);
        assert_eq!(back, [all[2].clone(), all[1].clone(), all[0].clone()], "the newest last");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 4, "only what is not whole is gone");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_fit_shown_is_read_as_the_game_had_it() {
        let bytes = |w: &[u64]| [vec![0u8; BOX], w.iter().flat_map(|w| w.to_le_bytes()).collect()].concat();
        let mut all = bytes(&[7, 8, 9]);
        swap(&mut all, &[1, 2, 3], &[7, 8, 9]);
        assert_eq!(all, bytes(&[1, 2, 3]));
        // Somebody else's points stay.
        let mut all = bytes(&[4, 5, 6]);
        swap(&mut all, &[1, 2, 3], &[7, 8, 9]);
        assert_eq!(all, bytes(&[4, 5, 6]));
    }
}
