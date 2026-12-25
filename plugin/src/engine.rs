//! The solver on threads of its own. The game's thread leaves the newest pose and takes the newest answer, and never
//! waits for either.
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::bones::{Made, Rest, Skeleton, Trs, check, records};
use crate::foresee::foresee;
use crate::garment::Piece;
use crate::scene::{Scene, params};
use crate::wear::{Part, find, read_worn};

/// Meshes that are only seen from further away get new points once in so many updates.
const FAR: u32 = 6;
/// Poses kept, to see where the bones are going.
const KNOWN: usize = 3;
/// The solver rests after an update for this part of the time it worked while she moves, and for all of it while she stands
/// still.
const REST: f32 = 0.5;
/// A frame is not taken to be longer than this.
const LATE: Duration = Duration::from_millis(34);

/// Where a bone's place comes from: its slot in the game's list, or, for one the person lacks, the bone it hangs on.
#[derive(Clone, Copy, Debug)]
pub enum Source {
    Slot(usize),
    On(usize, Trs),
}

/// What the game's thread needs to know once a scene stands.
pub struct Ready {
    pub names: Vec<u32>,
    pub made: HashMap<u32, Made>,
    pub parts: Vec<Part>,
    pub said: Vec<String>,
}

/// New points for the meshes, by number, only for those that changed.
pub type Answer = Vec<(usize, Vec<u64>)>;

#[derive(Clone, Copy, Debug, Default)]
pub struct Load {
    pub updates: u32,
    pub sum_ms: f32,
    pub most_ms: f32,
    pub contacts: usize,
    pub tangled: usize,
    /// Points held at the edge of their mesh's box.
    pub cut: usize,
}

#[derive(Default)]
struct Desk {
    ready: Option<Result<Ready, String>>,
    sources: Option<Vec<Source>>,
    /// The newest pose first, and whether it is still to be worked on.
    poses: VecDeque<(Instant, Vec<u8>)>,
    new: bool,
    answer: Option<Answer>,
    load: Load,
}

#[derive(Default)]
struct Shared {
    desk: Mutex<Desk>,
    bell: Condvar,
    stop: AtomicBool,
    iterations: AtomicU32,
    parts: AtomicU32,
}

impl Shared {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// One outfit being solved. Ends with its owner.
pub struct Engine(Arc<Shared>);

impl Drop for Engine {
    fn drop(&mut self) {
        self.0.stop.store(true, Relaxed);
        self.0.bell.notify_all();
    }
}

fn poses(all: &[u8], from: &[Source]) -> Option<Vec<Trs>> {
    from.iter()
        .map(|s| match s {
            Source::Slot(s) => Skeleton::one(all, *s),
            Source::On(s, local) => Some(Trs::of(&Skeleton::one(all, *s)?.matrix().after(&local.matrix()))),
        })
        .collect()
}

fn set_up(worn: &[Piece], skeleton: Skeleton) -> (Result<(Scene, Rest), String>, Vec<String>) {
    let mut said = Vec::new();
    let made = || {
        let own = records(skeleton.data, None).ok_or("the person's bones as made cannot be read")?;
        let mut rest = Rest(own.iter().copied().collect());
        // The game's own matrices of the same bones must say the same.
        let off = check(skeleton.data, &own, &rest).ok_or("a bone without a place")?;
        said.push(format!("{} bones of the person, their two descriptions differ by {off:.5}", own.len()));
        if off > 0.01 {
            return Err("the person's bones are not laid out as expected".to_owned());
        }
        let worn = read_worn(&find(worn), &rest.0);
        said.extend(worn.said.iter().cloned());
        for (n, m) in &worn.bones {
            rest.0.entry(*n).or_insert(*m);
        }
        Ok((Scene::new(&worn, &rest)?, rest))
    };
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(made)).unwrap_or_else(|_| Err("setting up failed".into()));
    (done, said)
}

impl Engine {
    pub fn start(worn: Vec<Piece>, skeleton: Skeleton, pool: Arc<rayon::ThreadPool>) -> Engine {
        let shared = Arc::new(Shared::default());
        let s = shared.clone();
        std::thread::spawn(move || {
            crate::calm();
            let fail = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pool.install(|| work(&s, &worn, skeleton))));
            if fail.is_err() {
                s.desk().ready = Some(Err("the solver stopped by a fault".into()));
            }
        });
        Engine(shared)
    }

    pub fn tune(&self, iterations: u32, parts: u32) {
        self.0.iterations.store(iterations, Relaxed);
        self.0.parts.store(parts, Relaxed);
    }

    pub fn ready(&self) -> Option<Result<Ready, String>> {
        self.0.desk().ready.take()
    }

    pub fn bones(&self, from: Vec<Source>) {
        self.0.desk().sources = Some(from);
    }

    /// Leaves a pose. One that was not taken yet is out of date.
    pub fn pose(&self, all: Vec<u8>) {
        let mut d = self.0.desk();
        d.poses.truncate(KNOWN - 1);
        d.poses.push_front((Instant::now(), all));
        d.new = true;
        drop(d);
        self.0.bell.notify_all();
    }

    pub fn answer(&self) -> Option<Answer> {
        self.0.desk().answer.take()
    }

    pub fn load(&self) -> Load {
        std::mem::take(&mut self.0.desk().load)
    }
}

fn work(s: &Shared, worn: &[Piece], skeleton: Skeleton) {
    let clock = Instant::now();
    let (made, mut said) = set_up(worn, skeleton);
    let (mut scene, rest) = match made {
        Ok(m) => m,
        Err(why) => {
            said.push(why);
            s.desk().ready = Some(Err(said.join("\n  ")));
            return;
        }
    };
    said.append(&mut scene.said);
    said.push(format!("set up in {:.0} ms", clock.elapsed().as_secs_f32() * 1e3));
    s.desk().ready = Some(Ok(Ready {
        names: scene.names.clone(), made: rest.0, parts: scene.targets.iter().map(|t| t.part.clone()).collect(), said,
    }));
    let mut sources: Vec<Source> = Vec::new();
    let mut last: Vec<Vec<u64>> = scene.targets.iter().map(Scene::unmoved).collect();
    let mut round = 0;
    // What an update takes, more or less.
    let mut usual = Duration::ZERO;
    loop {
        let all = {
            let mut d = s.desk();
            loop {
                if s.stop.load(Relaxed) {
                    return;
                }
                if let Some(from) = d.sources.take() {
                    sources = from;
                }
                if !sources.is_empty() && std::mem::take(&mut d.new) {
                    break d.poses.clone();
                }
                d = s.bell.wait(d).unwrap_or_else(|e| e.into_inner());
            }
        };
        // A bone that is no number for a moment: the next pose will do.
        let clock = Instant::now();
        let known: Vec<_> = all.iter().map_while(|(t, p)| Some((all[0].0 - *t, poses(p, &sources)?))).collect();
        if known.is_empty() {
            continue;
        }
        // The answer is seen from the end of this update to the end of the next one, on the bones of the next frame.
        let frame = known.get(1).map_or(Duration::ZERO, |k| k.0.min(LATE));
        let pose = foresee(&known, all[0].0.elapsed() + usual.mul_f32(1.0 + (1.0 + REST) / 2.0) + frame);
        let stats = scene.step(&pose, &params(s.iterations.load(Relaxed).clamp(1, 30), s.parts.load(Relaxed).clamp(1, 32)));
        let mut answer: Answer = Vec::new();
        let mut cut = 0;
        for (i, t) in scene.targets.iter().enumerate().filter(|t| !t.1.part.far || round % FAR == 0) {
            let (q, c) = scene.pack(t);
            cut += c;
            if t.part.differ(&q, &last[i]) {
                last[i].clone_from(&q);
                answer.push((i, q));
            }
        }
        round += 1;
        let took = clock.elapsed();
        let ms = took.as_secs_f32() * 1e3;
        usual = if usual.is_zero() { took.min(LATE) } else { usual.mul_f32(0.9) + took.min(3 * LATE).mul_f32(0.1) };
        let mut d = s.desk();
        // What was not taken yet and did not change again still has to go.
        if let Some(old) = d.answer.take() {
            for (i, q) in old {
                if !answer.iter().any(|a| a.0 == i) {
                    answer.push((i, q));
                }
            }
        }
        d.answer = Some(answer).filter(|a| !a.is_empty());
        let l = &mut d.load;
        (l.updates, l.sum_ms, l.most_ms) = (l.updates + 1, l.sum_ms + ms, l.most_ms.max(ms));
        (l.contacts, l.tangled, l.cut) = (stats.contacts, stats.tangled, cut);
        drop(d);
        // The answer is kept in the space of the shape as made and holds until the next one.
        std::thread::sleep(if scene.lively() { took.mul_f32(REST) } else { took });
    }
}
