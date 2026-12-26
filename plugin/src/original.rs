//! The game's own points of the meshes that hold ours, for plugins that want to know how a garment was made.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

static KEPT: Mutex<Option<HashMap<usize, Arc<Vec<u64>>>>> = Mutex::new(None);

/// `points`: where the mesh's points are. `was`: what the game had there from `garment::BOX` on.
pub fn keep(points: usize, was: Vec<u64>) {
    KEPT.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().insert(points, Arc::new(was));
}

pub fn forget(points: usize) {
    if let Some(all) = KEPT.lock().unwrap_or_else(|e| e.into_inner()).as_mut() { all.remove(&points); }
}

/// Copies the four words of the box and then the points to `out`, which has room for `words` of 8 bytes. How many were
/// written; 0 when that mesh holds the game's own points, or when `out` is too small. From any thread.
///
/// # Safety
/// `out` must be good for `words` words.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogc_cloth_original(points: u64, out: *mut u64, words: u32) -> u32 {
    let was = KEPT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|all| all.get(&(points as usize)).cloned());
    let Some(was) = was.filter(|w| !out.is_null() && w.len() <= words as usize) else { return 0 };
    unsafe { std::ptr::copy_nonoverlapping(was.as_ptr(), out, was.len()) };
    was.len() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_is_given_and_forgotten() {
        keep(0x7000, vec![1, 2, 3, 4, 5]);
        let mut out = [0u64; 6];
        let mut ask = |at, n| unsafe { ogc_cloth_original(at, out.as_mut_ptr(), n) };
        assert_eq!((ask(0x7000, 4), ask(0x7008, 6), ask(0x7000, 6)), (0, 0, 5));
        forget(0x7000);
        assert_eq!(ask(0x7000, 6), 0);
        assert_eq!(out[..5], [1, 2, 3, 4, 5]);
    }
}
