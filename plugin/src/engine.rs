//! The solver on threads of its own. The game's thread leaves the newest pose and takes the newest answer, and never
//! waits for either.
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use ogc::math::V3;
use crate::lift::Falls;
use crate::world::{Moves, Place};
use crate::bones::{Made, Rest, Skeleton, Trs, check, records};
use crate::foresee::foresee;
use crate::garment::Piece;
use crate::press::Press;
use crate::ride::{Held, Rider, Rig, Trembling};
use crate::scene::{Scene, Target, params};
use crate::size;
use crate::wear::{Part, TAKEN, Worn, find, read_worn};

/// Meshes that are only seen from further away get new points once in so many updates of the solver.
const FAR: u32 = 6;
/// Poses kept, to see where the bones are going.
const KNOWN: usize = 3;
/// The solver rests after an update for so many times what it took: the rider keeps the layers apart until the next one.
const REST: f32 = 1.5;
/// But never longer than this.
const LONGEST: Duration = Duration::from_millis(60);
/// A pose is seen a frame or two after it was left. It is taken only so many frames ahead: every unevenness of the bones grows
/// with the way ahead and shows as trembling, and the room between the layers makes up for the rest.
const SEEN: f32 = 0.5;
/// Longest time a frame counts for.
const FRAME: Duration = Duration::from_millis(40);
/// How often it is asked whether the user set another size for something worn.
const ASK: Duration = Duration::from_millis(50);
/// A mesh gets new points when one of them is this far off, in metres.
const OFF: f64 = 2e-4;

/// Where a bone's place comes from: its slot in the game's list, or, for one the person lacks, the bone it hangs on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    Slot(usize),
    On(usize, Trs),
}

/// Where each of these bones is found: by its own slot, or by that of the bone it hangs on.
pub fn sources(names: &[u32], made: &HashMap<u32, Made>, slot: impl Fn(u32) -> Option<usize>) -> Result<Vec<Source>, String> {
    names.iter().map(|n| {
        if let Some(at) = slot(*n) { return Ok(Source::Slot(at)) }
        let made = made.get(n).ok_or_else(|| format!("bone {n:08x} is not known"))?;
        let on = made.parent.and_then(&slot).ok_or_else(|| format!("bone {n:08x} and the one it hangs on are not there"))?;
        Ok(Source::On(on, made.local))
    }).collect()
}

/// What the game's thread needs to know once a scene stands.
pub struct Ready {
    pub names: Vec<u32>,
    pub made: HashMap<u32, Made>,
    /// With the slopes that go with our words for the way the points look.
    pub parts: Vec<(Part, Option<Vec<u8>>)>,
    /// The lids of short tops, not to be drawn.
    pub lids: Vec<(crate::garment::Geometry, crate::lid::Words)>,
    /// The whole skirt and the fan that closes it, for `hide`.
    pub skirt: crate::hide::Faces,
    /// The knot of a string bikini top, for `drop`, and whether there is one.
    pub knot: (Vec<(crate::garment::Geometry, crate::lid::Words)>, bool),
    /// The meshes of what she wears over her chest, for `recall`.
    pub tops: Vec<crate::recall::Chest>,
    /// What is left out of her upper skin, and the regions of the lower one the game left out then.
    pub seam: Vec<(crate::garment::Geometry, crate::lid::Words)>,
    pub gone: Option<crate::garment::Regions>,
    pub said: Vec<String>,
    /// Her skin meshes, when this was made before vi_body had said how it presses any of them, see `late`.
    pub bare: Vec<usize>,
}

/// The garments over her chest. Not those with points that the game moves by itself and we take from it: these would stay
/// behind till the solver is there.
fn over_chest(worn: &crate::wear::Worn) -> Vec<crate::recall::Chest> {
    let strings = crate::drop::tops(worn);
    let over = worn.cloth.iter().chain(&worn.skin).filter(|s| !s.trunk && !s.hers && (s.cups || s.chest || s.across.is_some()) && s.parts.iter().all(|p| p.taken.is_none()));
    over.flat_map(|s| {
        let garment = crate::recall::number(s.parts.first().into_iter().flat_map(|p| p.as_was()));
        let string = s.parts.iter().any(|p| strings.contains(&p.at.points));
        s.parts.iter().map(move |p| crate::recall::Chest { points: p.at.points, garment, drawables: s.drawables.clone(), string })
    }).collect()
}

/// Whether vi_body now says it presses one of the skin meshes an outfit was made without a press for. It takes about a
/// second to get to a new outfit: a top made before that is made for skin that lies elsewhere a moment later.
pub fn late(bare: &[usize], press: &Press) -> bool {
    !press.by.is_empty() && bare.contains(&press.points)
}

/// New points for the meshes, by number, only for those that changed.
pub type Answer = Vec<(usize, New)>;

/// What a mesh is to hold: from `garment::BOX` on its box and its points, and the words for the way they look, if those are
/// ours to say.
#[derive(Clone, Debug)]
pub struct New {
    pub points: Vec<u64>,
    pub look: Vec<u32>,
}

#[derive(Clone, Debug, Default)]
pub struct Load {
    pub updates: u32,
    pub sum_ms: f32,
    pub most_ms: f32,
    /// Poses the rider took an answer along to, and the time that took.
    pub rides: u32,
    pub ride_ms: f32,
    /// See `ride::Trembling`, frame by frame.
    pub trembling: Vec<[f32; 3]>,
    pub contacts: usize,
    pub tangled: usize,
    /// Points of the skin that are pressed and the farthest way in mm, or `None` when that is about no mesh of hers.
    pub pressed: Option<(usize, f32)>,
    /// Points held at the edge of their mesh's box.
    pub cut: usize,
    /// How often clothes were made in another size, the longest time that took in ms, and the last sizes that are not as made.
    pub sized: (u32, f32, Vec<f32>),
    /// How fast she fell at most, m/s, and how far up a skirt went, 0 to 1.
    pub fell: (f32, f32),
    /// Her fastest way through the world, in her own space, and how fast she turned at most.
    pub went: (V3, f32),
    /// Each fall by itself.
    pub falls: Vec<Fall>,
}

/// How long she fell, how far, how fast at most, how far over she leaned at most, how far up the skirt went, how often the pose
/// jumped meanwhile, and the time since.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fall {
    pub took: f32,
    pub far: f32,
    pub fast: f32,
    pub upright: f32,
    pub up: f32,
    pub cuts: usize,
    since: f32,
}

#[derive(Default)]
struct Desk {
    ready: Option<Result<Ready, String>>,
    /// They change while an outfit is worn: after a load the game numbers her bones anew. The poses are always of these.
    sources: Option<Arc<Vec<Source>>>,
    /// The newest pose first, and whether it is still to be worked on.
    poses: VecDeque<(Instant, Vec<u8>)>,
    /// How high she was with the newest one, in the world.
    high: Option<f32>,
    /// And where, and how turned.
    place: Option<Place>,
    /// How the skin was pressed with the newest one.
    press: Arc<Press>,
    new: bool,
    /// The same for the rider.
    fresh: bool,
    /// The solver's last answer, its number and what it is for.
    held: Option<(u32, Arc<Held>, Arc<Set>)>,
    /// The outfit has to be read anew.
    anew: bool,
    answer: Option<Answer>,
    load: Load,
}

impl Desk {
    fn found(&mut self, from: Vec<Source>) {
        self.sources = Some(Arc::new(from));
        self.poses.clear();
        (self.new, self.fresh) = (false, false);
    }
}

/// The outfit in the sizes it has at the moment.
struct Set {
    rig: Arc<Rig>,
    /// In the order the game's thread knows the meshes by.
    targets: Vec<Target>,
    /// Of each bone needed, its place among those the game's thread was asked for.
    bones: Vec<usize>,
    /// Pieces by their drawables, and their sizes.
    sizes: Vec<(Vec<usize>, f32)>,
}

/// What was read from the game, to make the outfit in another size of.
struct Read {
    worn: Worn,
    rest: Rest,
    press: Arc<Press>,
}

impl Read {
    /// `first`: the bones and the meshes the game's thread knows. `None`: those of this scene.
    fn set(&self, sizes: &[f32], first: Option<(&[u32], &[usize])>) -> Result<(Scene, Set), String> {
        let mut scene = Scene::new(&size::sized(&self.worn, sizes), &self.rest, &self.press)?;
        let mut targets = std::mem::take(&mut scene.targets);
        let mut bones: Vec<usize> = (0..scene.names.len()).collect();
        if let Some((names, meshes)) = first {
            bones = scene.names.iter().map(|n| names.iter().position(|m| m == n)).collect::<Option<_>>().ok_or("other bones than before")?;
            let place = |t: &Target| meshes.iter().position(|m| *m == t.part.at.points);
            if targets.len() != meshes.len() || targets.iter().any(|t| place(t).is_none()) {
                return Err("other meshes than before".into());
            }
            targets.sort_by_key(|t| place(t));
        }
        let all = self.worn.skin.iter().chain(&self.worn.cloth);
        let set = Set { rig: scene.rig.clone(), targets, bones, sizes: all.zip(sizes).map(|(s, z)| (s.drawables.clone(), size::shown(s, *z))).collect() };
        Ok((scene, set))
    }

    /// Whether points that would move are the game's own to move: they were not taken from it when this was read.
    fn tied(&self, sizes: &[f32]) -> bool {
        self.worn.skin.iter().chain(&self.worn.cloth).zip(sizes).any(|(s, z)| *z != 1.0 && s.parts.iter().zip(&s.places).any(|(p, at)| p.taken.is_none() && p.loose.iter().zip(at).any(|(l, at)| *l && at.z > TAKEN)))
    }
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
        // Its meshes get their own points back, or are gone.
        if let Some((_, _, set)) = &self.0.desk().held { size::show(set.sizes.iter().map(|s| (s.0.clone(), 1.0))) }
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

/// `over`: nobody waits for it any more, she wears something else.
fn set_up(worn: &[Piece], skeleton: Skeleton, patient: bool, over: &AtomicBool) -> (Result<Read, String>, Vec<String>) {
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
        let found = find(worn);
        if over.load(Relaxed) { return Err("she wears something else by now".into()) }
        let mut worn = read_worn(&found, &rest.0);
        if over.load(Relaxed) { return Err("she wears something else by now".into()) }
        if patient && worn.soon { return Err("its front is still moved by the game".into()) }
        let press = worn.press();
        said.extend(worn.said.iter().cloned());
        for (n, m) in &worn.bones {
            rest.0.entry(*n).or_insert(*m);
        }
        Ok(Read { worn, rest, press })
    };
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(made)).unwrap_or_else(|_| Err("setting up failed".into()));
    (done, said)
}

/// What the last fault was, and where.
static FAULT: Mutex<Option<String>> = Mutex::new(None);

/// Has faults told to the log: the game has nowhere to show them.
pub fn tell_faults() {
    std::panic::set_hook(Box::new(|p| {
        let what = p.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
        *FAULT.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!("{what}, {}", p.location().map_or(String::new(), |l| l.to_string())));
    }));
}

/// Runs a thread's work; a fault in it ends this outfit and nothing else.
fn guarded(s: &Shared, work: impl FnOnce()) {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).is_err() {
        crate::sway::fault();
        let why = FAULT.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
        s.desk().ready = Some(Err(format!("the solver stopped by a fault: {why}")));
    }
}

impl Engine {
    pub fn start(person: usize, worn: Vec<Piece>, skeleton: Skeleton, pool: Arc<rayon::ThreadPool>, patient: bool) -> Engine {
        let shared = Arc::new(Shared::default());
        let s = shared.clone();
        std::thread::spawn(move || {
            crate::calm();
            #[cfg(windows)]
            crate::recall::learn(&worn);
            guarded(&s, || pool.install(|| work(&s, person, &worn, skeleton, patient)));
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

    /// Where the bones are found from now on. The poses left before go: in them they were in other places.
    pub fn bones(&self, from: Vec<Source>) {
        self.0.desk().found(from);
    }

    /// Leaves a pose. One that was not taken yet is out of date.
    pub fn pose(&self, all: Vec<u8>, press: Arc<Press>, high: Option<f32>, place: Option<Place>) {
        let mut d = self.0.desk();
        d.poses.truncate(KNOWN - 1);
        d.poses.push_front((Instant::now(), all));
        (d.press, d.high, d.place) = (press, high, place);
        (d.new, d.fresh) = (true, true);
        drop(d);
        self.0.bell.notify_all();
    }

    pub fn answer(&self) -> Option<Answer> {
        self.0.desk().answer.take()
    }

    /// Whether the outfit has to be read anew.
    pub fn anew(&self) -> bool {
        self.0.desk().anew
    }

    pub fn load(&self) -> Load {
        std::mem::take(&mut self.0.desk().load)
    }
}

fn work(s: &Arc<Shared>, person: usize, worn: &[Piece], skeleton: Skeleton, patient: bool) {
    let clock = Instant::now();
    let (made, mut said) = set_up(worn, skeleton, patient, &s.stop);
    let shape = |read: &Read| -> Result<_, String> {
        let (sizes, tunes) = (size::all(&read.worn), size::tunes(&read.worn));
        // A shape that cannot be made in this size is taken as it is.
        let (scene, set) = read.set(&sizes, None).or_else(|e| if sizes.iter().any(|s| *s != 1.0) { read.set(&vec![1.0; sizes.len()], None) } else { Err(e) })?;
        Ok(((scene, set), (sizes, tunes)))
    };
    // What needs only what was read is found meanwhile.
    let about = |read: &Read| {
        let gone = crate::garment::left_out(person, crate::garment::LOWERS);
        let (seam, what) = crate::seam::all(&read.worn, gone);
        let (lids, (skirt, (knot, tops))) = rayon::join(|| crate::lid::all(&read.worn), || rayon::join(|| crate::hide::of(&read.worn), || rayon::join(|| (crate::drop::of(&read.worn), crate::drop::has(&read.worn)), || over_chest(&read.worn))));
        (gone, seam, what, lids, skirt, knot, tops)
    };
    let made = made.and_then(|read| {
        let (set, about) = rayon::join(|| shape(&read), || about(&read));
        let ((scene, set), (sizes, tunes)) = set?;
        Ok((read, scene, set, sizes, tunes, about))
    });
    let (read, mut scene, set, mut sizes, mut tunes, (gone, seam, what, lids, skirt, knot, tops)) = match made {
        Ok(m) => m,
        Err(why) => {
            said.push(why);
            s.desk().ready = Some(Err(said.join("\n  ")));
            return;
        }
    };
    said.append(&mut scene.said);
    said.extend(what);
    said.push(format!("set up in {:.0} ms", clock.elapsed().as_secs_f32() * 1e3));
    let skins: Vec<usize> = read.worn.skin.iter().flat_map(|s| s.parts.iter().take(s.main).map(|p| p.at.points)).collect();
    let bare = if read.press.by.is_empty() || !skins.contains(&read.press.points) { skins } else { Vec::new() };
    s.desk().ready = Some(Ok(Ready {
        names: scene.names.clone(), made: read.rest.0.clone(), parts: set.targets.iter().map(|t| (t.part.clone(), t.flat())).collect(), lids, skirt, knot, tops, seam, gone, said, bare,
    }));
    let (names, meshes): (Vec<u32>, Vec<usize>) = (scene.names.clone(), set.targets.iter().map(|t| t.part.at.points).collect());
    let mut set = Arc::new(set);
    // Straight and out of the skin at once; what the solver adds comes little by little. Else a top would first be seen as the
    // game has it.
    s.desk().held = Some((0, Arc::new(scene.held()), set.clone()));
    let rider = s.clone();
    std::thread::spawn(move || guarded(&rider, || {
        // Threads of its own: it must not wait for the solver's. A sixth of what the machine has, at most four: with a jacket over
        // a top one alone takes too long for a pose.
        let own = std::thread::available_parallelism().map_or(1, |n| (n.get() / 6).clamp(1, 4));
        match rayon::ThreadPoolBuilder::new().num_threads(own).start_handler(|_| crate::calm()).build() {
            Ok(one) => one.install(|| ride(&rider)),
            Err(e) => rider.desk().ready = Some(Err(format!("no thread: {e}"))),
        }
    }));
    let mut asked = Instant::now();
    for round in 1.. {
        let (all, sources, press) = {
            let mut d = s.desk();
            loop {
                if s.stop.load(Relaxed) {
                    return;
                }
                if let Some(from) = d.sources.clone() && std::mem::take(&mut d.new) && let Some((_, p)) = d.poses.front() {
                    break (p.clone(), from, d.press.clone());
                }
                d = s.bell.wait(d).unwrap_or_else(|e| e.into_inner());
            }
        };
        // A bone that is no number for a moment: the next pose will do.
        let clock = Instant::now();
        let Some(pose) = poses(&all, &sources) else { continue };
        if asked.elapsed() >= ASK {
            asked = Instant::now();
            let now = size::all(&read.worn);
            let set_to = size::tunes(&read.worn);
            // What is set for a top counts only while it is small.
            let tuned = set_to.iter().zip(&tunes).zip(&now).any(|((a, b), s)| a != b && (*s < 1.0 - size::SAME || a.loosens() || b.loosens()));
            if tuned || now.iter().zip(&sizes).any(|(a, b)| (a - b).abs() > size::SAME) {
                (sizes, tunes) = (now, set_to);
                // The old one is shown until this one stands.
                match if read.tied(&sizes) { Err(String::new()) } else { read.set(&sizes, Some((&names, &meshes))) } {
                    Ok((new, its)) => {
                        (scene, set) = (new, Arc::new(its));
                        let l = &mut s.desk().load;
                        l.sized = (l.sized.0 + 1, l.sized.1.max(asked.elapsed().as_secs_f32() * 1e3), sizes.iter().copied().filter(|s| *s != 1.0).collect());
                    }
                    Err(_) => {
                        s.desk().anew = true;
                        return;
                    }
                }
            }
        }
        let pose: Vec<Trs> = set.bones.iter().map(|b| pose[*b]).collect();
        let stats = scene.step(&pose, &press, &params(s.iterations.load(Relaxed).clamp(1, 30), s.parts.load(Relaxed).clamp(1, 32)));
        let held = Arc::new(scene.held());
        let took = clock.elapsed();
        let ms = took.as_secs_f32() * 1e3;
        let mut d = s.desk();
        d.held = Some((round, held, set.clone()));
        let l = &mut d.load;
        (l.updates, l.sum_ms, l.most_ms) = (l.updates + 1, l.sum_ms + ms, l.most_ms.max(ms));
        (l.contacts, l.tangled) = (stats.contacts, stats.tangled);
        drop(d);
        std::thread::sleep(took.mul_f32(REST).min(LONGEST));
    }
}

/// Takes the last answer along to every new pose, and makes the meshes' points of it.
fn ride(s: &Shared) {
    let mut last: Vec<Vec<u64>> = Vec::new();
    let mut shown: Option<Arc<Set>> = None;
    let (mut rider, mut trembling) = (Rider::default(), Trembling::default());
    let mut far = 0;
    let mut one: Option<Fall> = None;
    let (mut falls, mut before) = (Falls::default(), None::<Instant>);
    let mut moves = Moves::default();
    loop {
        let (all, sources, press, high, place, (round, held, set)) = {
            let mut d = s.desk();
            loop {
                if s.stop.load(Relaxed) {
                    return;
                }
                if let Some(from) = d.sources.clone() && let Some(held) = d.held.clone() && std::mem::take(&mut d.fresh) {
                    break (d.poses.clone(), from, d.press.clone(), d.high, d.place, held);
                }
                d = s.bell.wait(d).unwrap_or_else(|e| e.into_inner());
            }
        };
        let clock = Instant::now();
        let known: Vec<_> = all.iter().map_while(|(t, p)| Some((all[0].0 - *t, poses(p, &sources)?))).map(|(t, p)| (t, set.bones.iter().map(|b| p[*b]).collect::<Vec<Trs>>())).collect();
        if known.is_empty() {
            continue;
        }
        let frame = known.get(1).map_or(Duration::ZERO, |k| k.0.min(FRAME));
        let (rig, targets) = (&*set.rig, &set.targets);
        if shown.as_ref().is_none_or(|o| !Arc::ptr_eq(o, &set)) {
            if shown.is_none() { last = targets.iter().map(Scene::unmoved).collect() }
            (rider, trembling, far) = (Rider::default(), Trembling::default(), 0);
        }
        let since = before.replace(all[0].0).map_or(1.0, |b| (all[0].0 - b).as_secs_f32());
        (rider.fall, rider.goes) = (falls.next(high, since), moves.next(place, since));
        let pose = foresee(&known, frame.mul_f32(SEEN));
        let moved = rider.ride(rig, &held, &pose, &press, frame.as_secs_f32());
        let trembles = trembling.look(rig, &moved, &known[0].1);
        // The first answer goes to all meshes.
        let also_far = far == 0 || round >= far + FAR || rider.is_new();
        if also_far {
            far = round;
        }
        let mut answer: Answer = Vec::new();
        let mut cut = 0;
        for (i, t) in targets.iter().enumerate().filter(|t| also_far || !t.1.part.far) {
            let (q, c) = t.pack_turned(|v| moved[v], &rig.made, rig.turned_over(t.on(), rider.up().0), rider.stood());
            cut += c;
            if t.part.differ(&q, &last[i], OFF) {
                last[i].clone_from(&q);
                answer.push((i, New { points: q, look: t.look(rider.turned()) }));
            }
        }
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
        if shown.as_ref().is_none_or(|o| !Arc::ptr_eq(o, &set)) {
            size::show(set.sizes.iter().cloned());
            shown = Some(set.clone());
        }
        let l = &mut d.load;
        l.trembling.extend(trembles);
        l.pressed = if press.by.is_empty() { Some((0, 0.0)) } else { rig.say(&press) };
        let (up, upright) = rider.up();
        let g = rider.goes;
        if g.v.norm() > l.went.0.norm() { l.went.0 = g.v }
        l.went.1 = l.went.1.max(g.w.abs());
        l.fell = (l.fell.0.max(rider.fall), l.fell.1.max(up));
        if rider.fall > 0.0 {
            let f = one.get_or_insert(Fall { upright: 1.0, cuts: rider.cuts, ..Fall::default() });
            (f.took, f.far, f.fast, f.upright, f.since) = (f.took + since, f.far + rider.fall * since, f.fast.max(rider.fall), f.upright.min(upright), 0.0);
        }
        // It may come up a little more after she stands.
        if let Some(mut f) = one.take() {
            (f.up, f.since) = (f.up.max(up), f.since + since);
            if f.since < 0.3 { one = Some(f) } else if f.fast > 1.5 && l.falls.len() < 20 { f.cuts = rider.cuts - f.cuts.min(rider.cuts); l.falls.push(f) }
        }
        (l.rides, l.ride_ms, l.cut) = (l.rides + 1, l.ride_ms + clock.elapsed().as_secs_f32() * 1e3, cut);
        // Last: the meshes do not wait for this.
        drop(d);
        if crate::wall::is_on() {
            rig.wall.say(if rig.wall.count() > 0 { rig.room(&pose, &press, &moved) } else { Vec::new() });
        }
    }
}

#[cfg(test)]
mod bones_move {
    use super::*;
    use ogc::math::v3;

    fn pose(at: &[f32]) -> Vec<u8> {
        at.iter().flat_map(|x| [0.0, 0.0, 0.0, 1.0, *x, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 0.0f32]).flat_map(f32::to_le_bytes).collect()
    }

    #[test]
    fn after_the_game_numbers_her_bones_anew_no_pose_is_read_with_the_old_numbers() {
        let e = Engine(Arc::new(Shared::default()));
        let left = |e: &Engine| { let d = e.0.desk(); (d.poses.len(), d.new, d.fresh, d.sources.clone().unwrap()) };
        e.bones(vec![Source::Slot(1)]);
        e.pose(pose(&[1.0, 2.0, 3.0]), Arc::default(), None, None);
        e.pose(pose(&[1.0, 2.0, 3.0]), Arc::default(), None, None);
        assert_eq!((left(&e).0, left(&e).1, left(&e).2), (2, true, true));
        // A bone came in before it.
        e.bones(vec![Source::Slot(2)]);
        assert_eq!((left(&e).0, left(&e).1, left(&e).2), (0, false, false));
        e.pose(pose(&[1.0, 9.0, 2.0]), Arc::default(), None, None);
        let d = e.0.desk();
        let now = poses(&d.poses[0].1, d.sources.as_ref().unwrap()).unwrap();
        assert_eq!((d.poses.len(), now[0].t), (1, v3(2.0, 0.0, 0.0)));
    }

    #[test]
    fn bones_with_other_numbers_are_other_sources_also_the_ones_that_only_hang_on_them() {
        let local = Trs { q: [0.0, 0.0, 0.0, 1.0], t: v3(0.0, 0.0, 0.1), s: v3(1.0, 1.0, 1.0) };
        let made = HashMap::from([(7, Made { parent: Some(5), local })]);
        let of = |slots: &[(u32, usize)]| sources(&[5, 7], &made, |n| slots.iter().find(|s| s.0 == n).map(|s| s.1));
        let first = of(&[(5, 550)]).unwrap();
        assert_eq!(first, [Source::Slot(550), Source::On(550, local)]);
        assert_eq!(of(&[(5, 550)]).unwrap(), first);
        assert_eq!(of(&[(5, 553)]).unwrap(), [Source::Slot(553), Source::On(553, local)]);
        assert_eq!(of(&[(5, 553), (7, 719)]).unwrap(), [Source::Slot(553), Source::Slot(719)]);
        assert!(of(&[(7, 719)]).is_err());
    }
}

#[cfg(test)]
mod late_tests {
    use super::*;

    #[test]
    fn a_press_that_comes_after_the_outfit_was_made_is_seen() {
        let pressed = Press::new(7, vec![(0, ogc::math::v3(0.0, 0.01, 0.0))]);
        assert!(late(&[5, 7], &pressed));
        // Nothing pressed yet, another person's mesh, or an outfit made with the press.
        assert!(!late(&[5, 7], &Press::new(7, Vec::new())));
        assert!(!late(&[5], &pressed));
        assert!(!late(&[], &pressed));
    }
}
