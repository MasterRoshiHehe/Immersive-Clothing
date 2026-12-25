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

/// An outfit must stay this long before it is taken on.
const STILL: Duration = Duration::from_millis(1_500);
/// After a change of person, a load or a pause: hands off for this long.
const QUIET: Duration = Duration::from_secs(8);
/// A frame longer than this was a pause.
const PAUSE: Duration = Duration::from_secs(1);
/// Poses are not given more often than this.
const BEAT: Duration = Duration::from_millis(14);
const LOOK: Duration = Duration::from_millis(250);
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
    running: bool,
    failed: bool,
    turn: usize,
}

#[derive(Default)]
struct Cost {
    sends: u32,
    points: usize,
    sum: f64,
    most: f64,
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
    // Meshes that were left with our points in them. If they are still there later, they get their own back first.
    let mut left: Vec<Mesh> = Vec::new();
    let mut again = 0;
    let mut cost = Cost::default();
    loop {
        host::wait(0);
        let now = Instant::now();
        let person = host::player();
        let paused = now - last > PAUSE;
        last = now;
        let changed = outfit.as_ref().is_some_and(|o| person != Some(o.person));
        if paused || changed || person.is_none() {
            if changed && outfit.is_some() {
                log.say("another person is played, hands off");
            }
            // Its memory may be gone: nothing is written there any more.
            if (changed || person.is_none()) && let Some(o) = outfit.take() {
                left.extend(o.meshes.into_iter().filter(|m| m.ours));
            }
            (seen, quiet) = (None, now + if changed || person.is_none() { QUIET } else { STILL });
            continue;
        }
        let Some(person) = person.filter(|_| now >= quiet) else { continue };

        if now >= next_look {
            next_look = now + LOOK;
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
                && outfit.is_none() && settings.enabled && now - since > STILL && !refused.contains(worn)
                && let Some(at) = host::skeleton(person)
                && let Some(s) = crate::bones::Skeleton::read(at)
            {
                let engine = Engine::start(worn.clone(), s, pool.clone());
                outfit = Some(Outfit { person, worn: worn.clone(), engine, skeleton: at, meshes: Vec::new(), waiting: Vec::new(), order: VecDeque::new(), running: false, failed: false, turn: 0 });
            }
        }

        let (Some(o), Some(renderer)) = (&mut outfit, renderer) else { continue };
        if let Some(ready) = o.engine.ready() {
            let said = ready.and_then(|r| { let said = r.said.join("\n  "); o.bind(r).map(|()| said) });
            match said {
                Ok(said) => { log.say(&format!("outfit taken on\n  {said}")); o.engine.tune(settings.iterations, settings.parts); o.running = true }
                Err(why) => { log.say(&format!("this outfit is left as it is\n  {why}")); o.failed = true; if !o.running { refused.push(o.worn.clone()) } }
            }
        }
        if !o.running || o.failed {
            continue;
        }
        if now >= next_pose {
            next_pose = now + BEAT;
            if let Some(all) = crate::bones::Skeleton::read(o.skeleton).and_then(|s| s.now()) {
                o.engine.pose(all);
            }
        }
        for (i, q) in o.engine.answer().into_iter().flatten() {
            // What waits there is out of date.
            if o.waiting[i].replace(q).is_none() {
                o.order.push_back(i);
            }
        }
        // As many meshes as fit into the time allowed for one frame, the others in the next ones.
        let t = Instant::now();
        let mut sent = false;
        while let Some(i) = o.order.pop_front() {
            let Some(q) = o.waiting[i].take() else { continue };
            let m = &mut o.meshes[i];
            sent = true;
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
            if t.elapsed().as_secs_f32() * 1e3 >= settings.budget {
                break;
            }
        }
        if sent {
            let ms = t.elapsed().as_secs_f64() * 1e3;
            (cost.sends, cost.sum, cost.most) = (cost.sends + 1, cost.sum + ms, cost.most.max(ms));
        }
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
        self.meshes = r.parts.into_iter().map(|p| Mesh { now: p.as_was(), part: p, ours: false }).collect();
        self.waiting = vec![None; self.meshes.len()];
        self.engine.bones(from);
        Ok(())
    }

    /// What it did and what that took since the last time.
    fn tell(&self, log: &Log, cost: &mut Cost) {
        let (l, c) = (self.engine.load(), std::mem::take(cost));
        log.say(&format!(
            "{} updates of {:.1} ms on average, {:.1} at most; {} contacts, {} points on a wrong side, {} at the edge of a box; \
             sent in {} frames, {} points, {:.3} ms of the game's time each, {:.3} at most",
            l.updates, l.sum_ms / l.updates.max(1) as f32, l.most_ms, l.contacts, l.tangled, l.cut, c.sends, c.points, c.sum / f64::from(c.sends.max(1)), c.most,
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
