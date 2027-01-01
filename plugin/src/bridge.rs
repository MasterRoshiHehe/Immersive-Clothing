//! The switch for the straight cloth between the breasts. vi_body knows which item a worn piece is and what the user chose for
//! it; here is what the piece's own shape says. Both are asked by the address of any of a piece's drawables.
use std::collections::HashMap;
use std::sync::Mutex;

/// More pieces than this are not remembered.
const MOST: usize = 4096;

static RULE: Mutex<Option<HashMap<usize, i32>>> = Mutex::new(None);
/// Drawables that hang from her breasts however long they are: towels.
static DRAPE: Mutex<Vec<usize>> = Mutex::new(Vec::new());

static TAUT: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());

/// Whether a garment is one of those pulled taut between the breasts.
pub fn note_taut(drawables: &[usize], is: bool) {
    let Ok(mut all) = TAUT.lock() else { return };
    all.retain(|d| !drawables.contains(d));
    if is { all.extend(drawables) }
}

pub fn taut(drawables: &[usize]) -> bool {
    TAUT.lock().is_ok_and(|all| drawables.iter().any(|d| all.contains(d)))
}

pub fn note_drape(drawables: &[usize], does: bool) {
    let mut all = DRAPE.lock().unwrap_or_else(|e| e.into_inner());
    all.retain(|d| !drawables.contains(d));
    if does { all.extend_from_slice(drawables) }
}

pub fn drapes(drawables: &[usize]) -> bool {
    let all = DRAPE.lock().unwrap_or_else(|e| e.into_inner());
    drawables.iter().any(|d| all.contains(d))
}

#[cfg(windows)]
fn ask() -> Option<extern "system" fn(u64) -> i32> {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    let m = unsafe { GetModuleHandleA(c"vi_body.asi".as_ptr().cast()) };
    let at = if m.is_null() { None } else { unsafe { GetProcAddress(m, c"vi_body_bridge".as_ptr().cast()) } }?;
    Some(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, extern "system" fn(u64) -> i32>(at) })
}

/// Tests: BRIDGE=0 or 1 is what the user chose for everything.
#[cfg(not(windows))]
fn ask() -> Option<extern "system" fn(u64) -> i32> {
    extern "system" fn say(_: u64) -> i32 { std::env::var("BRIDGE").ok().and_then(|v| v.parse().ok()).unwrap_or(-1) }
    Some(say)
}

/// What the user chose for a piece. `None`: nothing, the rule decides.
pub fn chosen(drawables: &[usize]) -> Option<bool> {
    let ask = ask()?;
    drawables.iter().map(|d| ask(*d as u64)).find(|a| *a == 0 || *a == 1).map(|a| a == 1)
}

#[cfg(windows)]
fn ask_ease() -> Option<extern "system" fn(u64) -> f32> {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    let m = unsafe { GetModuleHandleA(c"vi_body.asi".as_ptr().cast()) };
    let at = if m.is_null() { None } else { unsafe { GetProcAddress(m, c"vi_body_top_ease".as_ptr().cast()) } }?;
    Some(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, extern "system" fn(u64) -> f32>(at) })
}

/// Tests: EASE is that of everything.
#[cfg(not(windows))]
fn ask_ease() -> Option<extern "system" fn(u64) -> f32> {
    extern "system" fn say(_: u64) -> f32 { std::env::var("EASE").ok().and_then(|v| v.parse().ok()).unwrap_or(-1.0) }
    Some(say)
}

/// How far off her skin below the nipple a top is made, in mm: up to the first it is tight, from the second on loose. vi_body
/// measures it and presses her breasts together under a tight one, so both go by the same number.
const EASE: [f32; 2] = [12.0, 15.5];
/// Made smaller it is tight all the same: down to the first size, and not at all from the second on.
const SMALL: [f32; 2] = [0.6, 0.9];

/// How loose a piece is, from 0 to 1. Not known: 0.
pub fn loose(drawables: &[usize]) -> f32 {
    let Some(ask) = ask_ease() else { return 0.0 };
    let ease = drawables.iter().map(|d| ask(*d as u64)).find(|e| e.is_finite() && *e >= 0.0).unwrap_or(0.0);
    let share = |v: f32, [from, to]: [f32; 2]| ((v - from) / (to - from)).clamp(0.0, 1.0);
    share(ease, EASE) * share(crate::size::chosen(drawables), SMALL)
}

pub fn note(drawables: &[usize], across: Option<bool>) {
    let mut all = RULE.lock().unwrap_or_else(|e| e.into_inner());
    let all = all.get_or_insert_default();
    if all.len() > MOST {
        all.clear();
    }
    drawables.iter().for_each(|d| { all.insert(*d, across.map_or(-1, i32::from)); });
}

/// For the menu: 1 when the rule gives this piece the bridge, 0 when not, -1 when it was not looked at, doesn't cover the
/// breasts or has no cloth between them. The user's choice is not in it.
#[unsafe(no_mangle)]
pub extern "system" fn ogc_cloth_bridge(drawable: u64) -> i32 {
    RULE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|r| r.get(&(drawable as usize)).copied()).unwrap_or(-1)
}
