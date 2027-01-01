//! `ogc-cloth.ini` beside the log. Read again when it changes, so that the mod can be switched off while playing.
use std::path::Path;
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub enabled: bool,
    pub threads: usize,
    pub iterations: u32,
    /// Only one in so many groups of points looks for new neighbours in each update.
    pub parts: u32,
    /// Time in one frame after which no more meshes for further away are sent, in ms.
    pub budget: f32,
    /// Whether the boxes the meshes keep their points in may be made wider.
    pub wide: bool,
    /// Whether it rests while the phone is out.
    pub phone_rest: bool,
    /// Whether what hangs free swings.
    pub swing: bool,
    /// vi_body is told how much room a tight top leaves her skin.
    pub live_wall: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { enabled: true, threads: 4, iterations: 3, parts: 4, budget: 0.3, wide: true, phone_rest: true, swing: true, live_wall: true }
    }
}

const TEXT: &str = "; OGC cloth contact. Changes are taken over within two seconds.
; 0 switches it off and gives the clothes their own shape back.
enabled=1
; Processor threads the solver may use (takes effect at the next start of the game).
threads=4
; More iterations: less clipping, more work.
iterations=3
; 1 looks for every contact in every update, as in the paper. 4 looks for a quarter of them each time.
parts=4
; Meshes for further away are only sent while this much of the game's own time is not used up in a frame, in thousandths of
; a second. Those seen from close by always go.
budget=0.3
; Each mesh keeps its points in a box. 1 makes the box wider while the mod is on, so that nothing is cut off. If clothes
; look torn or are in a wrong place, set this to 0 (then enabled to 0 and back to 1).
wide=1
; 1 rests while the phone is out: the clothes keep their shape and follow the body, nothing is worked out or sent.
phone_rest=1
; 1 lets the clothes swing that are named in the mod, or in physics.txt beside this file.
swing=1
; 1 keeps her soft breasts inside a tight top as it is drawn now (needs vi_body). 0: as before, by a guess.
live_wall=1
";

impl Settings {
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            let Ok(v) = v.trim().parse::<f32>() else { continue };
            match k.trim() {
                "enabled" => s.enabled = v != 0.0,
                "threads" => s.threads = v.clamp(1.0, 16.0) as usize,
                "iterations" => s.iterations = v.clamp(1.0, 30.0) as u32,
                "parts" => s.parts = v.clamp(1.0, 32.0) as u32,
                "wide" => s.wide = v != 0.0,
                "phone_rest" => s.phone_rest = v != 0.0,
                "swing" => s.swing = v != 0.0,
                "live_wall" => s.live_wall = v != 0.0,
                "budget" => s.budget = v.clamp(0.05, 5.0),
                _ => {}
            }
        }
        s
    }
}

#[derive(Default)]
pub struct File {
    seen: Option<SystemTime>,
}

impl File {
    /// The settings, when they were not read before or changed since.
    pub fn read(&mut self, folder: &Path) -> Option<Settings> {
        let at = folder.join("ogc-cloth.ini");
        let time = std::fs::metadata(&at).and_then(|m| m.modified()).ok();
        if time.is_none() && self.seen.is_none() {
            let _ = std::fs::write(&at, TEXT);
            self.seen = std::fs::metadata(&at).and_then(|m| m.modified()).ok().or(Some(SystemTime::UNIX_EPOCH));
            return Some(Settings::default());
        }
        if time.is_none() || time == self.seen {
            return None;
        }
        self.seen = time;
        Some(Settings::parse(&std::fs::read_to_string(&at).ok()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_we_write_says_what_we_do() {
        assert_eq!(Settings::parse(TEXT), Settings::default());
        let s = Settings::parse("enabled = 0\r\niterations=99\nparts=x\n");
        assert_eq!((s.enabled, s.iterations, s.parts), (false, 30, 4));
    }
}
