//! The fit a string top had is kept and put back the moment it is worn again: the solver needs seconds, and till it is
//! done the top would show as the game has it.
use std::sync::Mutex;

use crate::garment::BOX;
#[cfg(windows)]
use crate::garment::{HEADER, Piece};
use crate::mem::bytes;
#[cfg(windows)]
use crate::mem::write;

/// From `garment::BOX` on: what the game has there, and what we had there.
type Fit = (Vec<u64>, Vec<u64>);
static KEPT: Mutex<Vec<Fit>> = Mutex::new(Vec::new());
/// Meshes that hold a kept fit and are not the solver's yet, by where their points are.
static SHOWN: Mutex<Vec<(usize, Fit)>> = Mutex::new(Vec::new());
const MOST: usize = 64;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn keep(was: Vec<u64>, fitted: Vec<u64>) {
    if was.len() != fitted.len() { return }
    let mut kept = lock(&KEPT);
    kept.retain(|k| k.0 != was);
    kept.push((was, fitted));
    if kept.len() > MOST { kept.remove(0); }
}

fn holds(points: usize, all: &[u64]) -> bool {
    bytes(points + BOX, 8 * all.len()).is_some_and(|b| b.chunks_exact(8).zip(all).all(|(b, w)| b == w.to_le_bytes()))
}

/// Puts the kept fit on what she wears. `send`: tells the renderer of the first so many bytes of points. How many meshes
/// hold one now.
#[cfg(windows)]
pub fn show(worn: &[Piece], send: impl Fn(usize, usize) -> bool) -> usize {
    let kept = lock(&KEPT);
    let mut shown = lock(&SHOWN);
    if kept.is_empty() { return 0 }
    for g in crate::wear::find(worn).iter().flat_map(|f| &f.models).flat_map(|m| &m.geometries) {
        if shown.iter().any(|s| s.0 == g.points) { continue }
        let Some(fit) = kept.iter().find(|k| k.0.len() == g.count + crate::garment::BOX_WORDS && holds(g.points, &k.0)) else { continue };
        crate::original::keep(g.points, fit.0.clone());
        if write(g.points + BOX, &fit.1) && send(g.points, HEADER + 8 * g.count) {
            shown.push((g.points, fit.clone()));
        }
    }
    shown.len()
}

/// The solver reads the game's own points, not the fit shown on them.
pub fn original(points: usize, all: &mut [u8]) {
    if let Some((_, (was, fitted))) = lock(&SHOWN).iter().find(|s| s.0 == points) {
        swap(all, was, fitted);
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
    let i = shown.iter().position(|s| s.0 == points)?;
    let (_, (_, fitted)) = shown.swap_remove(i);
    holds(points, &fitted).then_some(fitted)
}

/// The game's own points again wherever the solver has not taken over.
#[cfg(windows)]
pub fn undo(send: impl Fn(usize, usize) -> bool) {
    for (points, (was, fitted)) in std::mem::take(&mut *lock(&SHOWN)) {
        if holds(points, &fitted) && write(points + BOX, &was) { send(points, HEADER + 8 * (was.len() - crate::garment::BOX_WORDS)); }
        crate::original::forget(points);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
