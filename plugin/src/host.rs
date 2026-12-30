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

use crate::mem::{bytes, pointer, read};
use crate::world::Place;

/// PE time stamp of the 1.0.2.1 game program, as `getGameVersion` gives it.
const GAME_BUILD: u32 = 1_794_606_036;
const PLAYER: usize = 0x0AB5_6E38;
/// Not zero while the game changes who is played.
const SWITCH_BUSY: usize = 0x0A95_15A0;
const SKELETON_OF: usize = 0x04E2_58A0;
const BONE_OF_NAME: usize = 0x0007_46E0;

/// The game's list of its open screens, the question whether one is, and the name of the one for clothes and shops.
const SCREENS: usize = 0x0999_ABD8;
const SCREEN_OPEN: usize = 0x0006_E5D0;
const CLOTHES: u32 = 0x4CE0_2008;
/// The game's list of all people.
const PEOPLE: usize = 0x0ABB_6918;
/// In a person: the model it was made from, what kind of thing it is, and flags with whether it is seen as the lowest.
const MODEL: usize = 0x20;
const KIND: usize = 0x30;
const PERSON: u8 = 3;
const PLACE: usize = 0x70;
const ITS_X: usize = 0x40;
/// Where a bone of a person is in the world, as vi_body asks for it (`RVA_GET_ENTITY_BONE_POS`).
const BONE_PLACE: usize = 0x00AA_A700;
/// In a model: its key, and the one of Lucia, as VICBBE has them (`MI_KEY64_OFF` and `LUCIA_MODEL_KEY`, GPL-3).
const KEY: usize = 0x60;
const LUCIA: u64 = 0x6B13_B6B4_3F95_9856;

/// Natives: the player's number, and what a person does with a phone (9 while it is out, below 0 without one).
const PLAYER_NUMBER: u64 = 0x6471_F11F_F69D_8A77;
const PHONE_STATE: u64 = 0xA056_7FFC_02A3_0D36;
const IN_A_CAR: u64 = 0xE2DA_35F4_6685_4298;

/// The loader's way to call the game's own script functions.
struct Natives {
    begin: unsafe extern "C" fn(u64),
    give: unsafe extern "C" fn(u64),
    call: unsafe extern "C" fn() -> *const u64,
}

static NATIVES: OnceLock<Natives> = OnceLock::new();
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

/// How high a person is in the world. Read as vi_body has it (`ENT_POS_OFF`).
pub fn height(person: usize) -> Option<f32> {
    read::<f32>(person + PLACE + 8).filter(|z| z.is_finite())
}

/// Where a person is in the world: x and y in parts of 32 m and what is over, and the way its own x points. As vi_body reads it
/// (`unpack_world_pos`).
pub fn place(person: usize) -> Option<Place> {
    let [x, y, _] = read::<[f32; 3]>(person + PLACE)?;
    let part = read::<[i16; 2]>(person + PLACE + 12)?;
    let [ax, ay] = read::<[f32; 2]>(person + ITS_X)?;
    let p = Place { x: f64::from(x) + 32.0 * f64::from(part[0]), y: f64::from(y) + 32.0 * f64::from(part[1]), turn: ay.atan2(ax) };
    (p.x.is_finite() && p.y.is_finite() && p.turn.is_finite() && ax.hypot(ay) > 0.3).then_some(p)
}

/// Script only: which way in the world it is from one bone to another, as an angle. Asks the game itself.
pub fn from_to(person: usize, a: u32, b: u32) -> Option<f32> {
    #[repr(align(16))]
    struct Four([f32; 4]);
    let f: unsafe extern "system" fn(usize, u32, *mut Four) -> u8 = unsafe { std::mem::transmute(base() + BONE_PLACE) };
    let at = |bone: u32| { let mut to = Four([0.0; 4]); (unsafe { f(person, bone, &mut to) } != 0 && to.0[..3].iter().all(|v| v.is_finite())).then_some(to.0) };
    let (a, b) = (at(a)?, at(b)?);
    let (x, y) = (b[0] - a[0], b[1] - a[1]);
    (0.03..1.0).contains(&x.hypot(y)).then(|| y.atan2(x))
}

/// Script only: the state of the phone of the person played, above 0 while it is out. `None` when the game does not say.
pub fn phone() -> Option<i32> {
    let who = ask(PLAYER_NUMBER, &[]).filter(|w| w[0] != 0)?;
    ask(PHONE_STATE, &who).map(|s| s[0] as u32 as i32)
}

/// Script only: whether the person played is in a car or on a bike. Also when the game does not say.
pub fn rides() -> bool {
    let is = || {
        let who = ask(PLAYER_NUMBER, &[]).filter(|w| w[0] != 0)?;
        ask(IN_A_CAR, &[who[0], who[1], 0, 0, 0])
    };
    is().is_none_or(|s| s[0] as u8 != 0)
}

fn ask(name: u64, with: &[u64]) -> Option<[u64; 2]> {
    let n = NATIVES.get()?;
    // A person's handle has two halves, and both have to be given.
    unsafe {
        (n.begin)(name);
        with.iter().for_each(|v| (n.give)(*v));
        let to = (n.call)();
        if to.is_null() { None } else { Some([*to, *to.add(1)]) }
    }
}

pub fn player() -> Option<usize> {
    (read::<u8>(base() + SWITCH_BUSY) == Some(0)).then(|| pointer(base() + PLAYER)).flatten()
}

/// Script only: whether the screen on which clothes are chosen is open.
fn choosing() -> bool {
    let list = || {
        let all = pointer(base() + SCREENS)?;
        Some((pointer(all + 0x20)?, read::<u16>(all + 0x28).filter(|n| *n > 0)?))
    };
    let f: unsafe extern "system" fn(usize, u16, u32) -> u8 = unsafe { std::mem::transmute(base() + SCREEN_OPEN) };
    list().is_some_and(|(at, n)| unsafe { f(at, n, CLOTHES) != 0 })
}

/// The figure that shows the clothes while they are chosen: a second person of the player's own model. How it is told apart
/// is VICBBE's work (`is_shop_preview` and `for_each_live_human_ped`, GPL-3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Figure {
    pub person: usize,
    /// Its turn number in the game's list, which changes when its place is given to somebody else.
    turn: (usize, u32),
    model: usize,
}

impl Figure {
    /// Script only. `old` stays as long as it is there.
    pub fn find(player: usize, old: Option<Figure>) -> Option<Figure> {
        if !choosing() {
            return None;
        }
        if let Some(f) = old.filter(|f| f.person != player && f.there() && f.seen()) {
            return Some(f);
        }
        let model = pointer(player + MODEL)?;
        people()?.map(|(person, turn)| Figure { person, turn, model }).find(|f| f.person != player && f.there() && f.seen())
    }

    /// Script only. Lucia while somebody else is played: the nearest of her that is seen, as the game may keep copies of
    /// her. `old` stays while it is there and seen, and also out of sight as long as no other one is seen.
    pub fn beside(player: usize, old: Option<Figure>) -> Option<Figure> {
        let old = old.filter(|f| f.person != player && f.there() && is_lucia(f.person));
        if old.is_some_and(|f| f.seen()) {
            return old;
        }
        let at = place(player)?;
        let far = |f: &Figure| place(f.person).map_or(f64::MAX, |p| (p.x - at.x).hypot(p.y - at.y));
        people()?
            .filter(|&(person, _)| person != player && is_lucia(person))
            .filter_map(|(person, turn)| Some(Figure { person, turn, model: pointer(person + MODEL)? }))
            .filter(|f| f.there() && f.seen())
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .or(old)
    }

    /// Still the same person.
    pub fn there(&self) -> bool {
        read(self.turn.0) == Some(self.turn.1) && read(self.person + MODEL) == Some(self.model) && read(self.person + KIND) == Some(PERSON)
    }

    fn seen(&self) -> bool {
        read::<u32>(self.person + KIND + 4).is_some_and(|f| f & 1 != 0)
    }
}

/// Every place in the game's list of people that is taken, with its turn number.
fn people() -> Option<impl Iterator<Item = (usize, (usize, u32))>> {
    let list = pointer(base() + PEOPLE)?;
    let (first, size, n) = (pointer(list)?, read::<u32>(list + 8)? as usize, read::<u32>(list + 0xC)? as usize);
    let (turns, mask) = (pointer(list + 0x28).or_else(|| read(list + 0x28))?, read::<u32>(list + 0x30)?);
    if size == 0 || n > 2048 {
        return None;
    }
    let all = bytes(turns, 4 * n)?;
    Some((0..n).filter_map(move |i| {
        let t = u32::from_le_bytes(all[4 * i..4 * i + 4].try_into().unwrap());
        (mask & !t == 0).then_some((first + i * size, (turns + 4 * i, t)))
    }))
}

/// Whether this person, or the figure that shows clothes, is Lucia. Everybody else keeps the clothes the game gives them.
pub fn is_lucia(person: usize) -> bool {
    pointer(person + MODEL).and_then(|m| read::<u64>(m + KEY)) == Some(LUCIA)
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
                if let (Ok(b), Ok(g), Ok(c)) = (get(b"nativeInit\0"), get(b"nativePush64\0"), get(b"nativeCall\0")) {
                    let _ = NATIVES.set(unsafe { Natives { begin: std::mem::transmute(b), give: std::mem::transmute(g), call: std::mem::transmute(c) } });
                }
                unsafe { register(module, script) };
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Err("the game was not found in five minutes".to_owned())
}
