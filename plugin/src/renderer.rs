//! Tells the runner that bytes of a point buffer changed, so that the graphics card gets them. The way to find the
//! runner's own function is Modmee's (`core/renderer_call.hpp`, GPL-3.0-or-later), by way of VICBBE's `face_mesh.rs`.
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleA;
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_IMAGE, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE,
    PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery,
};

use crate::mem::read;
use crate::runner_callback::{Name, follow_callback, leaves_for_nothing};

/// The game's fill of a vertex buffer, which the runner replaces with its own, and its three window globals.
const FILL: usize = 0x009B_1CC0;
const WINDOWS: [usize; 3] = [0x09E1_DAC0, 0x09E1_DAC8, 0x09E1_DAD0];

type Refresh = unsafe extern "system" fn(*const [u64; 3], usize, usize);
type Note = unsafe extern "system" fn(*const [u64; 3]);
type Pieces = unsafe extern "system" fn(usize, usize);

#[derive(Clone, Copy)]
pub enum Renderer {
    Whole(Refresh),
    Split(Note, Pieces),
}

/// `true` when `len` bytes at `at` lie in the runner's own program, in code or in data.
fn in_runner(at: usize, len: usize, code: bool) -> bool {
    let mut m: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    let size = size_of::<MEMORY_BASIC_INFORMATION>();
    if unsafe { VirtualQuery(at as _, &mut m, size) } != size {
        return false;
    }
    let runs = matches!(
        m.Protect & 0xff,
        PAGE_EXECUTE | PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY
    );
    m.AllocationBase == unsafe { GetModuleHandleA(std::ptr::null()) }
        && m.State == MEM_COMMIT
        && m.Type == MEM_IMAGE
        && m.Protect & (PAGE_NOACCESS | PAGE_GUARD) == 0
        && runs == code
        && at - m.BaseAddress as usize + len <= m.RegionSize
}

impl Renderer {
    /// `Ok(None)`: not there yet, ask again later. `Err`: this runner does it in a way that is not understood.
    pub fn find(base: usize) -> Result<Option<Renderer>, &'static str> {
        let Some(jump) = read::<[u8; 5]>(base + FILL).filter(|j| j[0] == 0xE9) else { return Ok(None) };
        let by = i32::from_le_bytes([jump[1], jump[2], jump[3], jump[4]]);
        let mut hook = (base + FILL + 5).wrapping_add_signed(by as isize);
        if !in_runner(hook, 0x100, true) {
            // `jmp [rip+0]; <address>` near the game, where the runner's own code is out of reach.
            match read::<[u8; 14]>(hook) {
                Some([0xFF, 0x25, 0, 0, 0, 0, to @ ..]) => hook = usize::from_le_bytes(to),
                _ => return Ok(None),
            }
            if !in_runner(hook, 0x100, true) {
                return Ok(None);
            }
        }
        let code = read::<[u8; 0x100]>(hook).ok_or("its callback cannot be read")?;
        let slot = |at: usize| {
            let to = if in_runner(at, 8, false) { read::<usize>(at) } else { None };
            match WINDOWS.iter().position(|w| to == Some(base + w)) {
                Some(0) => Name::SlotA,
                Some(1) => Name::SlotSize,
                Some(_) => Name::SlotB,
                None => Name::Unknown,
            }
        };
        let found = follow_callback(&code, hook, slot).ok_or("its callback is not understood")?;
        let start = read::<[u8; 0x80]>(found.filled).filter(|_| in_runner(found.filled, 0x80, true));
        if !start.is_some_and(|s| leaves_for_nothing(&s, found.note.is_none())) {
            return Err("its refresh is not understood");
        }
        Ok(Some(match found.note {
            None => Renderer::Whole(unsafe { std::mem::transmute::<usize, Refresh>(found.filled) }),
            Some(note) if in_runner(note, 16, true) => unsafe {
                Renderer::Split(
                    std::mem::transmute::<usize, Note>(note),
                    std::mem::transmute::<usize, Pieces>(found.filled),
                )
            },
            Some(_) => return Err("its window call is not understood"),
        }))
    }

    /// Whether a place lies in the memory the runner is told about.
    pub fn holds(self, base: usize, at: usize, len: usize) -> bool {
        let [Some(a), Some(size), Some(_)] = WINDOWS.map(|w| read::<usize>(base + w)) else { return false };
        at >= a && at + len <= a.saturating_add(size)
    }

    /// Script thread only. `false`: the game's window for these buffers is not there yet.
    pub fn show(self, base: usize, at: usize, len: usize) -> bool {
        let [Some(a), Some(size), Some(b)] = WINDOWS.map(|w| read::<u64>(base + w)) else { return false };
        if size == 0 {
            return false;
        }
        let windows = [a, size, b];
        unsafe {
            match self {
                Renderer::Whole(filled) => filled(&windows, at, len),
                Renderer::Split(note, filled) => {
                    note(&windows);
                    filled(at, len);
                }
            }
        }
        true
    }
}
