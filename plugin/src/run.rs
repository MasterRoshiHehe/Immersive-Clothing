//! The game's side: runs as a script, once a frame, and does as little as it can.
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, atomic::Ordering::Relaxed};
use std::time::{Duration, Instant};

use crate::bones::{Made, Skeleton};
use crate::engine::{Engine, New, Ready, Source, sources};
use crate::garment::{BOX, BOX_WORDS, HEADER, LOWERS, Piece, Regions, left_out, pieces};
use crate::host;
use crate::log::Log;
use crate::mem::{bytes, read, write};
use crate::renderer::Renderer;
use crate::settings::File;
use crate::lid::Lids;
use crate::trial::Trial;
use crate::wear::{Part, WIDE};
use crate::world::{Axes, Place};

/// An outfit must stay this long before it is taken on. One that is not there as a whole yet is not understood, or changes once
/// more: then it is tried again, after twice as long each time, and left alone after so many times.
const STILL: Duration = Duration::from_millis(30);
const TRIES: u32 = 9;
/// So long an outfit is waited for that vi_body is about to change, see `Worn::soon`.
const PATIENT: Duration = Duration::from_millis(500);
/// So long after an outfit was put on vi_body has settled how it presses her skin under it.
const SETTLED: Duration = Duration::from_millis(1_500);
/// So long a string top has been the solver's when its fit is taken to be good, and kept.
const KEEP: Duration = Duration::from_secs(3);
/// The same for any other garment over her chest: by then it hangs well, and once more after `KEEP`. Taken off sooner its fit is
/// kept if it was the solver's for `HUNG` at least.
const KEEP_FIRST: Duration = Duration::from_millis(1_500);
const HUNG: Duration = Duration::from_millis(1_150);
/// Or for this long, such as while she tries on one after the other, if none is kept of it yet.
const ROUGH: Duration = Duration::from_millis(150);
/// A garment that wears a kept fit: the solver begins this long after it was put on, when vi_body has pressed her skin, and what it
/// makes of it is not seen for `HOLD`, while the cloth still falls into place, and then little by little for `FADE`.
const PRESSED: Duration = Duration::from_millis(400);
const HOLD: Duration = Duration::from_millis(700);
const FADE: Duration = Duration::from_millis(400);
/// So long it is waited for vi_body to say in which size a garment is that a fit is kept of.
const UNSURE: Duration = Duration::from_millis(250);
/// After a pause.
const REST: Duration = Duration::from_millis(1_500);
/// After a change of person, a load or a pause: hands off for this long.
const QUIET: Duration = Duration::from_secs(8);
/// A frame longer than this was a pause.
const PAUSE: Duration = Duration::from_secs(1);
/// Poses are not given more often than this. A frame without one shows as trembling.
const BEAT: Duration = Duration::from_millis(7);
/// How often to look what is worn, and whether what was taken on still stands.
const LOOK: Duration = Duration::from_millis(33);
const CHECK: Duration = Duration::from_millis(250);
/// Times after an outfit was taken on at which its meshes are shown whole, not only their points. What others changed in
/// them before the graphics card had a copy, such as the marks vi_body takes out of a jacket, else never gets there.
const WHOLE: [Duration; 6] = [Duration::ZERO, Duration::from_secs(1), Duration::from_secs(2), Duration::from_secs(4), Duration::from_secs(7), Duration::from_secs(12)];
/// In every so many frames one mesh for further away goes too, however little time is left.
const FAIR: u32 = 4;
/// How often to look whether the phone is out, and how long to stay away each time while it is.
const PHONE: Duration = Duration::from_millis(100);
/// The key for a clip report, Scroll Lock.
const MARK: i32 = 0x91;
/// Takes a skirt down and up again: number pad 3.
const SLIDE: i32 = 0x63;
/// Held down this long it starts the trial of changed faces. (With Shift, as in 0.3.2, it never started in the real game.)
const TRIAL: Duration = Duration::from_secs(2);
const REPORT: Duration = Duration::from_secs(60);
/// vi_body moves only meshes with fewer points than this along with her skin.
const SMALL: usize = 1000;

/// A mesh of ours in the game, and what we last put there.
struct Mesh {
    part: Part,
    /// From `BOX` on: the box, then the points.
    now: Vec<u64>,
    ours: bool,
    /// The slopes to put there once, until they are, and whether the points taken from the game's sheet are.
    flat: Option<Vec<u8>>,
    took: bool,
    /// The words we last put there for the way its points look.
    lit: Vec<u32>,
    /// The kept fit it came with, until the solver's has taken its place.
    from: Option<Vec<u64>>,
}

impl Mesh {
    /// Still the mesh we know, with the points we left.
    fn same(&self) -> bool {
        let g = &self.part.at;
        read::<usize>(g.buffer + 0x18) == Some(g.points) && [0, 2, BOX_WORDS, BOX_WORDS + g.count / 2, BOX_WORDS + g.count - 1].iter().all(|&i| read::<u64>(g.points + BOX + 8 * i) == Some(self.now[i]))
    }

    /// `look`: what is to go along, if it lies right behind the points. One write and one word to the renderer are half of two.
    fn put(&mut self, q: Vec<u64>, look: &[u32], renderer: Renderer) -> bool {
        let g = &self.part.at;
        if !self.ours { crate::original::keep(g.points, self.part.as_was()); }
        let ok = if look.is_empty() { write(g.points + BOX, &q) } else {
            write(g.points + BOX, &q.iter().flat_map(|q| [*q as u32, (*q >> 32) as u32]).chain(look.iter().copied()).collect::<Vec<u32>>())
        } && renderer.show(host::base(), g.points, HEADER + 8 * g.count + 4 * look.len());
        self.now = q;
        self.ours = true;
        ok
    }

    /// A stream after the points.
    fn put_stream<T: Copy>(&self, at: usize, all: &[T], renderer: Renderer) -> bool {
        let at = self.part.at.points + at;
        write(at, all) && renderer.show(host::base(), at, size_of_val(all))
    }

    fn put_all(&mut self, New { points, look }: New, renderer: Renderer) -> bool {
        let behind = self.part.look.as_ref().is_some_and(|l| l.at == BOX + 8 * points.len());
        self.put(points, if behind { &look } else { &[] }, renderer) && self.put_look(look, behind, renderer)
    }

    /// `there`: the words are in place already.
    fn put_look(&mut self, words: Vec<u32>, there: bool, renderer: Renderer) -> bool {
        let want = !self.part.while_slid || crate::slide::off();
        if std::mem::replace(&mut self.took, want) != want && let Some((at, own, ours)) = &self.part.taken && !self.put_stream(*at, if want { ours } else { own }, renderer) {
            return false;
        }
        let Some(look) = self.part.look.as_ref().filter(|_| !words.is_empty()) else { return true };
        let flat = self.flat.take();
        let ok = (there || self.put_stream(look.at, &words, renderer)) && look.slopes.as_ref().zip(flat).is_none_or(|((at, _), flat)| self.put_stream(*at, &flat, renderer));
        self.lit = words;
        ok
    }

    /// Every point is as we left it.
    fn all_ours(&self) -> bool {
        self.same() && bytes(self.part.at.points + BOX, 8 * self.now.len()).is_some_and(|b| b.chunks_exact(8).zip(&self.now).all(|(b, q)| b == q.to_le_bytes()))
    }

    /// The solver's points on their way from the kept fit. `None`: it stays for now.
    fn faded(&mut self, mut q: New, since: Duration) -> Option<New> {
        let Some(from) = &self.from else { return Some(q) };
        let part = (since.as_secs_f64() - HOLD.as_secs_f64()) / FADE.as_secs_f64();
        if part <= 0.0 { return None }
        if part >= 1.0 || from.len() != q.points.len() || from[..BOX_WORDS] != q.points[..BOX_WORDS] {
            self.from = None;
            return Some(q);
        }
        let part = part * part * (3.0 - 2.0 * part);
        for (to, from) in q.points[BOX_WORDS..].iter_mut().zip(&from[BOX_WORDS..]) {
            let (a, b) = (self.part.packing.unpack(*from), self.part.packing.unpack(*to));
            *to = self.part.packing.pack(std::array::from_fn(|k| a[k] + (b[k] - a[k]) * part)).0;
        }
        Some(q)
    }

    /// The game's own points again.
    fn give_back(&mut self, renderer: Renderer) {
        let points = self.part.at.points;
        if std::mem::take(&mut self.ours) && self.all_ours() {
            self.put(self.part.as_was(), &[], renderer);
            self.ours = false;
        }
        crate::original::forget(points);
        if std::mem::take(&mut self.took) && let Some((at, own, ours)) = &self.part.taken
            && read::<usize>(self.part.at.buffer + 0x18) == Some(self.part.at.points) && bytes(self.part.at.points + at, ours.len()).as_ref() == Some(ours)
        {
            self.put_stream(*at, own, renderer);
        }
        // Even where somebody else has changed the points, or what we made of these would be taken for the game's own.
        let (g, lit) = (&self.part.at, std::mem::take(&mut self.lit));
        let there = |at: usize| read::<usize>(g.buffer + 0x18) == Some(g.points) && bytes(g.points + at, 4 * lit.len()).is_some_and(|b| b.chunks_exact(4).zip(&lit).all(|(b, w)| b == w.to_le_bytes()));
        if let Some(look) = self.part.look.as_ref().filter(|l| !lit.is_empty() && there(l.at)) {
            self.put_stream(look.at, &look.words, renderer);
            if let Some((at, own)) = &look.slopes { self.put_stream(*at, own, renderer); }
        }
    }
}

struct Outfit {
    person: usize,
    worn: Vec<Piece>,
    engine: Engine,
    skeleton: usize,
    meshes: Vec<Mesh>,
    /// New points not sent yet, by mesh, and the order they go in.
    waiting: Vec<Option<New>>,
    order: VecDeque<usize>,
    /// The same for meshes that are only seen from further away.
    later: VecDeque<usize>,
    served: u32,
    running: bool,
    failed: bool,
    turn: usize,
    since: Instant,
    /// How many of the times in `WHOLE` are over, and the meshes still to be shown for the last one.
    shown: usize,
    whole: VecDeque<usize>,
    /// Bones by name with their slots.
    named: Vec<(u32, usize)>,
    /// The bones the solver asked for, those of the clothes as made, where they were found last, and whether they are lost now.
    names: Vec<u32>,
    made: HashMap<u32, Made>,
    from: Vec<Source>,
    lost: bool,
    lids: Option<Lids>,
    /// The extra faces of her upper skin that are left out, and what the game left out of the lower one then.
    seam: Option<(Lids, Option<Regions>)>,
    /// Since when it is worn, until it was shown for the first time.
    put_on: Option<Instant>,
    /// Skin meshes it was made for before vi_body pressed them.
    bare: Vec<usize>,
    /// The garments over her chest, what was set for each mesh of them and since when, and how often their fit was kept.
    tops: Vec<crate::recall::Chest>,
    sets: Vec<Option<(u64, Instant)>>,
    kept: u32,
}

#[derive(Default)]
struct Cost {
    sends: u32,
    points: usize,
    sum: f64,
    most: f64,
    /// What the longest one did: meshes shown again, meshes written, and the share of its time the thread really ran.
    longest: (u32, u32, f64),
}

/// How long an outfit must stay the same that was started so many times already.
fn wait(times: u32) -> Duration {
    if times == 0 { Duration::ZERO } else { STILL * (1 << times.min(TRIES)) }
}

/// Ticks of the clock and those this thread ran. When the second is much less, Windows had something else to do.
fn ticks() -> (u64, u64) {
    let mut ran = 0;
    unsafe { windows_sys::Win32::System::WindowsProgramming::QueryThreadCycleTime(windows_sys::Win32::System::Threading::GetCurrentThread(), &mut ran) };
    (unsafe { std::arch::x86_64::_rdtsc() }, ran)
}

pub fn run() -> ! {
    let Some(folder) = host::folder() else { loop { host::wait(60_000) } };
    let log = Log::new(&folder);
    crate::engine::tell_faults();
    log.say(&format!("ogc-cloth {} started", env!("CARGO_PKG_VERSION")));
    let (tell_mark, marks) = std::sync::mpsc::channel::<String>();
    let tell = tell_mark.clone();
    crate::recall::open(folder.join("fits"), move |said| { let _ = tell.send(said); });
    let mut file = File::default();
    let mut settings = file.read(&folder).unwrap_or_default();
    crate::size::on(settings.enabled);
    crate::sway::on(settings.swing);
    crate::wall::on(settings.live_wall);
    let mut physics = crate::physics::File::default();
    if let Some(said) = physics.read(&folder) { log.say(&said) }
    log.say(&format!("{settings:?}"));
    WIDE.store(settings.wide, Relaxed);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(settings.threads).start_handler(|_| crate::calm()).build();
    let pool = match pool {
        Ok(p) => Arc::new(p),
        Err(e) => { log.say(&format!("no threads: {e}")); loop { host::wait(60_000) } }
    };
    let mut renderer: Option<Renderer> = None;
    let mut outfit: Option<Outfit> = None;
    let mut recalled = false;
    // A string top is among them, what is known is not sure yet, and the faces left out with them.
    let (mut string, mut unsure, mut inside): (bool, bool, Vec<Lids>) = (false, false, Vec::new());
    let now = Instant::now();
    let (mut last, mut quiet, mut next_look, mut next_check, mut next_pose, mut report) = (now, now + QUIET, now, now, now, now + REPORT);
    let (mut seen, mut since): (Option<(usize, Vec<Piece>)>, Instant) = (None, now);
    let mut refused: Vec<Vec<Piece>> = Vec::new();
    let mut tries: Option<(Vec<Piece>, u32)> = None;
    // Meshes that were left with our points in them. If they are still there later, they get their own back first.
    let mut gone: Vec<Lids> = Vec::new();
    let mut left: Vec<Mesh> = Vec::new();
    // The skirt as last read, and it while it is hidden: kept across outfits, or it would show while one is built.
    let (mut skirt, mut hidden): (crate::hide::Faces, Option<((Option<usize>, Vec<usize>), Lids)>) = (Default::default(), None);
    // The knot of her string bikini top, and it while the top is off her.
    let (mut knot, mut untied): (Vec<(crate::garment::Geometry, crate::lid::Words)>, Option<Lids>) = (Vec::new(), None);
    // The shoes not drawn: which sides, what she wore when they were found, and them.
    let mut shoes: Option<(u8, Vec<Piece>, Lids)> = None;
    // When something was dressed before she had it on.
    let mut dressed: Option<Instant> = None;
    let mut again = 0;
    let mut worn_since = now;
    let mut figure: Option<host::Figure> = None;
    let mut beside: Option<host::Figure> = None;
    let mut key = false;
    let mut slide_held = false;
    let mut pressed = None;
    let mut player = None;
    let mut cost = Cost::default();
    let mut press = Arc::default();
    let mut tape = crate::tape::Tape::default();
    let (mut phone, mut next_phone, mut asked) = (false, now, false);
    let mut rides = false;
    let mut axes = (0usize, Axes::default());
    let mut trial: Option<Trial> = None;
    let mut hers = None;
    loop {
        // While the phone is out nothing is worked out, written or sent: the clothes keep the shape they have and follow
        // the bones.
        host::wait(if phone { PHONE.as_millis() as u32 } else { 0 });
        let now = Instant::now();
        // All of it while a mod has it lie somewhere, else its fan while it is off her hips.
        let part = match crate::hide::WANT.load(std::sync::atomic::Ordering::Relaxed) { 1 => Some(0), _ => crate::slide::off().then_some(1) }.filter(|i| !skirt.skirt[*i].is_empty());
        let down: Vec<usize> = crate::slide::bottoms().hidden.clone();
        let faces: Vec<(crate::garment::Geometry, crate::lid::Words)> = part.iter().flat_map(|i| &skirt.skirt[*i]).chain(skirt.bottoms.iter().filter(|b| down.contains(&b.0)).flat_map(|b| &b.1)).cloned().collect();
        let want = (!faces.is_empty()).then(|| (part, down.clone()));
        if hidden.as_ref().map(|h| &h.0) != want.as_ref() {
            let was = hidden.take().map(|h| h.0).unwrap_or_default();
            if let (Some(w), Some(r)) = (want, renderer) {
                if w.0 == Some(0) && was.0 != Some(0) { log.say("the skirt is hidden") }
                if w.1.len() > was.1.len() { log.say("a bottom is hidden") }
                if w.1.len() < was.1.len() { log.say("a bottom is drawn again") }
                hidden = Some((w, Lids::new(faces, r)));
            } else {
                if was.0 == Some(0) { log.say("the skirt is drawn again") }
                if !was.1.is_empty() { log.say("the bottoms are drawn again") }
            }
        }
        let off = crate::drop::WANT.load(std::sync::atomic::Ordering::Relaxed) && !knot.is_empty();
        if untied.is_some() != off {
            untied = None;
            if let (true, Some(r)) = (off, renderer) {
                untied = Some(Lids::new(knot.clone(), r));
                log.say("the bikini top is untied");
            }
        }
        crate::hide::GONE.store(hidden.as_ref().is_some_and(|h| h.0.0 == Some(0) || !h.0.1.is_empty()), std::sync::atomic::Ordering::Relaxed);
        if now >= next_phone {
            next_phone = now + PHONE;
            let state = host::phone();
            rides = host::rides();
            if state.is_some() && !asked {
                asked = true;
                log.say(&format!("the game says where the phone is, now {}", state.unwrap_or(0)));
            }
            let out = settings.phone_rest && state.is_some_and(|s| s > 0);
            if out != phone {
                phone = out;
                log.say(if out { "the phone is out, resting" } else { "the phone is away, going on" });
            }
        }
        let end = phone || outfit.as_ref().is_none_or(|o| o.failed);
        if trial.as_mut().is_some_and(|t| !t.go_on(end, &log)) {
            trial = None;
        }
        if phone {
            last = now;
            continue;
        }
        let played = host::player();
        let paused = now - last > PAUSE;
        last = now;
        let swapped = player.is_some() && played.is_some() && played != player;
        player = played.or(player);
        let look = now >= next_look;
        // While clothes are chosen another person wears them. Only one of the two is worked on, so that no mesh both wear is
        // ever written for two shapes.
        figure = match played {
            Some(p) if look => host::Figure::find(p, figure),
            Some(_) => figure.filter(host::Figure::there),
            None => None,
        };
        // While somebody else is played, Lucia beside them is the one worked on.
        beside = match played {
            Some(p) if !host::is_lucia(p) => if look { host::Figure::beside(p, beside) } else { beside.filter(host::Figure::there) },
            _ => None,
        };
        let person = figure.or(beside).map(|f| f.person).or(played);
        let changed = outfit.as_ref().is_some_and(|o| person != Some(o.person));
        if paused || changed || swapped || person.is_none() {
            if swapped {
                log.say("another person is played, hands off");
            }
            // Its memory may be gone: nothing is written there any more.
            if (changed || person.is_none()) && let Some(o) = outfit.take() {
                if o.running {
                    o.tell(&log, &mut cost);
                }
                gone.extend(o.lids);
                gone.extend(o.seam.map(|s| s.0));
                left.extend(o.meshes.into_iter().filter(|m| m.ours || m.took || !m.lit.is_empty()));
            }
            let rest = if swapped || person.is_none() { QUIET } else if paused { REST } else { Duration::ZERO };
            (seen, quiet) = (None, quiet.max(now + rest));
            next_look = now;
            continue;
        }
        let Some(person) = person.filter(|_| now >= quiet) else { continue };

        let mask = crate::shoe::WANT.load(std::sync::atomic::Ordering::Relaxed);
        if mask == 0 {
            if shoes.take().is_some() { log.say("both shoes are drawn again") }
        } else {
            let worn = pieces(person);
            if shoes.as_ref().is_none_or(|s| s.0 != mask || s.1 != worn) {
                // Undressing hides her right one first.
                if shoes.is_none() && mask == crate::shoe::RIGHT { crate::shoe::forget() }
                // The old ones first: both leave faces out of the same lists.
                shoes = None;
                let found = crate::shoe::of(&worn, mask);
                if let (Some(r), false) = (renderer, found.is_empty()) {
                    let socks = mask >> crate::shoe::SOCKS != 0;
                    let side = ["left", "right", "both"][usize::from(if socks { mask >> crate::shoe::SOCKS } else { mask }) - 1];
                    log.say(&format!("{} off: {side}, sole {:.3}", if socks { "sock" } else { "shoe" }, crate::shoe::sole().unwrap_or(0.0)));
                    shoes = Some((mask, worn, Lids::new(found, r)));
                }
            }
        }
        crate::shoe::GONE.store(shoes.as_ref().map_or(0, |s| s.0), std::sync::atomic::Ordering::Relaxed);

        // And what comes before she has it on.
        if let Some(r) = renderer.filter(|_| settings.enabled && hers == Some(true)) {
            let coming = crate::size::coming();
            let n = crate::recall::ahead(&coming, now, |points, len| r.show(host::base(), points, len));
            if n > 0 {
                dressed = Some(now);
                log.say(&format!("{n} meshes of what she is putting on are dressed before she wears them"));
            }
        }
        // What came on is dressed in the very frame it is there.
        let look = look || renderer.is_some() && seen.as_ref().map_or(&[][..], |s| &s.1) != pieces(person);
        if look {
            next_look = now + LOOK;
            // Where the runner did not watch the list yet it was not taken on.
            hidden.iter().for_each(|h| { h.1.show(); });
            shoes.iter().for_each(|s| { s.2.show(); });
            let check = now >= next_check;
            if check { next_check = now + CHECK }
            if let Some(new) = file.read(&folder) {
                log.say(&format!("{new:?}"));
                settings = new;
                crate::size::on(settings.enabled);
                crate::sway::on(settings.swing);
                crate::wall::on(settings.live_wall);
                WIDE.store(settings.wide, Relaxed);
                refused.clear();
                again = 0;
            }
            let anew = physics.read(&folder).map(|said| { log.say(&said); refused.clear() }).is_some();
            if renderer.is_none() {
                match Renderer::find(host::base()) {
                    Ok(Some(r)) => renderer = Some(r),
                    Ok(None) => continue,
                    Err(why) => { log.say(&format!("nothing is done with this runner: {why}")); loop { host::wait(60_000) } }
                }
            }
            gone.clear();
            for mut m in left.drain(..) {
                renderer.into_iter().for_each(|r| m.give_back(r));
            }
            let lucia = host::is_lucia(person);
            if hers.replace(lucia) != Some(lucia) {
                log.say(if !lucia { "somebody else than Lucia is played and she is not seen, their clothes are left as the game has them" } else if beside.is_some() { "somebody else is played, Lucia beside them is worked on" } else { "Lucia is played" });
            }
            let on = settings.enabled && lucia;
            let worn = pieces(person);
            if let Some(o) = &mut outfit && o.seam.as_ref().is_some_and(|s| left_out(o.person, LOWERS) != s.1) {
                o.seam = None;
                log.say("the game leaves out other regions of her lower skin now, her upper one is whole again");
            }
            let stands = outfit.as_mut().is_some_and(|o| on && !anew && o.worn == worn && if check || o.failed { o.still(&log) } else { true });
            // A top made before vi_body got to the new outfit is made again, once it has: opening RaceMenu did that by hand.
            let early = stands && check && now.saturating_duration_since(worn_since) >= SETTLED
                && outfit.as_ref().is_some_and(|o| o.running && !o.bare.is_empty() && crate::engine::late(&o.bare, &crate::press::now(&press)));
            if early { log.say("made before her skin was pressed, starting over") }
            if stands && check && let Some(o) = &mut outfit { o.look_at_sets(now) }
            if (!stands || early) && let Some(mut o) = outfit.take() {
                if o.running {
                    o.tell(&log, &mut cost);
                    if o.worn != worn && o.kept == 0 && !early && !o.failed && untied.is_none() && now.saturating_duration_since(o.since) >= ROUGH { o.keep(now, false, now.saturating_duration_since(o.since) < HUNG, &log); }
                }
                recalled = false;
                renderer.into_iter().for_each(|r| o.meshes.iter_mut().for_each(|m| m.give_back(r)));
                since = now;
                again = if o.worn == worn && on && !anew { again + 1 } else { 0 };
                if again >= TRIES {
                    log.say("started over too often, this outfit is left as it is");
                    refused.push(worn.clone());
                    again = 0;
                }
            }
            let look = Some((person, worn)).filter(|w| !w.1.is_empty());
            if let Some(r) = renderer {
                let send = |points, len| r.show(host::base(), points, len);
                if look != seen || !on { inside.clear(); crate::recall::undo(send); (recalled, unsure, string) = (false, false, false) }
                // Before vi_body has pressed her skin the solver would make the top wrong: till then it wears what was kept.
                if on && let Some((_, worn)) = &look && !refused.contains(worn) && (look != seen || outfit.is_none() && (!recalled || unsure) && now.saturating_duration_since(since) < SETTLED) {
                    let mut back = crate::recall::show(worn, send);
                    back.lids.retain(|l| inside.iter().all(|i| i.of(l.0.meshlets).is_none()));
                    if back.late && look != seen { log.say("too much came on at once to read it in this frame") }
                    if back.ahead > 0 { log.say(&format!("{} of its meshes were dressed {:.0} ms before", back.ahead, dressed.map_or(0.0, |d| now.saturating_duration_since(d).as_secs_f32() * 1e3))) }
                    if back.meshes > 0 && !recalled { log.say(&format!("the fit kept from before is put back on {} meshes, {:.0} ms after it was seen that she wears them", back.meshes, if look == seen { now.saturating_duration_since(worn_since).as_secs_f32() * 1e3 } else { 0.0 })) }
                    (recalled, unsure) = (back.meshes > 0, back.unsure);
                    string |= back.string;
                    if !back.lids.is_empty() { inside.push(Lids::new(back.lids, r)) }
                }
            }
            if look != seen {
                (seen, since, worn_since) = (look, now, now);
                if tries.as_ref().is_some_and(|t| seen.as_ref().is_none_or(|s| s.1 != t.0)) { tries = None }
            }
            if let Some((_, worn)) = &seen
                && outfit.is_none() && on && now.saturating_duration_since(since) >= (if recalled && string { SETTLED } else if recalled { PRESSED } else if unsure && again == 0 { UNSURE } else { wait(again) }) && !refused.contains(worn)
                && let Some(at) = host::skeleton(person)
                && let Some(s) = crate::bones::Skeleton::read(at)
            {
                let engine = Engine::start(person, worn.clone(), s, pool.clone(), now - worn_since < PATIENT);
                outfit = Some(Outfit { person, worn: worn.clone(), engine, skeleton: at, meshes: Vec::new(), waiting: Vec::new(), order: VecDeque::new(), later: VecDeque::new(), served: 0, running: false, failed: false, turn: 0, since: now, shown: 0, whole: VecDeque::new(), named: Vec::new(), names: Vec::new(), made: HashMap::new(), from: Vec::new(), lost: false, lids: None, seam: None, put_on: Some(worn_since), bare: Vec::new(), tops: Vec::new(), sets: Vec::new(), kept: 0 });
            }
        }

        let (Some(o), Some(renderer)) = (&mut outfit, renderer) else { continue };
        if let Some(ready) = o.engine.ready() {
            let said = ready.and_then(|mut r| { let (said, lids, seam, whole) = (r.said.join("\n  "), std::mem::take(&mut r.lids), (std::mem::take(&mut r.seam), r.gone), (std::mem::take(&mut r.skirt), std::mem::take(&mut r.knot))); o.bind(r).map(|()| (said, lids, seam, whole)) });
            match said {
                Ok((mut said, lids, (seam, gone_then), (whole, (cut, top)))) => {
                    // What the solver did not take gets the game's own points again.
                    crate::recall::undo(|points, len| renderer.show(host::base(), points, len));
                    // Built anew for another outfit, the same skirt stays as it is. Without it there is nothing to hide.
                    if !whole.same(&skirt) {
                        hidden = None;
                        skirt = whole;
                    }
                    crate::hide::HAS.store(!skirt.skirt[0].is_empty(), std::sync::atomic::Ordering::Relaxed);
                    let same = cut.len() == knot.len() && cut.iter().zip(&knot).all(|(a, b)| a.0.meshlets == b.0.meshlets && a.1 == b.1);
                    if !same {
                        untied = None;
                        knot = cut;
                    }
                    crate::drop::HAS.store(top, std::sync::atomic::Ordering::Relaxed);
                    (o.lids, o.seam) = (None, None);
                    inside.clear();
                    // Clothes that came on since may have the game leave out more.
                    if !seam.is_empty() {
                        if left_out(o.person, LOWERS) == gone_then { o.seam = Some((Lids::new(seam, renderer), gone_then)) } else { said += "\n  the game leaves out other regions by now, her two skins at the hip are left as they are" }
                    }
                    if !lids.is_empty() { let l = Lids::new(lids, renderer); let (n, faces) = l.count(); said += &format!("\n  the inside of its hem is not drawn, {faces} faces of {n} meshes"); o.lids = Some(l) } log.say(&format!("outfit taken on, {}\n  {said}", if figure.is_some() { "on the figure that shows clothes" } else if beside.is_some() { "on Lucia beside the person played" } else { "on the person played" })); o.engine.tune(settings.iterations, settings.parts); o.running = true }
                Err(why) if !o.running && tries.as_ref().is_none_or(|t| t.0 != o.worn || t.1 < TRIES) => {
                    let n = tries.take().filter(|t| t.0 == o.worn).map_or(0, |t| t.1);
                    // What is said is long, and mostly the same each time.
                    if n == 0 { log.say(&format!("once more in a moment\n  {}", why.lines().last().unwrap_or_default())) }
                    since = now + wait(n + 1);
                    tries = Some((o.worn.clone(), n + 1));
                    o.meshes.iter_mut().for_each(|m| m.give_back(renderer));
                    outfit = None;
                    continue;
                }
                Err(why) => { crate::recall::undo(|points, len| renderer.show(host::base(), points, len)); log.say(&format!("this outfit is left as it is\n  {why}")); o.failed = true; if !o.running { refused.push(o.worn.clone()) } }
            }
        }
        if !o.running || o.failed {
            continue;
        }
        // When it has hung there a while with vi_body's press under it.
        if o.kept < 2 && o.bare.is_empty() && untied.is_none() && now.saturating_duration_since(o.since) >= [KEEP_FIRST, KEEP][o.kept as usize] {
            o.kept += 1;
            o.keep(now, true, false, &log);
        }
        if now >= next_pose {
            next_pose = now + BEAT;
            if o.bones_anew(&log) && let Some(all) = Skeleton::read(o.skeleton).and_then(|s| s.now()) {
                press = crate::press::now(&press);
                if axes.0 != o.person { axes = (o.person, Axes::default()) }
                let place = if rides { None } else { host::place(o.person) };
                if let Some(p) = place && axes.1.open() {
                    let ends = ["SKEL_L_Thigh", "SKEL_R_Thigh"].map(crate::bones::joaat);
                    let own = || {
                        let s = crate::bones::Skeleton::read(o.skeleton)?;
                        let [a, b] = ends.map(|n| host::bone(o.skeleton, n).and_then(|b| s.slot(b)).and_then(|b| crate::bones::Skeleton::one(&all, b)).map(|t| t.t));
                        let d = b? - a?;
                        Some(d.y.atan2(d.x))
                    };
                    if let (Some(world), Some(own)) = (host::from_to(o.person, ends[0], ends[1]), own())
                        && axes.1.look(world, own, p.turn) {
                        log.say(&match axes.1.by { Some(by) => format!("her bones are turned by {:.0} degrees against her in the world", by.to_degrees()), None => "how her bones lie in the world is not known: walking and turning are not felt by the clothes".into() });
                    }
                }
                let place = place.zip(axes.1.by).map(|(p, by)| Place { turn: p.turn + by, ..p });
                let high = if rides { None } else { host::height(o.person) };
                tape.add(now, o.skeleton, &all, &press, high, place);
                o.engine.pose(all, press.clone(), high, place);
            }
        }
        for (i, q) in o.engine.answer().into_iter().flatten() {
            // What waits there is out of date. The meshes seen from close by go first.
            if o.waiting[i].replace(q).is_none() {
                if o.meshes[i].part.far { o.later.push_back(i) } else { o.order.push_back(i) }
            }
        }
        if o.shown < WHOLE.len() && now - o.since > WHOLE[o.shown] {
            o.shown += 1;
            o.lids.iter().chain(o.seam.iter().map(|s| &s.0)).for_each(|l| { l.show(); });
            o.whole = (0..o.meshes.len()).collect();
        }
        // The meshes seen from close by all go in the same frame, or one garment would be a frame behind the other and
        // tremble. Of those for further away as many as fit into the time allowed.
        let t = Instant::now();
        let begun = if o.whole.is_empty() && o.order.is_empty() && o.later.is_empty() { None } else { Some(ticks()) };
        let (mut whole, mut put) = (0, 0);
        while let Some(i) = o.whole.pop_front() {
            let m = &o.meshes[i];
            whole += 1;
            if m.same() && !renderer.show(host::base(), m.part.at.points, m.part.at.points_len) || t.elapsed().as_secs_f32() * 1e3 >= settings.budget {
                break;
            }
        }
        o.served += 1;
        let mut one = o.served % FAIR == 0;
        while let Some(i) = o.order.pop_front().or_else(|| if std::mem::take(&mut one) || t.elapsed().as_secs_f32() * 1e3 < settings.budget { o.later.pop_front() } else { None }) {
            let Some(q) = o.waiting[i].take() else { continue };
            let m = &mut o.meshes[i];
            // Hers to move: ours is taken out of it once, and then it is left alone.
            if m.part.at.count < SMALL && crate::press::moves(m.part.at.points) {
                if m.ours {
                    log.say(&format!("mesh {i}, {} points, is moved by vi_body, it is left alone", m.part.at.count));
                    m.give_back(renderer);
                    m.ours = false;
                }
                continue;
            }
            let Some(q) = m.faded(q, now.saturating_duration_since(o.since)) else { continue };
            put += 1;
            cost.points += q.points.len();
            if !m.same() {
                log.say(&format!("mesh {i} was changed by somebody else, starting over"));
                // Not ours to put back any more.
                m.ours = false;
                o.failed = true;
                break;
            }
            if !m.put_all(q, renderer) {
                log.say(&format!("mesh {i}, {} points at {:#x}, could not be written, starting over", m.part.at.count, m.part.at.points));
                o.failed = true;
                break;
            }
        }
        if put > 0 && o.put_on.is_some() { o.look_at_sets(now) }
        if put > 0 && let Some(from) = o.put_on.take() { log.say(&format!("seen for the first time {:.0} ms after it was put on", from.elapsed().as_secs_f32() * 1e3)) }
        if let Some(from) = begun.filter(|_| whole + put > 0) {
            let ms = t.elapsed().as_secs_f64() * 1e3;
            (cost.sends, cost.sum) = (cost.sends + 1, cost.sum + ms);
            if ms > cost.most {
                let to = ticks();
                (cost.most, cost.longest) = (ms, (whole, put, (to.1 - from.1) as f64 / (to.0 - from.0).max(1) as f64));
            }
        }
        marks.try_iter().for_each(|m| log.say(&m));
        let held = |key| unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(key) } < 0;
        if held(SLIDE) != slide_held {
            slide_held = !slide_held;
            if slide_held { log.say(&format!("slide test: {}", if crate::slide::ON.fetch_xor(true, std::sync::atomic::Ordering::Relaxed) { "up" } else { "down" })) }
        }
        let down = held(MARK);
        if !down { pressed = None } else if !key { pressed = Some(now) }
        if trial.is_none() && pressed.is_some_and(|p| now - p >= TRIAL) {
            pressed = None;
            trial = Trial::start(o.meshes.iter().map(|m| &m.part), renderer, &log);
        }
        if down && !std::mem::replace(&mut key, down) && let Some(s) = crate::bones::Skeleton::read(o.skeleton) {
            let (worn, own, named) = (o.worn.clone(), o.meshes.iter().map(|m| m.part.clone()).collect::<Vec<_>>(), o.named.clone());
            let (folder, tell, press, moved) = (folder.clone(), tell_mark.clone(), press.clone(), tape.moments());
            std::thread::spawn(move || { crate::calm(); let _ = tell.send(crate::mark::keep(&worn, s, &own, &named, &press, &moved, &folder)); });
        }
        key = down;
        if now >= report {
            report = now + REPORT;
            o.engine.tune(settings.iterations, settings.parts);
            o.tell(&log, &mut cost);
        }
    }
}

impl Outfit {
    /// What is set for each of the garments over her chest, as long as it is shown so.
    fn look_at_sets(&mut self, now: Instant) {
        if !self.running { return }
        self.sets.resize(self.tops.len(), None);
        for (t, s) in self.tops.iter().zip(&mut self.sets) {
            let set = crate::size::is_there(&t.drawables).then(|| crate::size::set(&t.drawables));
            if s.map(|s| s.0) != set { *s = set.map(|n| (n, now)) }
        }
    }

    /// Keeps the fit of what she wears over her chest, where it hangs well. `there`: it is still worn. `rough`:
    /// it was only for a moment.
    fn keep(&self, now: Instant, there: bool, rough: bool, log: &Log) {
        let good: Vec<(&crate::recall::Chest, u64, &Mesh)> = self.tops.iter().zip(&self.sets).filter_map(|(t, set)| {
            let (set, since) = (*set)?;
            let m = self.meshes.iter().find(|m| m.part.at.points == t.points && m.ours && m.from.is_none())?;
            // A string top is not to be kept before it has hung for `KEEP`.
            ((now.saturating_duration_since(since) >= Duration::from_secs(1) || rough && crate::size::is_known(&t.drawables)) && (!there || m.same()) && !(t.string && self.kept < 2)).then_some((t, set, m))
        }).collect();
        let all: std::collections::BTreeSet<u64> = good.iter().map(|g| g.0.garment).collect();
        for (t, set, m) in &good {
            let with = all.iter().copied().filter(|g| *g != t.garment).collect();
            let lid = self.lids.as_ref().and_then(|l| l.of(m.part.at.meshlets)).cloned();
            crate::recall::keep(crate::recall::Fit { was: m.part.as_was(), fitted: m.now.clone(), garment: t.garment, set: *set, with, lid, string: t.string, breasts: crate::size::breasts() }, rough);
        }
        let n = good.len();
        if n > 0 { log.say(&format!("the fit of what she wears over her chest is kept, {n} meshes")) }
    }

    /// Finds the bones the solver asked for. Script only.
    fn bind(&mut self, r: Ready) -> Result<(), String> {
        (self.names, self.made, self.bare, self.tops) = (r.names, r.made, r.bare, r.tops);
        let from = self.find_bones()?;
        self.take_bones(from);
        self.since = Instant::now();
        self.meshes = r.parts.into_iter().map(|(p, flat)| {
            let fitted = crate::recall::take(p.at.points);
            let string = self.tops.iter().any(|t| t.string && t.points == p.at.points);
            Mesh { ours: fitted.is_some(), from: fitted.clone().filter(|_| !string), now: fitted.unwrap_or_else(|| p.as_was()), part: p, flat, took: false, lit: Vec::new() }
        }).collect();
        self.waiting = vec![None; self.meshes.len()];
        Ok(())
    }

    fn find_bones(&self) -> Result<Vec<Source>, String> {
        let table = Skeleton::read(self.skeleton).and_then(|s| s.table()).ok_or("the skeleton is gone")?;
        sources(&self.names, &self.made, |n| host::bone(self.skeleton, n).and_then(|b| table.get(usize::try_from(b).ok()?).copied().flatten()))
    }

    fn take_bones(&mut self, from: Vec<Source>) {
        self.named = self.names.iter().zip(&from).filter_map(|(n, s)| match s { Source::Slot(s) => Some((*n, *s)), Source::On(..) => None }).collect();
        self.from.clone_from(&from);
        self.engine.bones(from);
    }

    /// Before every pose: after a load or a race the game builds her skeleton anew while she wears the same, and her bones get
    /// other numbers. With the old ones clothes hang on wrong bones and fly apart. `false`: they are not all there now, and no
    /// pose is to be taken. Script only.
    fn bones_anew(&mut self, log: &Log) -> bool {
        let Some(at) = host::skeleton(self.person) else { return false };
        self.skeleton = at;
        match self.find_bones() {
            Ok(from) => {
                if from != self.from {
                    let n = from.iter().zip(&self.from).filter(|(a, b)| a != b).count();
                    log.say(&format!("the game numbered her bones anew, {n} of {} are found in other places now", from.len()));
                    self.take_bones(from);
                }
                self.lost = false;
            }
            Err(why) => if !std::mem::replace(&mut self.lost, true) { log.say(&format!("her bones are not all there, waiting: {why}")) },
        }
        !self.lost
    }

    /// What it did and what that took since the last time.
    fn tell(&self, log: &Log, cost: &mut Cost) {
        let (l, c) = (self.engine.load(), std::mem::take(cost));
        let [half, worst] = crate::ride::typical(&l.trembling);
        let pressed = match l.pressed {
            Some((0, _)) => String::new(),
            Some((n, most)) => format!("; {n} points of the skin are pressed, by {most:.1} mm at most"),
            None if l.rides == 0 => String::new(),
            None => "; skin is pressed, but none of this outfit".into(),
        };
        let sized = if l.sized.0 == 0 { String::new() } else { format!("; {} times in another size, {:.0} ms at most, now {:.2?}", l.sized.0, l.sized.1, l.sized.2) };
        let went = if l.went.0.norm() < 0.5 && l.went.1 < 0.5 { String::new() } else { format!("; she went at up to {:.1} m/s, {:.1} to her left and {:.1} forward, and turned by {:.0} degrees a second", l.went.0.norm(), -l.went.0.x, l.went.0.y, l.went.1.to_degrees()) };
        let fell = if l.fell.0 < 1.0 { String::new() } else { format!("; she fell at up to {:.1} m/s, a skirt went {:.0}% up{}", l.fell.0, l.fell.1 * 100.0, l.falls.iter().map(|f| format!("\n  a fall: {:.2} s, {:.1} m, {:.1} m/s, hips {:.0}% upright at least, {} cuts, skirt {:.0}% up", f.took, f.far, f.fast, f.upright * 100.0, f.cuts, f.up * 100.0)).collect::<String>()) };
        log.say(&format!(
            "{} updates of {:.1} ms on average, {:.1} at most, taken along to {} poses in {:.2} ms each; {} contacts, {} points on a wrong side, {} at the edge of a box; \
             sent in {} frames, {} points, {:.3} ms of the game's time each, {:.3} at most ({} shown, {} written, ran {:.0}% of it); \
             the chest trembles by {:.1} mm as the ribcage has it, {:.1} by all bones, {:.1} as sent in half of the frames, {:.1}, {:.1}, {:.1} in the worst tenth{pressed}{sized}{went}{fell}",
            l.updates, l.sum_ms / l.updates.max(1) as f32, l.most_ms, l.rides, l.ride_ms / l.rides.max(1) as f32, l.contacts, l.tangled, l.cut, c.sends, c.points, c.sum / f64::from(c.sends.max(1)), c.most, c.longest.0, c.longest.1, c.longest.2 * 100.0,
            half[0], half[1], half[2], worst[0], worst[1], worst[2],
        ));
    }

    /// Whether this can go on: nothing failed, and the game still moves the same points by itself as before.
    fn still(&mut self, log: &Log) -> bool {
        if !self.running {
            return true;
        }
        if self.failed {
            return self.meshes.is_empty();
        }
        if self.engine.anew() {
            log.say("another size was set for cloth the game moves by itself, starting over");
            return false;
        }
        self.turn += 1;
        let m = &self.meshes[self.turn % self.meshes.len()];
        if (m.took || m.part.taken.is_none()) && m.part.loose_now().is_none_or(|l| l != m.part.loose) {
            log.say("the points the game moves by itself are others now, starting over");
            return false;
        }
        true
    }
}
