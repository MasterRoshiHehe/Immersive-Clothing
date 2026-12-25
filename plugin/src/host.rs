//! The mod loader's side: where the game is, and a script of our own on the game's script thread.
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleFileNameW, GetModuleHandleA,
    GetModuleHandleExW, GetProcAddress,
};

use crate::mem::{pointer, read};

/// PE time stamp of the 1.0.2.1 game program, as `getGameVersion` gives it.
const GAME_BUILD: u32 = 1_794_606_036;
const PLAYER: usize = 0x0AB5_6E38;
/// Not zero while the game changes who is played.
const SWITCH_BUSY: usize = 0x0A95_15A0;
const SKELETON_OF: usize = 0x04E2_58A0;
const BONE_OF_NAME: usize = 0x0007_46E0;

static WAIT: OnceLock<unsafe extern "C" fn(u32)> = OnceLock::new();
static BASE: OnceLock<usize> = OnceLock::new();

pub fn base() -> usize {
    BASE.get().copied().unwrap_or(0)
}

/// Script only: gives the game the turn, for one frame with 0.
pub fn wait(ms: u32) {
    if let Some(f) = WAIT.get() {
        unsafe { f(ms) }
    }
}

pub fn player() -> Option<usize> {
    (read::<u8>(base() + SWITCH_BUSY) == Some(0)).then(|| pointer(base() + PLAYER)).flatten()
}

/// Script only.
pub fn skeleton(person: usize) -> Option<usize> {
    let f: unsafe extern "system" fn(usize) -> usize = unsafe { std::mem::transmute(base() + SKELETON_OF) };
    let s = unsafe { f(person) };
    crate::mem::plain(s).then_some(s)
}

/// Script only: the number of a bone.
pub fn bone(skeleton: usize, name: u32) -> Option<i32> {
    let f: unsafe extern "system" fn(usize, u32, *mut i32) -> u8 = unsafe { std::mem::transmute(base() + BONE_OF_NAME) };
    let mut n = -1;
    (unsafe { f(skeleton, name, &mut n) } != 0 && n >= 0).then_some(n)
}

/// Our own module, which also stays loaded from now on: the game has the address of our script.
fn own_module(flags: u32) -> HMODULE {
    let mut m: HMODULE = std::ptr::null_mut();
    unsafe { GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | flags, start as *const () as _, &mut m) };
    m
}

/// A folder of ours beside the plugin.
pub fn folder() -> Option<PathBuf> {
    let mut name = [0u16; 1024];
    let n = unsafe { GetModuleFileNameW(own_module(0), name.as_mut_ptr(), name.len() as u32) } as usize;
    let at = PathBuf::from(String::from_utf16_lossy(name.get(..n)?)).parent()?.join("ogc-cloth");
    std::fs::create_dir_all(&at).ok()?;
    Some(at)
}

/// Waits for the game, then has the loader run `script`. `Err` when this is not the game version we know.
pub fn start(script: extern "C" fn()) -> Result<(), String> {
    type Register = unsafe extern "C" fn(*mut c_void, extern "C" fn());
    let module = own_module(GET_MODULE_HANDLE_EX_FLAG_PIN);
    for _ in 0..1200 {
        let host = unsafe { GetModuleHandleA(b"ViceHook.dll\0".as_ptr()) };
        if !host.is_null() {
            let get = |n: &[u8]| unsafe { GetProcAddress(host, n.as_ptr()) }.ok_or("ViceHook.dll lacks a function");
            let (base, version) = unsafe {
                let base: extern "C" fn() -> usize = std::mem::transmute(get(b"getGameBase\0")?);
                let version: extern "C" fn() -> u32 = std::mem::transmute(get(b"getGameVersion\0")?);
                (base(), version())
            };
            if base != 0 {
                if version != GAME_BUILD {
                    return Err(format!("not game build 1.0.2.1 ({version}), nothing is done"));
                }
                let register: Register = unsafe { std::mem::transmute(get(b"scriptRegister\0")?) };
                let _ = WAIT.set(unsafe { std::mem::transmute(get(b"scriptWait\0")?) });
                let _ = BASE.set(base);
                unsafe { register(module, script) };
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Err("the game was not found in five minutes".to_owned())
}
