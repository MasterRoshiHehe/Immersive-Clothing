//! The game's side: runs as a script, once a frame, and does as little as it can.
use std::collections::VecDeque;
use std::sync::{Arc, atomic::Ordering::Relaxed};
use std::time::{Duration, Instant};

use crate::engine::{Engine, Ready, Source};
use crate::garment::{BOX, BOX_WORDS, HEADER, Piece, pieces};
use crate::host;
use crate::log::Log;
use crate::mem::{bytes, read, write};
use crate::renderer::Renderer;
use crate::settings::File;
use crate::wear::{Part, WIDE};

/// An outfit must stay this long before it is taken on, and
const STILL: Duration = Duration::from_millis(1_500);
/// this long on the figure that shows it while clothes are chosen.
const SHOWN: Duration = Duration::from_millis(100);
/// A figure's outfit that was not understood may not have been there as a whole yet: once more, this much later.
const ONCE_MORE: Duration = Duration::from_millis(1_000);
/// After a change of person, a load or a pause: hands off for this long.
const QUIET: Duration = Duration::from_secs(8);
/// A frame longer than this was a pause.
const PAUSE: Duration = Duration::from_secs(1);
/// Poses are not given more often than this. A frame without one shows as trembling.
const BEAT: Duration = Duration::from_millis(7);
const LOOK: Duration = Duration::from_millis(250);
const LOOK_SHOWN: Duration = Duration::from_millis(33);
/// Times after an outfit was taken on at which its meshes are shown whole, not only their points. What others changed in
/// them before the graphics card had a copy, such as the marks vi_body takes out of a jacket, else never gets there.
const WHOLE: [Duration; 6] = [Duration::ZERO, Duration::from_secs(1), Duration::from_secs(2), Duration::from_secs(4), Duration::from_secs(7), Duration::from_secs(12)];
/// In every so many frames one mesh for further away goes too, however little time is left.
const FAIR: u32 = 4;
/// How often to look whether the phone is out, and how long to stay away each time while it is.
const PHONE: Duration = Duration::from_millis(100);
/// The key for a clip report, Scroll Lock.
const MARK: i32 = 0x91;
const REPORT: Duration = Duration::from_secs(60);

/// A mesh of ours in the game, and what we last put there.
struct Mesh {
    part: Part,
    /// From `BOX` on: the box, then the points.
    now: Vec<u64>,
    ours: bool,
}

impl Mesh {
    /// Still the mesh we know, with the points we left.
    fn same(&self) -> bool {
        let g = &self.part.at;
        read::<usize>(g.buffer + 0x18) == Some(g.points) && [0, 2, BOX_WORDS, BOX_WORDS + g.count / 2, BOX_WORDS + g.count - 1].iter().all(|&i| read::<u64>(g.points + BOX + 8 * i) == Some(self.now[i]))
    }

    fn put(&mut self, q: Vec<u64>, renderer: Renderer) -> bool {
        let g = &self.part.at;
        let ok = write(g.points + BOX, &q) && renderer.show(host::base(), g.points, HEADER + 8 * g.count);
        self.now = q;
        self.ours = true;
        ok
    }

    /// Every point is as we left it.
    fn all_ours(&self) -> bool {
        self.same() && bytes(self.part.at.points + BOX, 8 * self.now.len()).is_some_and(|b| b.chunks_exact(8).zip(&self.now).all(|(b, q)| b == q.to_le_bytes()))
    }

    /// The game's own points again.
    fn give_back(&mut self, renderer: Renderer) {
        if std::mem::take(&mut self.ours) && self.all_ours() {
            self.put(self.part.as_was(), renderer);
            self.ours = false;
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
    waiting: Vec<Option<Vec<u64>>>,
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

/// Ticks of the clock and those this thread ran. When the second is much less, Windows had something else to do.
fn ticks() -> (u64, u64) {
    let mut ran = 0;
    unsafe { windows_sys::Win32::System::WindowsProgramming::QueryThreadCycleTime(windows_sys::Win32::System::Threading::GetCurrentThread(), &mut ran) };
    (unsafe { std::arch::x86_64::_rdtsc() }, ran)
}

pub fn run() -> ! {
    let Some(folder) = host::folder() else { loop { host::wait(60_000) } };
    let log = Log::new(&folder);
    log.say(&format!("ogc-cloth {} started", env!("CARGO_PKG_VERSION")));
    let mut file = File::default();
    let mut settings = file.read(&folder).unwrap_or_default();
    log.say(&format!("{settings:?}"));
    WIDE.store(settings.wide, Relaxed);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(settings.threads).start_handler(|_| crate::calm()).build();
    let pool = match pool {
        Ok(p) => Arc::new(p),
        Err(e) => { log.say(&format!("no threads: {e}")); loop { host::wait(60_000) } }
    };
    let mut renderer: Option<Renderer> = None;
    let mut outfit: Option<Outfit> = None;
    let now = Instant::now();
    let (mut last, mut quiet, mut next_look, mut next_pose, mut report) = (now, now + QUIET, now, now, now + REPORT);
    let (mut seen, mut since): (Option<(usize, Vec<Piece>)>, Instant) = (None, now);
    let mut refused: Vec<Vec<Piece>> = Vec::new();
    let mut tried: Option<Vec<Piece>> = None;
    // Meshes that were left with our points in them. If they are still there later, they get their own back first.
    let mut left: Vec<Mesh> = Vec::new();
    let mut again = 0;
    let mut figure: Option<host::Figure> = None;
    let mut key = false;
    let (tell_mark, marks) = std::sync::mpsc::channel::<String>();
    let mut player = None;
    let mut cost = Cost::default();
    let mut press = Arc::default();
    let (mut phone, mut next_phone, mut asked) = (false, now, false);
    loop {
        // While the phone is out nothing is worked out, written or sent: the clothes keep the shape they have and follow
        // the bones.
        host::wait(if phone { PHONE.as_millis() as u32 } else { 0 });
        let now = Instant::now();
        if now >= next_phone {
            next_phone = now + PHONE;
            let state = host::phone();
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
        let person = figure.map(|f| f.person).or(played);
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
                left.extend(o.meshes.into_iter().filter(|m| m.ours));
            }
            let rest = if swapped || person.is_none() { QUIET } else if paused { STILL } else { Duration::ZERO };
            (seen, quiet) = (None, quiet.max(now + rest));
            next_look = now;
            continue;
        }
        let Some(person) = person.filter(|_| now >= quiet) else { continue };
        let still = if figure.is_some() { SHOWN } else { STILL };

        if look {
            next_look = now + if figure.is_some() { LOOK_SHOWN } else { LOOK };
            if let Some(new) = file.read(&folder) {
                log.say(&format!("{new:?}"));
                settings = new;
                WIDE.store(settings.wide, Relaxed);
                refused.clear();
                again = 0;
            }
            if renderer.is_none() {
                match Renderer::find(host::base()) {
                    Ok(Some(r)) => renderer = Some(r),
                    Ok(None) => continue,
                    Err(why) => { log.say(&format!("nothing is done with this runner: {why}")); loop { host::wait(60_000) } }
                }
            }
            for mut m in left.drain(..) {
                renderer.into_iter().for_each(|r| m.give_back(r));
            }
            let worn = pieces(person);
            let stands = outfit.as_mut().is_some_and(|o| settings.enabled && o.worn == worn && o.still(&log));
            if !stands && let Some(mut o) = outfit.take() {
                if o.running {
                    o.tell(&log, &mut cost);
                }
                renderer.into_iter().for_each(|r| o.meshes.iter_mut().for_each(|m| m.give_back(r)));
                since = now;
                again = if o.worn == worn && settings.enabled { again + 1 } else { 0 };
                if again >= 6 {
                    log.say("started over too often, this outfit is left as it is");
                    refused.push(worn.clone());
                    again = 0;
                }
            }
            let look = Some((person, worn)).filter(|w| !w.1.is_empty());
            if look != seen {
                (seen, since) = (look, now);
            } else if let Some((_, worn)) = &seen
                && outfit.is_none() && settings.enabled && now - since > still && !refused.contains(worn)
                && let Some(at) = host::skeleton(person)
                && let Some(s) = crate::bones::Skeleton::read(at)
            {
                let engine = Engine::start(worn.clone(), s, pool.clone());
                outfit = Some(Outfit { person, worn: worn.clone(), engine, skeleton: at, meshes: Vec::new(), waiting: Vec::new(), order: VecDeque::new(), later: VecDeque::new(), served: 0, running: false, failed: false, turn: 0, since: now, shown: 0, whole: VecDeque::new(), named: Vec::new() });
            }
        }

        let (Some(o), Some(renderer)) = (&mut outfit, renderer) else { continue };
        if let Some(ready) = o.engine.ready() {
            let said = ready.and_then(|r| { let said = r.said.join("\n  "); o.bind(r).map(|()| said) });
            match said {
                Ok(said) => { log.say(&format!("outfit taken on, {}\n  {said}", if figure.is_some() { "on the figure that shows clothes" } else { "on the person played" })); o.engine.tune(settings.iterations, settings.parts); o.running = true }
                Err(why) if figure.is_some() && !o.running && tried.as_ref() != Some(&o.worn) => {
                    log.say(&format!("once more in a moment\n  {why}"));
                    (tried, since) = (Some(o.worn.clone()), now + ONCE_MORE);
                    o.meshes.iter_mut().for_each(|m| m.give_back(renderer));
                    outfit = None;
                    continue;
                }
                Err(why) => { log.say(&format!("this outfit is left as it is\n  {why}")); o.failed = true; if !o.running { refused.push(o.worn.clone()) } }
            }
        }
        if !o.running || o.failed {
            continue;
        }
        if now >= next_pose {
            next_pose = now + BEAT;
            if let Some(all) = crate::bones::Skeleton::read(o.skeleton).and_then(|s| s.now()) {
                press = crate::press::now(&press);
                o.engine.pose(all, press.clone());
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
            put += 1;
            cost.points += q.len();
            if !m.same() {
                log.say(&format!("mesh {i} was changed by somebody else, starting over"));
                // Not ours to put back any more.
                m.ours = false;
                o.failed = true;
                break;
            }
            if !m.put(q, renderer) {
                o.failed = true;
                break;
            }
        }
        if let Some(from) = begun.filter(|_| whole + put > 0) {
            let ms = t.elapsed().as_secs_f64() * 1e3;
            (cost.sends, cost.sum) = (cost.sends + 1, cost.sum + ms);
            if ms > cost.most {
                let to = ticks();
                (cost.most, cost.longest) = (ms, (whole, put, (to.1 - from.1) as f64 / (to.0 - from.0).max(1) as f64));
            }
        }
        marks.try_iter().for_each(|m| log.say(&m));
        let down = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(MARK) } < 0;
        if down && !std::mem::replace(&mut key, down) && let Some(s) = crate::bones::Skeleton::read(o.skeleton) {
            let (worn, own, named) = (o.worn.clone(), o.meshes.iter().map(|m| m.part.clone()).collect::<Vec<_>>(), o.named.clone());
            let (folder, tell) = (folder.clone(), tell_mark.clone());
            std::thread::spawn(move || { crate::calm(); let _ = tell.send(crate::mark::keep(&worn, s, &own, &named, &folder)); });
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
    /// Finds the bones the solver asked for. Script only.
    fn bind(&mut self, r: Ready) -> Result<(), String> {
        let s = crate::bones::Skeleton::read(self.skeleton).ok_or("the skeleton is gone")?;
        let slot = |n: u32| host::bone(self.skeleton, n).and_then(|b| s.slot(b));
        let from = r.names.iter().map(|n| {
            if let Some(at) = slot(*n) {
                return Ok(Source::Slot(at));
            }
            let made = r.made.get(n).ok_or_else(|| format!("bone {n:08x} is not known"))?;
            let on = made.parent.and_then(slot).ok_or_else(|| format!("bone {n:08x} and the one it hangs on are not there"))?;
            Ok(Source::On(on, made.local))
        }).collect::<Result<Vec<_>, String>>()?;
        self.named = r.names.iter().zip(&from).filter_map(|(n, s)| match s { Source::Slot(s) => Some((*n, *s)), Source::On(..) => None }).collect();
        self.since = Instant::now();
        self.meshes = r.parts.into_iter().map(|p| Mesh { now: p.as_was(), part: p, ours: false }).collect();
        self.waiting = vec![None; self.meshes.len()];
        self.engine.bones(from);
        Ok(())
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
        log.say(&format!(
            "{} updates of {:.1} ms on average, {:.1} at most, taken along to {} poses in {:.2} ms each; {} contacts, {} points on a wrong side, {} at the edge of a box; \
             sent in {} frames, {} points, {:.3} ms of the game's time each, {:.3} at most ({} shown, {} written, ran {:.0}% of it); \
             the chest trembles by {:.1} mm as the ribcage has it, {:.1} by all bones, {:.1} as sent in half of the frames, {:.1}, {:.1}, {:.1} in the worst tenth{pressed}",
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
        self.turn += 1;
        let m = &self.meshes[self.turn % self.meshes.len()];
        if m.part.loose_now().is_none_or(|l| l != m.part.loose) {
            log.say("the points the game moves by itself are others now, starting over");
            return false;
        }
        true
    }
}
