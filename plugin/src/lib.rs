//! OGC cloth contact for the played character of Leonida, as a plugin for ViceHook and VISE.
pub mod bones;
pub mod recall;
pub mod edge;
pub mod engine;
pub mod firm;
pub mod hard;
pub mod hug;
pub mod foresee;
pub mod garment;
pub mod mark;
pub mod tape;
pub mod mem;
pub mod press;
pub mod physics;
pub mod bridge;
pub mod cups;
pub mod iron;
pub mod arms;
pub mod atop;
pub mod drawn;
pub mod even;
pub mod drop;
pub mod hide;
pub mod shoe;
pub mod lid;
pub mod lift;
pub mod slide;
pub mod lower;
pub mod lining;
pub mod tent;
pub mod cord;
pub mod ride;
pub mod scene;
pub mod settings;
pub mod sway;
pub mod skirt;
pub mod cloth;
pub mod open;
pub mod seam;
pub mod original;
pub mod over;
pub mod fit;
pub mod size;
pub mod shade;
#[cfg_attr(not(windows), allow(dead_code))]
pub mod straps;
pub mod trial;
pub mod wear;
pub mod world;
pub mod wall;
#[cfg(windows)]
mod host;
#[cfg(windows)]
mod log;
#[cfg(windows)]
mod renderer;
#[cfg(windows)]
mod run;
#[cfg_attr(not(windows), allow(dead_code))]
mod runner_callback;

/// Called by the loader once the plugin is loaded, outside the loader lock.
#[cfg(windows)]
#[unsafe(no_mangle)]
#[allow(non_snake_case)]
pub extern "C" fn ViceHookOnLoad() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::thread::spawn(|| {
            if let Err(why) = host::start(script)
                && let Some(folder) = host::folder()
            {
                log::Log::new(&folder).say(&why);
            }
        });
    });
}

#[cfg(windows)]
extern "C" fn script() {
    // A fault of ours must not end the game.
    let _ = std::panic::catch_unwind(|| run::run());
    loop {
        host::wait(60_000);
    }
}

/// The calling thread steps back when the game needs the processor.
pub(crate) fn calm() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}
