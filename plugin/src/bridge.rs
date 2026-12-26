//! The switch for the straight cloth between the breasts. vi_body knows which item a worn piece is and what the user chose for
//! it; here is what the piece's own shape says. Both are asked by the address of any of a piece's drawables.
use std::collections::HashMap;
use std::sync::Mutex;

/// More pieces than this are not remembered.
const MOST: usize = 4096;

static RULE: Mutex<Option<HashMap<usize, i32>>> = Mutex::new(None);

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
