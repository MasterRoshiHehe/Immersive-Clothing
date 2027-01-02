//! Between two answers of the solver the bones move on, and layers that hang on other bones do not move on together: the front
//! of a jacket swings with the chest, a knotted top hardly does. The rider keeps, for every new pose, each layer as far off
//! the one below it as the last answer had it. It only moves points along the way out, and is cheap enough for every frame.
use std::borrow::Cow;
use std::collections::VecDeque;
use std::sync::Arc;

use ogc::contact::{Body, Cloth};
use ogc::math::{V3, v3};
use ogc::mesh::Csr;
use rayon::prelude::*;

use crate::arms::{Arms, Sides};
use crate::even::Even;
use crate::straps::Straps;
use crate::bones::{Aff, Trs};
use crate::cups::Cups;
use crate::edge::Edge;
use crate::firm::{Firm, Laid};
use crate::press::Press;
use crate::shade;
use crate::scene::{Bone, Hang, bend, place};
use crate::iron::Iron;
use crate::lining::Lining;
use crate::hard::Hard;
use crate::open::Open;
use crate::sway::{Sway, Swing};
use crate::cord::Cords;
use crate::tent::{Rule, Tent};

/// Two places of two layers further apart than this do not know of each other.
const NEAR: f32 = 0.025;
/// A gap wider than this may close down to it.
const KEEP: f32 = 0.012;
/// What evening out may leave of it.
const LEAST: f32 = 0.004;
/// Cloth that came forward by more than this did.
const CAME: f32 = 0.001;
/// What is kept free over it at least.
const ROOM: f32 = 0.008;
/// So far the middle of a face stays off the skin.
const CLEAR: f32 = 0.0015;
/// Poses after a cut until everything has settled in the new one.
const SINCE: usize = 12;
/// Farthest one hold moves a point.
const MOST: f32 = 0.05;
/// Two places of two layers still belong together while the bones have moved them no further than this against each other
/// since the hold was made, and twice as far apart they do not any more: an arm that lay against her side was taken away from
/// it, and what was a hold would throw its sleeve out.
const PART: f32 = 0.06;
/// A way longer than this is none. On bones that make things a third as big a way of 10 cm is one of 30.
const FAR: f32 = 0.5;
/// Seconds in which most of the way from one answer to the next is gone.
const FADE: f32 = 0.15;
/// The same for cloth that comes forward between the breasts.
const RISE: f32 = 0.1;
/// Seconds in which most of the way to a new shape is gone: the solver's answers, the holds between layers and the press
/// change what is shown from one frame to the next, which shows as twitching.
const CALM: f32 = 0.08;
/// See `Turn`.
const TURNS: usize = 3;
/// The same for tight tops that are kept out of the skin.
const CLOSE: f32 = 0.03;
/// With frames shorter than this, in seconds, what is dear to work out takes turns: the coarse meshes in one, the near ones in
/// the next. The edges have one turn in so many.
const FAST: f32 = 0.025;
const EDGES: usize = 4;
/// What went this far down with an edge is of it.
const PULLED: f32 = 0.001;
/// A point drawn further than this is looked at once more.
const DRAWN: f32 = 0.0005;
/// Sharp lines are looked for in every so-manieth pose.
const IRONED: usize = 3;
/// With more than this share of the lines left ironing is not begun, and with more than that it ends.
const WORTH: [f32; 2] = [1.05, 1.15];
/// So far a sharp line on looser cloth may be let down.
const DOWN: f32 = 0.001;
/// A point of a piece in another size is no further than this from where it was made.
const HOME: f32 = 1.0;
/// Below this height as made (her hips are at 0), m, an arm pushes no cloth: her hand goes into it, as without the mod.
const ARMS_FROM: f32 = 0.1;
/// So many cm2 torn or folded over are too much.
const SPOILT: f32 = 60.0;
/// Of a large garment this share of it, or a long coat would be let go for less than a bra.
const SHARE: f32 = 0.008;
/// Who went no further than this (0.2 mm, squared) is not looked at again.
const BARELY: f32 = 4e-8;
/// So many times in a row, `ASK` apart, until it counts.
const LOOKS: u32 = 4;
/// Seconds after which it is asked again what the user chose.
const ASK: f32 = 0.25;
/// How many times the way each point was pushed is evened out with those next to it.
const EVEN: usize = 2;
/// Every so many points of the chest are watched for trembling.
const WATCHED: usize = 8;

/// A place on a layer (corners and shares) that is to stay `gap` over a place on the one below.
#[derive(Clone, Copy)]
struct Hold {
    up: ([u32; 3], [f32; 3]),
    low: ([u32; 3], [f32; 3]),
    gap: f32,
    /// Where the game had the upper one from the lower one: how far off its face, and how far along it.
    was: [f32; 2],
}

impl Hold {
    fn lies(&self, game: &[V3]) -> [f32; 2] {
        let [a, b, c] = self.low.0.map(|v| game[v as usize]);
        let way = at(game, self.up) - at(game, self.low);
        let n = (b - a).cross(c - a).normalized();
        let off = way.dot(n);
        [off, (way - n * off).norm()]
    }

    /// How much of it still counts.
    fn share(&self, game: &[V3]) -> f32 {
        let is = self.lies(game);
        (2.0 - (is[0] - self.was[0]).hypot(is[1] - self.was[1]) / PART).clamp(0.0, 1.0)
    }
}

/// What does not change while an outfit is worn.
pub struct Rig {
    /// The room a tight top leaves her skin, for vi_body.
    pub wall: crate::wall::Wall,
    /// The clothes and then the skin as made: what `wall` says its points by.
    pub wall_made: Vec<V3>,
    pub bones: Vec<Bone>,
    /// Points of small tops among the skin, each with the face of her trunk it goes with and by how much at each corner.
    pub follow: Vec<(u32, [u32; 3], [f32; 3])>,
    pub skin_made: Vec<V3>,
    /// Shorts that hang on her like skin and can be slid down: which of the skin they are, and their way.
    pub slides: Vec<(std::ops::Range<usize>, crate::slide::Slide)>,
    /// Tops that can be pulled down: which of the points of the clothes and then of the skin, their drawables, and their way.
    pub tops: Vec<(std::ops::Range<usize>, Vec<usize>, crate::slide::Slide)>,
    /// By point of the skin: how far the press holds it further in than the near mesh has it ([`crate::atop`]).
    pub skin_short: Vec<f32>,
    pub skin_hang: Hang,
    /// Of each mesh of the skin worked with: its point buffer, and which of the points above each of its points is.
    pub skins: Vec<(usize, Vec<u32>)>,
    pub made: Vec<V3>,
    pub hang: Hang,
    /// The points next to each point of the clothes.
    pub ring: Csr<u32>,
    /// Where each layer's points begin, and the end of the last one's.
    pub from: Vec<usize>,
    /// The bone of the ribcage.
    pub chest: Option<usize>,
    /// The bone the front of the clothes is looked at from.
    pub chest_at: Option<usize>,
    pub tent: Option<Tent>,
    /// Strings between two cups, of the coarse meshes: by the points of all clothes and then the skin, and which garment that is.
    pub cords: Vec<(Cords, Option<usize>)>,
    /// Fronts of open garments, from the skin outwards.
    pub opens: Vec<Open>,
    pub cups: Vec<Cups>,
    pub edges: Vec<Edge>,
    /// Garments that may run straight across the gap between the breasts: their drawables, and whether they do by their shape.
    pub pieces: Vec<(Vec<usize>, bool)>,
    pub fine: Vec<Fine>,
    /// A top that can be untied and fall off her.
    pub untie: Option<crate::drop::Untie>,
    pub arms: Arms,
    /// What gives way to them: of the clothes, and of each of `fine`.
    pub sides: Vec<Sides>,
    /// Each layer of the clothes, and then the suits among the skin; the points of the clothes come first.
    pub firm: Vec<Firm>,
    /// All faces of the clothes and of the suits.
    pub faces: shade::Faces,
    /// Buckles and the like, of the coarse meshes.
    pub hard: Hard,
    /// The points of pieces in another size.
    pub own: Vec<Own>,
    /// The garments that swing.
    pub sways: Vec<Sway>,
}

/// A point of a piece in another size: where the game has it as made and on which bones, which way it looks there, and where it
/// is as made in this size.
pub struct Own {
    pub v: usize,
    pub made: V3,
    pub hang: [(u16, f32); 8],
    pub to: V3,
    pub look: V3,
}

/// Buckles and the like, in the shape they were made in before some points got another size.
pub fn hard_of(own: &[Own], made: &[V3], tris: &[[u32; 3]], stays: impl Fn(usize) -> bool + Sync) -> Hard {
    let mut was = made.to_vec();
    own.iter().for_each(|o| if let Some(p) = was.get_mut(o.v) { *p = o.made });
    Hard::new(&was, tris, stays)
}

/// `made`: all points as made in this size.
pub fn looks_of(own: &mut [Own], made: &[V3], tris: &[[u32; 3]]) {
    if own.is_empty() {
        return;
    }
    let mut was = made.to_vec();
    own.iter().for_each(|o| was[o.v] = o.made);
    let faces = shade::Faces::new(&was, tris);
    own.iter_mut().for_each(|o| o.look = faces.made[o.v]);
}

/// The near mesh of such a garment. The one worked with is too coarse to tell it where to go between the breasts: what is
/// straight in one would be bumpy in the other. Its points come after all others.
pub struct Fine {
    pub(crate) made: Vec<V3>,
    hang: Hang,
    firm: Firm,
    /// The points of the garment each one follows otherwise.
    of: Vec<([u32; 3], [f32; 3])>,
    tent: Option<Tent>,
    open: Option<Open>,
    /// Of a tight one: keeps it over the skin, whose points come before its own there.
    cups: Option<Cups>,
    /// The same of any other, which it does not keep over the skin by itself.
    guard: Option<Cups>,
    /// More than so many cm2 torn or folded over are too much.
    most: f32,
    iron: Iron,
    lining: Lining,
    even: Even,
    straps: Straps,
    cords: (Cords, Option<usize>),
    faces: shade::Faces,
    own: Vec<Own>,
    hard: Hard,
    hug: crate::hug::Hug,
    /// Places along its straps ([`crate::atop`]).
    straps_at: Vec<(u32, u32, f32)>,
}

impl Fine {
    /// The first point of the garment it follows.
    pub fn first(&self) -> u32 {
        self.of.first().map_or(u32::MAX, |o| o.0[0])
    }

    /// Its points as made, the faces of its outside, and what each point follows.
    pub fn sheet(&self) -> (&[V3], &[[u32; 3]], &[([u32; 3], [f32; 3])]) {
        (&self.made, &self.firm.tris, &self.of)
    }

    fn laid(&self, v: usize, on: &[Rule]) -> Laid {
        let wide = self.tent.as_ref().is_none_or(|t| !t.is_laid(v, on)) && self.open.as_ref().is_some_and(|o| o.on_top);
        if self.is_laid(v, on) && !wide { Laid::Even } else if self.is_laid(v, on) { Laid::Wide } else { Laid::No }
    }

    fn is_laid(&self, v: usize, on: &[Rule]) -> bool {
        self.tent.as_ref().is_some_and(|t| t.is_laid(v, on)) || self.open.as_ref().is_some_and(|o| hangs_open(o, on) && o.is_laid(v)) || self.cords.0.has(v)
    }

    pub fn with_cords(mut self, cords: Cords, piece: Option<usize>) -> Fine {
        self.cords = (cords, piece);
        self
    }

    pub fn with_hug(mut self, hug: crate::hug::Hug) -> Fine {
        self.hug = hug;
        self
    }

    pub fn with_open(mut self, open: Option<Open>) -> Fine {
        self.open = open;
        self
    }

    pub fn new(made: Vec<V3>, tris: &[[u32; 3]], skin: &Body, stays: Vec<bool>, hang: Hang, of: Vec<([u32; 3], [f32; 3])>, tent: Option<Tent>, cups: Option<Cups>, guard: Option<Cups>) -> Fine {
        let lining = Lining::new(&made, tris, skin, |v| stays.get(v).copied().unwrap_or(false));
        let even = Even::new(&made, tris, |v| stays.get(v).copied().unwrap_or(false));
        let straps = Straps::new(&made, tris, |v| stays.get(v).copied().unwrap_or(false));
        let area: f32 = tris.iter().map(|t| { let [a, b, c] = t.map(|v| made[v as usize]); (b - a).cross(c - a).norm() * 0.5e4 }).sum();
        Fine { straps_at: crate::atop::along(&made, tris), cords: Default::default(), open: None, most: SPOILT.max(SHARE * area), straps, even, iron: Iron::new(&made, tris, Some(skin)), firm: Firm::new(&made, tris, skin, stays).hide(lining.points()), lining, faces: shade::Faces::new(&made, tris), made, hang, of, tent, cups, guard, hard: Default::default(), own: Vec::new(), hug: Default::default() }
    }

    pub fn with_own(mut self, mut own: Vec<Own>, tris: &[[u32; 3]]) -> Fine {
        looks_of(&mut own, &self.made, tris);
        self.hard = hard_of(&own, &self.made, tris, |v| self.firm.stays(v));
        self.own = own;
        self
    }
}

/// Whether a string is ours to pull: not where the whole garment is laid straight across.
fn hangs_free(piece: Option<usize>, on: &[Rule]) -> bool {
    piece.and_then(|p| on.get(p)).is_none_or(|r| !r.straight)
}

/// Unless the user wants it closed.
fn hangs_open(open: &Open, on: &[Rule]) -> bool {
    on.get(open.piece).is_none_or(|r| !r.straight)
}

/// An answer, and what holds in it.
#[derive(Clone, Default)]
pub struct Held {
    pub moved: Vec<V3>,
    /// By layer; the skin's points come after those of the clothes.
    holds: Vec<Vec<Hold>>,
}

/// Each garment by itself, to look for what lies under or over a point.
pub struct Sheets(Vec<(Body, Vec<u32>)>);

impl Sheets {
    pub fn new(cloth: &Cloth, x: &[V3]) -> Sheets {
        let layers = cloth.layer.iter().copied().max().map_or(0, |l| l as usize + 1);
        Sheets((0..layers).map(|l| {
            let tris: Vec<[u32; 3]> = cloth.mesh.tris.iter().zip(&cloth.flip).filter(|t| cloth.layer[t.0[0] as usize] as usize == l)
                .map(|(t, f)| if *f < 0.0 { [t[0], t[2], t[1]] } else { *t }).collect();
            let points = (0..x.len() as u32).filter(|&v| cloth.layer[v as usize] as usize == l && cloth.body_r[v as usize] > 0.0 && !cloth.mesh.v_tris.get(v as usize).is_empty()).collect();
            (Body::new(x.len(), &tris, x), points)
        }).collect())
    }

    /// What holds in the clothes at `free` over `skin` and between them, and then where they were brought `lift` forward to `x`.
    fn holds(&mut self, free: &[V3], x: &[V3], lift: &[V3], skin: &Body, anew: Option<&(dyn Fn(usize) -> bool + Sync)>) -> Vec<Vec<Hold>> {
        let mut all = self.between(free, Some(skin), &[]);
        // Where an open front is laid anew it lies over other skin than before.
        if let Some(anew) = anew {
            let is = |h: &Hold| h.up.0.iter().zip(h.up.1).chain(h.low.0.iter().zip(h.low.1)).any(|(v, w)| w > 0.0 && anew(*v as usize));
            all.iter_mut().for_each(|a| a.retain(|h| !is(h)));
            all.iter_mut().zip(self.between(x, Some(skin), &[])).for_each(|(a, b)| a.extend(b.into_iter().filter(is)));
        }
        if self.0.len() > 1 && lift.iter().any(|l| l.norm() > CAME) {
            all.iter_mut().zip(self.between(x, None, lift)).for_each(|(a, b)| a.extend(b));
        }
        all
    }

    /// With `lift` only what lies over cloth that came forward.
    fn between(&mut self, x: &[V3], skin: Option<&Body>, lift: &[V3]) -> Vec<Vec<Hold>> {
        self.0.par_iter_mut().for_each(|s| s.0.set(x));
        let from = x.len() as u32;
        (0..self.0.len()).map(|l| {
            let (up, mine) = &self.0[l];
            let mut all: Vec<Hold> = Vec::new();
            let mut under: Vec<(&Body, u32)> = skin.into_iter().map(|s| (s, from)).collect();
            under.extend(self.0[..l].iter().map(|s| (&s.0, 0)));
            for (low, by) in under {
                // Points over faces.
                all.par_extend(mine.par_iter().with_min_len(64).filter_map(|&v| {
                    let (t, w) = low.on(x[v as usize], NEAR)?;
                    hold(x, up.vert_n[v as usize], ([v; 3], [1.0, 0.0, 0.0]), low, (t, w), by, lift)
                }));
            }
            // The middle of a wide face sinks into round skin while its corners are clear of it.
            if let Some(skin) = skin {
                all.par_extend(up.mesh.tris.par_iter().with_min_len(64).filter(|t| t.iter().all(|v| self.0[l].1.binary_search(v).is_ok())).filter_map(|t| {
                    let to = (*t, [1.0 / 3.0; 3]);
                    let (low, w) = skin.on(at(x, to), NEAR)?;
                    let n = up.vert_n[t[0] as usize] + up.vert_n[t[1] as usize] + up.vert_n[t[2] as usize];
                    hold(x, n.normalized(), to, skin, (low, w), from, lift).map(|h| Hold { gap: h.gap.max(CLEAR), ..h })
                }));
            }
            // Faces over points of the garments below.
            for (low, points) in &self.0[..l] {
                all.par_extend(points.par_iter().with_min_len(64).filter(|v| lift.get(**v as usize).is_none_or(|l| l.norm() > CAME)).filter_map(|&v| {
                    let (t, w) = up.on(x[v as usize], NEAR)?;
                    let n = (up.vert_n[t[0] as usize] * w[0] + up.vert_n[t[1] as usize] * w[1] + up.vert_n[t[2] as usize] * w[2]).normalized();
                    hold(x, n, (t, w), low, corner(low, v)?, 0, lift)
                }));
            }
            all
        }).collect()
    }
}

/// A point as a place on one of its faces.
fn corner(b: &Body, v: u32) -> Option<([u32; 3], [f32; 3])> {
    let c = b.mesh.tris[*b.mesh.v_tris.get(v as usize).first()? as usize];
    Some((c, c.map(|w| (w == v) as u8 as f32)))
}

fn on_bones(m: &[Aff], hang: &[(u16, f32); 8]) -> Aff {
    let mut a = Aff::ZERO;
    hang.iter().filter(|h| h.1 > 0.0).for_each(|&(b, w)| a.add(&m[b as usize], w));
    a
}

fn at(x: &[V3], (t, w): ([u32; 3], [f32; 3])) -> V3 {
    x[t[0] as usize] * w[0] + x[t[1] as usize] * w[1] + x[t[2] as usize] * w[2]
}

fn hold(x: &[V3], n: V3, up: ([u32; 3], [f32; 3]), low: &Body, (t, w): ([u32; 3], [f32; 3]), by: u32, lift: &[V3]) -> Option<Hold> {
    let [a, b, c] = t.map(|v| low.pos[v as usize]);
    let out = (b - a).cross(c - a).normalized();
    let gap = (at(x, up) - at(&low.pos, (t, w))).dot(out);
    // Cloth below that came forward may be in front of this one by as much: it has to give way.
    let mut gap = gap;
    if !lift.is_empty() {
        let came = t.iter().zip(w).map(|(v, w)| lift[*v as usize].norm() * w).sum::<f32>();
        if came < CAME || gap < -0.005 - came {
            return None;
        }
        gap = gap.max(ROOM);
    }
    // Sheets that look another way are other parts of the body.
    (n.dot(out) > 0.4 && gap > -0.005).then(|| Hold { up, low: (t.map(|v| v + by), w), gap: gap.min(KEEP), was: [0.0; 2] })
}

/// Moves what is less far off the layer below than it held, or than `most`, out again.
fn push(holds: &[Hold], shares: &[f32], most: f32, x: &mut [V3]) {
    for (h, share) in holds.iter().zip(shares).filter(|h| *h.1 > 0.0) {
        let [a, b, c] = h.low.0.map(|v| x[v as usize]);
        let n = (b - a).cross(c - a).normalized();
        let need = (h.gap.min(most) - (at(x, h.up) - at(x, h.low)).dot(n)).min(MOST) * share;
        if need > 0.0 {
            let all: f32 = h.up.1.iter().map(|w| w * w).sum();
            for (v, w) in h.up.0.into_iter().zip(h.up.1).filter(|h| h.1 > 0.0) {
                x[v as usize] += n * (need * w / all);
            }
        }
    }
}

/// Takes answers along from frame to frame. The solver's next answer is never quite the last one: the clothes go over to it
/// little by little, or they would tremble with every update.
#[derive(Default)]
pub struct Rider {
    last: Option<Arc<Held>>,
    /// What was shown last, as made: her own movement is not in it, so going after it slowly does not leave it behind her.
    calm: Vec<V3>,
    /// What is left of the way from the shape shown before the last change of answers.
    fade: Vec<V3>,
    /// How far each point comes forward between the breasts, see `tent`.
    lift: Vec<V3>,
    /// What of that is because an open edge goes down to the skin.
    pull: Vec<V3>,
    /// How far each point comes forward for each near mesh with points of its own, and where that is on the way to.
    fine: Vec<[Vec<V3>; 7]>,
    /// How far cloth draws its points along where it would tear, of the coarse meshes and of each near one.
    drawn: (Drawn, Vec<Drawn>),
    frame: usize,
    /// By garment, first the coarse meshes and then the near ones.
    good: Vec<Trust>,
    /// Which garments run straight across, and the seconds until the user's choice is looked at again.
    on: Vec<Rule>,
    ask: f32,
    look: bool,
    /// How far tight tops and the near meshes of such are brought out of the skin, as made.
    dress: Eased,
    close: Vec<[Eased; 3]>,
    /// Where `lift` and `pull` are on the way to.
    to: (Vec<V3>, Vec<V3>),
    /// The bones of the last pose, and how the cloth around each point of the answer is turned against how the game has it.
    turned: (Vec<Aff>, Vec<V3>),
    /// And how each point of the clothes stood in it.
    hung: Vec<Aff>,
    /// The last pose.
    pose: Vec<Trs>,
    /// How fast she falls, m/s: to be told before each `ride`.
    pub fall: f32,
    /// How she goes through the world: to be told as well.
    pub goes: crate::world::Goes,
    /// How often everything began anew because the pose was all another.
    pub cuts: usize,
    /// So many more poses after a cut every mesh gets its points, also the ones for far away.
    since: usize,
    /// By garment that swings.
    swings: Vec<Swing>,
    /// The untied top on its way down.
    falling: Option<crate::drop::Fall>,
}

/// How much of the ways of a garment's points is taken: all, but none while they spoil it.
#[derive(Clone, Copy)]
struct Trust {
    share: f32,
    bad: bool,
    /// How often in a row it looked otherwise than `bad` says.
    looks: u32,
}

impl Trust {
    /// One bad moment, as in a leap, is no reason. Before anything was shown it is.
    fn look(&mut self, spoilt: bool, first: bool) {
        self.looks = if spoilt == self.bad { 0 } else { self.looks + 1 };
        if self.looks >= LOOKS || first && spoilt {
            (self.bad, self.looks) = (spoilt, 0);
            if first { self.share = 0.0 }
        }
    }

    fn go(&mut self, share: f32) {
        let to = if self.bad { 0.0 } else { 1.0 };
        self.share += (to - self.share) * share;
        if (to - self.share).abs() < 0.01 { self.share = to }
    }
}

/// Something worked out only in every other frame: where it is, and where it is on the way to. A point that finds itself over
/// another place of the skin would jump otherwise.
#[derive(Default)]
struct Eased {
    now: Vec<V3>,
    to: Vec<V3>,
}

impl Eased {
    fn take(&mut self, anew: bool, dt: f32, work: impl FnOnce() -> Vec<V3>) -> Vec<V3> {
        if anew || self.to.is_empty() { self.to = work() }
        go_over(&mut self.now, &self.to, 1.0 - (-dt / CLOSE).exp());
        self.now.clone()
    }
}

/// How far the cloth around it draws each point where a garment would tear, and what that is on the way to.
#[derive(Default)]
struct Drawn {
    now: Vec<V3>,
    to: Vec<V3>,
    /// Of the near mesh, how far its linings go back, and what that is on the way to.
    room: [Vec<f32>; 2],
}

/// When what draws the cloth together is worked out anew. It is the dearest part, and as folds come and go it changes from one
/// frame to the next: so it is gone over to little by little, and of the garments every `TURNS`th has its turn in a frame.
#[derive(Clone, Copy)]
struct Turn {
    frame: usize,
    share: f32,
}

impl Turn {
    const ALL: Turn = Turn { frame: usize::MAX, share: 1.0 };

    fn draw(self, i: usize, firm: &Firm, own: &[V3], x: &mut [V3], laid: impl Fn(usize) -> Laid + Sync, drawn: &mut Drawn) {
        drawn.now.resize(x.len(), V3::ZERO);
        drawn.to.resize(x.len(), V3::ZERO);
        if self.share > 0.0 {
            if self.frame == usize::MAX || (self.frame + i) % TURNS == 0 {
                let mut to = x.to_vec();
                firm.keep(own, &mut to, laid);
                firm.points().for_each(|v| drawn.to[v] = to[v] - x[v]);
            }
            firm.points().for_each(|v| drawn.now[v] = drawn.now[v] + (drawn.to[v] - drawn.now[v]) * self.share);
        }
        firm.points().for_each(|v| x[v] = x[v] + drawn.now[v]);
        firm.leave(own, x);
    }
}

/// How far the faces around each point are turned against where the bones alone (`a`) would have them look. `own`: points in
/// another size, for which the game's own bones count, and what those say.
fn turn_all<'a>(game: &[V3], a: impl Iterator<Item = &'a Aff> + Clone, by: &[V3], faces: &shade::Faces, own: (&[Own], &[Aff])) -> Vec<V3> {
    let x: Vec<V3> = game.iter().zip(a.clone()).zip(by).map(|((o, a), by)| if *by == V3::ZERO { *o } else { *o + a.way(*by) }).collect();
    let ways = faces.ways(&x);
    let turn = |a: &Aff, was: V3, is: V3| if was == V3::ZERO || is == V3::ZERO { V3::ZERO } else { shade::between(shade::across(a, was), is) };
    let mut out: Vec<V3> = a.zip(&faces.made).zip(&ways).map(|((a, was), is)| turn(a, *was, *is)).collect();
    own.0.iter().zip(own.1).for_each(|(o, a)| out[o.v] = turn(a, o.look, ways[o.v]));
    out
}

/// The ways of points in another size, from the size's own to those from where the game has them.
fn home<'a>(m: &[Aff], own: &[Own], a: impl Fn(usize) -> &'a Aff, out: &mut [V3]) {
    let b = bend(m, &own.iter().map(|o| o.hang).collect::<Hang>());
    own.iter().zip(&b).for_each(|(o, b)| {
        let x = a(o.v).point(o.to + out[o.v]);
        out[o.v] = b.undo_way(x - b.point(o.made)).filter(|d| d.is_finite() && d.norm() < HOME).unwrap_or(o.to - o.made);
    });
}

fn go_over(from: &mut Vec<V3>, to: &[V3], share: f32) {
    if from.len() == to.len() { from.iter_mut().zip(to).for_each(|(l, n)| *l = *l + (*n - *l) * share) } else { *from = to.to_vec() }
}

/// Takes `out` only part of the way from what was shown last, and keeps it. All of the way for the first frame and after a
/// change of clothes.
fn calm(shown: &mut Vec<V3>, out: &mut [V3], dt: f32) {
    go_over(shown, out, if dt > 0.0 { 1.0 - (-dt / CALM).exp() } else { 1.0 });
    out.copy_from_slice(shown);
}

impl Rider {
    /// `dt`: seconds since the last frame.
    pub fn ride(&mut self, rig: &Rig, held: &Arc<Held>, pose: &[Trs], press: &Press, dt: f32) -> Vec<V3> {
        if self.last.is_some() && crate::foresee::cut(&self.pose, pose) {
            // What was on its way in the old pose has no meaning in this one. The swing sees to that by itself, point by point: a foot
            // in a run is fast enough to look like a cut, and that is no reason for a skirt to stop.
            *self = Rider { frame: self.frame, good: std::mem::take(&mut self.good), on: std::mem::take(&mut self.on), ask: self.ask, look: self.look, since: SINCE, fall: self.fall, cuts: self.cuts + 1, goes: self.goes, swings: std::mem::take(&mut self.swings), falling: std::mem::take(&mut self.falling), ..Rider::default() };
        }
        self.pose.clear();
        self.pose.extend_from_slice(pose);
        self.since = self.since.saturating_sub(1);
        self.ask -= dt;
        if self.ask <= 0.0 || self.on.len() != rig.pieces.len() {
            (self.on, self.ask, self.look) = (rig.straight(), ASK, true);
        }
        let share = 1.0 - (-dt / RISE).exp();
        self.frame = (self.frame + 1) % (TURNS * EDGES);
        let slow = dt > FAST || self.last.is_none();
        let (coarse, near) = (slow || self.frame % 2 == 0, slow || self.frame % 2 == 1);
        let turn = if self.last.is_none() { Turn::ALL } else { Turn { frame: self.frame, share } };
        let stand = rig.stand_with(pose, press, |s| self.dress.take(coarse, dt, || rig.dress(s)));
        if coarse {
            // The garments lie anew where the edges are looked for less often.
            let edges = self.last.is_none() || self.frame % if slow { EDGES / 2 } else { EDGES } == 0;
            let (lift, pull) = rig.lift(held, &stand, &self.on, if edges { None } else { Some(&self.to.1) });
            self.to = (lift, pull);
        }
        go_over(&mut self.lift, &self.to.0, share);
        go_over(&mut self.pull, &self.to.1, share);
        let mut out = rig.ride(held, &stand, &self.lift, &self.on, turn, &mut self.drawn.0);
        let keep = (-dt / FADE).exp();
        self.fade.par_iter_mut().with_min_len(1024).for_each(|f| *f = *f * keep);
        match &self.last {
            Some(old) if Arc::ptr_eq(old, held) => {}
            Some(old) => {
                let before = rig.ride(old, &stand, &self.lift, &self.on, Turn { share: 0.0, ..turn }, &mut self.drawn.0);
                self.fade.par_iter_mut().zip(&before).zip(&out).with_min_len(1024).for_each(|((f, b), o)| *f = *f + *b - *o);
            }
            None => self.fade = vec![V3::ZERO; out.len()],
        }
        self.last = Some(held.clone());
        out.par_iter_mut().zip(&self.fade).with_min_len(1024).for_each(|(o, f)| *o = *o + *f);
        rig.near(&stand, &self.on, (share, turn), (&self.lift, &self.pull), (near, dt, &mut self.fine, &mut self.close), &mut self.drawn.1, &mut out);
        let look = std::mem::take(&mut self.look);
        rig.spare(&stand, &self.on, look, dt, &mut self.good, &mut out);
        // Not to be judged by that: cloth between an arm and her side is squeezed.
        rig.aside(&stand, &mut out);
        calm(&mut self.calm, &mut out, dt);
        rig.sway(&stand, held, (dt, self.fall, self.goes), &mut self.swings, &mut out);
        rig.untied(&stand, &mut self.falling, (dt, self.goes), &mut out);
        let turns = rig.turns(&stand, &out);
        rig.home(&stand, &mut out);
        self.turned = (stand.m, turns);
        self.hung = stand.hang;
        out
    }

    /// How far up a skirt is, 0 to 1, and how upright her hips are.
    pub fn up(&self) -> (f32, f32) {
        self.swings.iter().map(Swing::up).fold((0.0, 0.0), |a, b| if b.0 > a.0 || a.1 == 0.0 { b } else { a })
    }

    /// Whether the camera cut a moment ago.
    pub fn is_new(&self) -> bool {
        self.since > 0
    }

    /// What `Target::look` needs, for the last answer.
    /// How the bones and the points of the clothes stood.
    pub fn stood(&self) -> (&[Aff], &[Aff]) {
        (&self.turned.0, &self.hung)
    }

    pub fn turned(&self) -> (&[Aff], &[V3]) {
        (&self.turned.0, &self.turned.1)
    }
}

/// How much the front of the clothes trembles: how far its points are, in each frame, from the smooth way through the two
/// frames before and the two after. As if all of it hung on the ribcage, as its bones have it, and as sent.
#[derive(Default)]
pub struct Trembling {
    seen: VecDeque<[Vec<V3>; 3]>,
}

impl Trembling {
    /// In mm, of the worst tenth of the points. `None`: too few frames yet, or nothing worn there.
    pub fn look(&mut self, rig: &Rig, moved: &[V3], pose: &[Trs]) -> Option<[f32; 3]> {
        let points: Vec<usize> = (0..rig.made.len()).filter(|&v| { let p = rig.made[v]; p.y < -0.06 && p.x.abs() < 0.2 && (0.12..0.36).contains(&p.z) }).step_by(WATCHED).collect();
        let m = rig.mats(pose);
        let own = |v: usize| rig.own.binary_search_by_key(&v, |o| o.v).ok().map_or((rig.made[v], rig.hang[v]), |i| (rig.own[i].made, rig.own[i].hang));
        let hang = bend(&m, &points.iter().map(|&v| own(v).1).collect::<Hang>());
        let all = |f: &dyn Fn(usize, &Aff) -> V3| points.iter().zip(&hang).map(|(&v, a)| f(v, a)).collect();
        self.seen.push_front([
            all(&|v, a| rig.chest.map_or(a, |c| &m[c]).point(own(v).0)),
            all(&|v, a| a.point(own(v).0)),
            all(&|v, a| a.point(own(v).0 + moved[v])),
        ]);
        self.seen.truncate(5);
        if self.seen.len() < 5 || points.is_empty() {
            return None;
        }
        Some([0, 1, 2].map(|k| {
            let x = |i: usize| &self.seen[i][k];
            let mut off: Vec<f32> = (0..points.len()).map(|v| (x(2)[v] - ((x(1)[v] + x(3)[v]) * 4.0 - x(0)[v] - x(4)[v]) * (1.0 / 6.0)).norm() * 1e3).collect();
            off.sort_by(f32::total_cmp);
            off[off.len() * 9 / 10]
        }))
    }
}

/// What half of these frames stay under, and what nine of ten do: each for the ribcage, the bones, and as sent.
pub fn typical(frames: &[[f32; 3]]) -> [[f32; 3]; 2] {
    [5, 9].map(|q| [0, 1, 2].map(|k| {
        let mut all: Vec<f32> = frames.iter().map(|f| f[k]).collect();
        all.sort_by(f32::total_cmp);
        all.get(all.len() * q / 10).copied().unwrap_or(0.0)
    }))
}

/// What one pose makes of the points as made, for all that is asked about it.
pub struct Stand {
    m: Vec<Aff>,
    hang: Vec<Aff>,
    skin: Vec<Aff>,
    /// The skin, and then with the tight tops on it where they are to be.
    bare: Vec<V3>,
    dressed: Vec<V3>,
    /// All points where the game has them.
    game: Vec<V3>,
    /// How far the skin is pressed. Empty: it is not.
    pressed: Vec<f32>,
}

impl Rig {
    /// How much of its turn a mesh that follows point `v` is to take, when a skirt is this far up.
    pub fn turned_over(&self, v: Option<usize>, up: f32) -> f32 {
        if up > 0.0 && v.is_some_and(|v| self.sways.iter().any(|s| s.lifts_at(v))) { (up * 8.0).min(1.0) } else { 0.0 }
    }

    pub fn stand(&self, pose: &[Trs], press: &Press) -> Stand {
        self.stand_with(pose, press, |s| self.dress(s))
    }

    /// How far the tight tops go, as made, to lie on the skin.
    fn dress(&self, s: &Stand) -> Vec<V3> {
        if self.cups.is_empty() {
            return Vec::new();
        }
        let mut dressed = s.bare.clone();
        self.cups.iter().for_each(|c| c.keep(&mut dressed));
        self.undo(&s.skin, &s.bare, &dressed)
    }

    /// The ways from `own` to `x`, as made.
    fn undo(&self, a: &[Aff], own: &[V3], x: &[V3]) -> Vec<V3> {
        x.iter().zip(own).zip(a).map(|((x, own), a)| if x == own { V3::ZERO } else { a.undo_way(*x - *own).filter(|d| d.is_finite() && d.norm() < FAR).unwrap_or(V3::ZERO) }).collect()
    }

    fn stand_with(&self, pose: &[Trs], press: &Press, dress: impl FnOnce(&Stand) -> Vec<V3>) -> Stand {
        let m = self.mats(pose);
        let (hang, skin) = (bend(&m, &self.hang), bend(&m, &self.skin_hang));
        let as_made = self.skin(press);
        let pressed = if let Cow::Owned(p) = &as_made { p.iter().zip(&self.skin_made).map(|(a, b)| (*a - *b).norm()).collect() } else { Vec::new() };
        let bare = place(&skin, &as_made);
        let game = place(&hang, &self.made).into_iter().chain(bare.iter().copied()).collect();
        let mut s = Stand { m, hang, skin, dressed: bare.clone(), bare, game, pressed };
        let by = dress(&s);
        s.dressed.iter_mut().zip(&by).zip(&s.skin).filter(|x| *x.0.1 != V3::ZERO).for_each(|((x, by), a)| *x += a.way(*by));
        s
    }

    /// An untied top leaves her, over whatever was worked out for it.
    fn untied(&self, s: &Stand, falling: &mut Option<crate::drop::Fall>, (dt, goes): (f32, crate::world::Goes), out: &mut [V3]) {
        use std::sync::atomic::Ordering::Relaxed;
        let Some(untie) = self.untie.as_ref().filter(|_| crate::drop::WANT.load(Relaxed)) else { *falling = None; return };
        let n = self.made.len();
        let coarse = |v: usize| if v < n { (&s.hang[v], self.made[v]) } else { (&s.skin[v - n], self.skin_made[v - n]) };
        let starts: Vec<usize> = self.fine.iter().scan(n + self.skin_made.len(), |at, f| { let was = *at; *at += f.made.len(); Some(was) }).collect();
        let bent: Vec<Vec<Aff>> = untie.near.iter().map(|&i| bend(&s.m, &self.fine[i].hang)).collect();
        match falling {
            Some(fall) => fall.step(untie, dt, goes),
            None => {
                let posed = untie.points.iter().map(|&v| { let (a, made) = coarse(v as usize); a.point(made + out[v as usize]) }).collect();
                let near = untie.near.iter().zip(&bent).map(|(&i, a)| {
                    let f = &self.fine[i];
                    let posed = f.made.iter().zip(a).zip(&out[starts[i]..]).map(|((made, a), d)| a.point(*made + *d)).collect();
                    (posed, f.made.iter().map(|p| untie.laid_near(*p)).collect())
                }).collect();
                let floor = v3(0.0, 0.0, -(crate::drop::DOWN.load(Relaxed) as f32) / 1000.0);
                *falling = Some(crate::drop::Fall::new(untie, posed, near, floor));
            }
        }
        let Some(fall) = falling else { return };
        let to = |a: &Aff, made: V3, q: V3| a.undo_way(q - a.point(made));
        for (&v, q) in untie.points.iter().zip(fall.points()) {
            let (a, made) = coarse(v as usize);
            out[v as usize] = to(a, made, q).unwrap_or(out[v as usize]);
        }
        let number: std::collections::HashMap<u32, usize> = untie.points.iter().enumerate().map(|(i, &v)| (v, i)).collect();
        for (k, (&i, a)) in untie.near.iter().zip(&bent).enumerate() {
            let f = &self.fine[i];
            let of = f.of.iter().map(|(v, by)| (v.map(|v| number.get(&v).copied().unwrap_or(0)), *by));
            for (((q, made), a), d) in fall.near(k, of).into_iter().zip(&f.made).zip(a).zip(&mut out[starts[i]..]) {
                *d = to(a, *made, q).unwrap_or(*d);
            }
        }
    }

    /// Lets go what hangs free, last of all: whatever is worked out before would hold it where it was.
    fn sway(&self, s: &Stand, held: &Held, (dt, fall, goes): (f32, f32, crate::world::Goes), swings: &mut Vec<Swing>, out: &mut [V3]) {
        if self.sways.is_empty() && self.slides.is_empty() {
            self.lower(s, out);
            return
        }
        swings.resize_with(self.sways.len() + self.slides.len(), Swing::default);
        let mut by = vec![V3::ZERO; self.made.len() + self.skin_made.len()];
        self.sways.iter().zip(swings.iter_mut()).for_each(|(w, x)| x.go(w, &s.hang, &s.game, &held.moved, dt, goes, &mut by));
        out.iter_mut().zip(&by).for_each(|(o, b)| *o = *o + *b);
        let n = by.len();
        let mut from = n;
        for f in &self.fine {
            f.of.iter().zip(&mut out[from..]).for_each(|(v, o)| *o = *o + at(&by, *v));
            from += f.made.len();
        }
        // Going up comes before what keeps it off her: it leaves her thighs only little by little.
        let (coarse, near) = out.split_at_mut(n);
        for (w, x) in self.sways.iter().zip(swings.iter_mut()) {
            let mut rest = &mut *near;
            let near = self.fine.iter().map(|f| {
                let (mine, more) = std::mem::take(&mut rest).split_at_mut(f.made.len());
                rest = more;
                (f.made.as_slice(), f.of.first().map_or(usize::MAX, |o| o.0[0] as usize), Box::new(|v: usize| on_bones(&s.m, &f.hang[v])) as Box<dyn Fn(usize) -> Aff + Sync>, mine)
            });
            w.lift(x, fall, dt, &self.made, &s.hang, &s.skin, coarse, near);
        }
        // Shorts that are part of her skin go down the same way.
        for ((r, slide), x) in self.slides.iter().zip(swings.iter_mut().skip(self.sways.len())) {
            let u = x.slides(r.len(), dt);
            if u <= 0.0 { continue }
            let first = self.made.len() + r.start;
            slide.set(u, &s.skin, &self.skin_made[r.clone()], |v| s.skin[r.start + v], &mut coarse[first..first + r.len()]);
            let mut rest = &mut *near;
            for f in &self.fine {
                let (mine, more) = std::mem::take(&mut rest).split_at_mut(f.made.len());
                rest = more;
                if f.of.first().is_some_and(|o| (first..first + r.len()).contains(&(o.0[0] as usize))) { slide.set(u, &s.skin, &f.made, |v| on_bones(&s.m, &f.hang[v]), mine) }
            }
        }
        let mut by = vec![V3::ZERO; n];
        let hers: Vec<Option<Body>> = self.sways.iter().map(|w| w.clear(&s.hang, &s.bare, |v| self.made[v] + coarse[v], &mut by)).collect();
        coarse.iter_mut().zip(&by).for_each(|(o, b)| *o = *o + *b);
        let mut rest = near;
        for (i, f) in self.fine.iter().enumerate() {
            let (mine, more) = rest.split_at_mut(f.made.len());
            rest = more;
            f.of.iter().zip(&mut *mine).for_each(|(v, o)| *o = *o + at(&by, *v));
            for (w, body) in self.sways.iter().zip(&hers) {
                if let Some(body) = body { w.clear_near(i, body, |v| on_bones(&s.m, &f.hang[v]), &f.made, mine) }
            }
        }
        // Cloth that is simulated goes last: it starts from where all before has it at the top. The meshes seen from close by
        // lie on the same sheet, each point of theirs for itself.
        for (w, x) in self.sways.iter().zip(swings.iter_mut()) {
            if let Some(skirt) = &w.skirt {
                // While it is taken off it slides, and hangs from nothing.
                if x.slid() > 0.0 { x.5 = Default::default(); continue }
                let mine_in_order: Vec<usize> = skirt.points().collect();
                let mine: std::collections::HashSet<usize> = mine_in_order.iter().copied().collect();
                let mut from = n;
                let near: Vec<(usize, usize)> = self.fine.iter().enumerate().filter_map(|(i, f)| {
                    let at = from;
                    from += f.made.len();
                    f.of.first().is_some_and(|o| mine.contains(&(o.0[0] as usize))).then_some((i, at))
                }).collect();
                let meshes: Vec<&[V3]> = near.iter().map(|&(i, _)| self.fine[i].made.as_slice()).collect();
                let legs = w.body.iter().filter_map(|v| s.bare.get(*v as usize).copied());
                let fitted: Vec<Vec<V3>> = near.iter().map(|&(i, at)| { let f = &self.fine[i]; (0..f.made.len()).map(|v| on_bones(&s.m, &f.hang[v]).point(f.made[v] + out[at + v])).collect() }).collect();
                let lies = skirt.go(&mut x.5, |v| s.hang[v].point(self.made[v] + out[v]), &meshes, &fitted, legs, dt, goes, fall);
                for (k, lie) in lies.into_iter().enumerate() {
                    for (v, to) in lie.into_iter().enumerate() {
                        if k == 0 {
                            let v = mine_in_order[v];
                            if let Some(d) = crate::cloth::back(&s.hang[v], self.made[v], to) { out[v] = d }
                        } else {
                            let (i, at) = near[k - 1];
                            let f = &self.fine[i];
                            if let Some(d) = crate::cloth::back(&on_bones(&s.m, &f.hang[v]), f.made[v], to) { out[at + v] = d }
                        }
                    }
                }
                continue
            }
            let Some(cloth) = &w.cloth else { continue };
            let mine_in_order: Vec<usize> = cloth.points().collect();
            let mine: std::collections::HashSet<usize> = mine_in_order.iter().copied().collect();
            let mut from = n;
            let near: Vec<(usize, usize)> = self.fine.iter().enumerate().filter_map(|(i, f)| {
                let at = from;
                from += f.made.len();
                f.of.first().is_some_and(|o| mine.contains(&(o.0[0] as usize))).then_some((i, at))
            }).collect();
            let meshes: Vec<&[V3]> = near.iter().map(|&(i, _)| self.fine[i].made.as_slice()).collect();
            let ways: Vec<Vec<V3>> = std::iter::once(mine_in_order.iter().map(|v| self.faces.made[*v]).collect()).chain(near.iter().map(|&(i, _)| self.fine[i].faces.made.clone())).collect();
            let lies = cloth.go(&mut x.4, |v| s.hang[v].point(self.made[v] + out[v]), &meshes, &ways, &s.bare, dt, (goes.w, goes.v * -0.6));
            for (k, lie) in lies.into_iter().enumerate() {
                for (v, to) in lie.into_iter().enumerate() {
                    if k == 0 {
                        let v = mine_in_order[v];
                        if let Some(d) = crate::cloth::back(&s.hang[v], self.made[v], to) { out[v] = d }
                    } else {
                        let (i, at) = near[k - 1];
                        let f = &self.fine[i];
                        if let Some(d) = crate::cloth::back(&on_bones(&s.m, &f.hang[v]), f.made[v], to) { out[at + v] = d }
                    }
                }
            }
        }
        self.lower(s, out);
    }

    /// A top that is pulled down lies where its way has it, whatever else was worked out for it.
    fn lower(&self, s: &Stand, out: &mut [V3]) {
        let amount = crate::lower::amount();
        if amount == 0.0 { return }
        let (u, n) = (crate::slide::unsmooth(amount), self.made.len());
        // A top on the move wraps her as she is (its shape follows her breasts, not they it); hanging, it is as its way has it.
        let share = (amount / 0.05).min(1.0) * (1.0 - crate::slide::hung(u));
        let body: Vec<V3> = if share > 0.0 {
            self.skins.iter().flat_map(|k| k.1.iter()).filter(|v| !self.tops.iter().any(|t| t.0.contains(&(n + **v as usize))))
                .map(|v| {
                    // (Her breasts' shape is in where the skin is now, not in the mesh as made.)
                    let v = *v as usize;
                    let pressed = s.skin[v].undo_way(s.bare[v] - s.skin[v].point(self.skin_made[v])).filter(|d| d.is_finite() && d.norm() < FAR).unwrap_or(V3::ZERO);
                    self.skin_made[v] + pressed + out[n + v]
                }).collect()
        } else {
            Vec::new()
        };
        let round = |made: &[V3], o: &[V3]| (share > 0.0 && !made.is_empty()).then(|| {
            let z = made.iter().zip(o).map(|(p, o)| p.z + o.z);
            Round::new(&body, z.clone().fold(f32::MAX, f32::min), z.fold(f32::MIN, f32::max))
        });
        for (r, drawables, way) in &self.tops {
            if !crate::lower::takes(drawables) { continue }
            let (coarse, mut rest) = out.split_at_mut(n + self.skin_made.len());
            if r.start < n {
                way.set(u, &s.skin, &self.made[r.clone()], |v| s.hang[r.start + v], &mut coarse[r.clone()]);
                if let Some(round) = round(&self.made[r.clone()], &coarse[r.clone()]) { round.wrap(share, &self.made[r.clone()], &mut coarse[r.clone()]) }
            } else {
                let at = r.start - n;
                way.set(u, &s.skin, &self.skin_made[at..at + r.len()], |v| s.skin[at + v], &mut coarse[r.clone()]);
                if let Some(round) = round(&self.skin_made[at..at + r.len()], &coarse[r.clone()]) { round.wrap(share, &self.skin_made[at..at + r.len()], &mut coarse[r.clone()]) }
            }
            for f in &self.fine {
                let (mine, more) = std::mem::take(&mut rest).split_at_mut(f.made.len());
                rest = more;
                if f.of.first().is_some_and(|o| r.contains(&(o.0[0] as usize))) {
                    way.set(u, &s.skin, &f.made, |v| on_bones(&s.m, &f.hang[v]), mine);
                    if let Some(round) = round(&f.made, mine) { round.wrap(share, &f.made, mine) }
                }
            }
        }
    }

    /// The room the tops leave her skin, with all moved by `moved` and her bones as in `pose`: for [`crate::wall::Wall::say`].
    pub fn room(&self, pose: &[Trs], press: &Press, moved: &[V3]) -> Vec<[f32; 4]> {
        let (m, skin, n) = (self.mats(pose), self.skin(press), self.made.len());
        let k = n + skin.len();
        let placed = |v: usize| if v < n {
            on_bones(&m, &self.hang[v]).point(self.made[v] + moved[v])
        } else if v < k {
            on_bones(&m, &self.skin_hang[v - n]).point(skin[v - n] + moved[v])
        } else {
            let mut at = v - k;
            for f in &self.fine {
                if at < f.made.len() { return on_bones(&m, &f.hang[at]).point(f.made[at] + moved[v]) }
                at -= f.made.len();
            }
            V3::ZERO
        };
        // Only skin is sampled, so these are its ways and its points.
        self.wall.measure(&self.wall_made, placed, |v, way| on_bones(&m, &self.skin_hang[v - n]).way(way))
    }

    fn mats(&self, pose: &[Trs]) -> Vec<Aff> {
        pose.iter().zip(&self.bones).map(|(t, b)| t.matrix().after(&b.undo)).collect()
    }

    /// The skin as made, and as pressed. `None`: this press is about another mesh.
    fn pressed(&self, press: &Press) -> Option<Vec<V3>> {
        let (_, of) = self.skins.iter().find(|s| s.0 == press.points)?;
        let mut skin = self.skin_made.clone();
        for (v, by) in &press.by {
            // Points that meet in one place are moved alike, so any of them will do.
            let v = *of.get(*v as usize)? as usize;
            skin[v] = self.skin_made[v] + *by;
        }
        for (v, t, w) in &self.follow {
            let v = *v as usize;
            skin[v] = t.iter().zip(w).fold(skin[v], |a, (s, w)| a + (skin[*s as usize] - self.skin_made[*s as usize]) * *w);
        }
        Some(skin)
    }

    pub fn skin(&self, press: &Press) -> Cow<'_, [V3]> {
        self.pressed(press).map_or(Cow::Borrowed(&self.skin_made), Cow::Owned)
    }

    /// How many points of the skin are pressed and the farthest way, in mm, or that none of these meshes is.
    pub fn say(&self, press: &Press) -> Option<(usize, f32)> {
        self.pressed(press).map(|_| (press.by.len(), press.by.iter().map(|b| b.1.norm() * 1e3).fold(0.0, f32::max)))
    }

    fn laid(&self, v: usize, on: &[Rule]) -> Laid {
        let wide = self.tent.as_ref().is_none_or(|t| !t.is_laid(v, on)) && self.opens.iter().any(|o| o.on_top && o.is_laid(v));
        if self.is_laid(v, on) && !wide { Laid::Even } else if self.is_laid(v, on) { Laid::Wide } else { Laid::No }
    }

    fn is_laid(&self, v: usize, on: &[Rule]) -> bool {
        self.tent.as_ref().is_some_and(|t| t.is_laid(v, on)) || self.opens.iter().any(|o| hangs_open(o, on) && o.is_laid(v)) || self.cords.iter().any(|c| c.0.has(v))
    }

    /// Which garments run straight across the gap: by what the user chose, or else by their shape.
    pub fn straight(&self) -> Vec<Rule> {
        self.pieces.iter().map(|(d, across)| Rule { straight: crate::bridge::chosen(d).unwrap_or(*across), loose: crate::bridge::loose(d), drapes: crate::bridge::drapes(d), taut: crate::bridge::taut(d) }).collect()
    }

    /// How far each point of the clothes and then of the skin is to go in this pose, forward between the breasts and back at open
    /// edges, and the second alone, which may be known. Empty when nothing worn is like that.
    fn lift(&self, held: &Held, s: &Stand, on: &[Rule], known: Option<&Vec<V3>>) -> (Vec<V3>, Vec<V3>) {
        let n = self.made.len();
        let mut out = vec![V3::ZERO; if self.pieces.is_empty() && self.edges.is_empty() && self.opens.is_empty() { 0 } else { n + self.skin_made.len() }];
        let tent = self.tent.as_ref().filter(|_| on.iter().any(|r| *r != Rule::default()));
        if out.is_empty() || tent.is_none() && self.edges.is_empty() && self.opens.is_empty() {
            return (out, Vec::new());
        }
        let mut x: Vec<V3> = s.hang.iter().zip(&self.made).zip(&held.moved).map(|((a, p), by)| a.point(*p + *by)).collect();
        x.extend(&s.dressed);
        if let Some(tent) = tent { tent.lift(&s.m, on, |v| x[v], &mut out) }
        for open in self.opens.iter().filter(|o| hangs_open(o, on)) {
            let mut to = std::mem::take(&mut out);
            let skins = self.skin_made.len();
            open.lift(&s.m, |v| { let v = if v < skins { n + v } else { v - skins }; x[v] + to[v] }, |v| x[v]).into_iter().for_each(|(v, d)| to[v as usize] = d);
            out = to;
        }
        let (Some(chest), false) = (self.tent.as_ref().map(|t| &s.m[t.chest]), self.edges.is_empty()) else { return (out, Vec::new()) };
        let pull = known.filter(|k| k.len() == out.len()).cloned().unwrap_or_else(|| {
            let mut pull = vec![V3::ZERO; out.len()];
            self.edges.iter().for_each(|e| e.pull(chest, on, &s.dressed, |v| x[v] + out[v], &mut pull));
            pull
        });
        out.iter_mut().zip(&pull).for_each(|(o, p)| *o = *o + *p);
        (out, pull)
    }

    /// A garment that would be torn or folded over in spite of all keeps the shape the game gives it, until it no longer would.
    fn spare(&self, s: &Stand, on: &[Rule], look: bool, dt: f32, trust: &mut Vec<Trust>, out: &mut [V3]) {
        let first = trust.is_empty();
        trust.resize(self.firm.len() + self.fine.len(), Trust { share: 1.0, bad: false, looks: 0 });
        if !look && trust.iter().all(|t| t.share == 1.0) {
            return;
        }
        let share = 1.0 - (-dt / RISE).exp();
        let (coarse, mut near) = out.split_at_mut(self.made.len() + self.skin_made.len());
        let (coarse_trust, near_trust) = trust.split_at_mut(self.firm.len());
        if look {
            let x: Vec<V3> = s.game.iter().zip(s.hang.iter().chain(&s.skin)).zip(&*coarse).map(|((o, a), by)| *o + a.way(*by)).collect();
            self.firm.iter().zip(&mut *coarse_trust).for_each(|(f, t)| t.look(f.spoilt(&s.game, &x, |v| self.is_laid(v, on) || self.tent.as_ref().is_some_and(|t| t.is_stretched(v, on))) > SPOILT, first));
        }
        for (f, t) in self.firm.iter().zip(coarse_trust) {
            t.go(share);
            if t.share < 1.0 { f.points().for_each(|v| coarse[v] = coarse[v] * t.share) }
        }
        for (f, t) in self.fine.iter().zip(near_trust) {
            let (mine, rest) = std::mem::take(&mut near).split_at_mut(f.made.len());
            near = rest;
            if look {
                let a = bend(&s.m, &f.hang);
                let own = place(&a, &f.made);
                let x: Vec<V3> = own.iter().zip(&a).zip(&*mine).map(|((o, a), by)| *o + a.way(*by)).collect();
                t.look(f.firm.spoilt(&own, &x, |v| f.is_laid(v, on) || f.tent.as_ref().is_some_and(|t| t.is_stretched(v, on))) > f.most, first);
            }
            t.go(share);
            if t.share < 1.0 { mine.iter_mut().for_each(|v| *v = *v * t.share) }
        }
    }

    /// How the cloth around each point of the answer `by` is turned against where its bones alone would have it look.
    fn turns(&self, s: &Stand, by: &[V3]) -> Vec<V3> {
        let (coarse, mut near) = by.split_at(s.game.len());
        let own = |o: &[Own]| bend(&s.m, &o.iter().map(|o| o.hang).collect::<Hang>());
        let mut out = turn_all(&s.game, s.hang.iter().chain(&s.skin), coarse, &self.faces, (&self.own, &own(&self.own)));
        for f in &self.fine {
            let (mine, rest) = near.split_at(f.made.len());
            near = rest;
            let a = bend(&s.m, &f.hang);
            out.extend(turn_all(&place(&a, &f.made), a.iter(), mine, &f.faces, (&f.own, &own(&f.own))));
        }
        out
    }

    /// Makes of all ways of the answer such from where the game has each point, on its own bones.
    fn home(&self, s: &Stand, out: &mut [V3]) {
        let (coarse, mut near) = out.split_at_mut(s.game.len());
        let n = self.made.len();
        if !self.own.is_empty() { home(&s.m, &self.own, |v| if v < n { &s.hang[v] } else { &s.skin[v - n] }, coarse) }
        for f in &self.fine {
            let (mine, rest) = std::mem::take(&mut near).split_at_mut(f.made.len());
            near = rest;
            if !f.own.is_empty() { let a = bend(&s.m, &f.hang); home(&s.m, &f.own, |v| &a[v], mine) }
        }
    }

    /// Takes the sides of the clothes out of her arms, above her hips only: shorts went 9 cm out of shape with her hand
    /// hanging beside them (user 2027-01-02).
    fn aside(&self, s: &Stand, out: &mut [V3]) {
        let mut from = 0;
        let coarse = std::iter::once((&self.made, &self.hang, self.made.len() + self.skin_made.len(), s.hang.as_slice()));
        let all = coarse.chain(self.fine.iter().map(|f| (&f.made, &f.hang, f.made.len(), [].as_slice())));
        for ((made, hang, n, known), sides) in all.zip(&self.sides) {
            let out = &mut out[from..from + n];
            from += n;
            let a = |v: usize| known.get(v).copied().unwrap_or_else(|| on_bones(&s.m, &hang[v]));
            for (v, by) in self.arms.part(sides, &s.m, &s.bare, |v| a(v).point(made[v]), |v| a(v).point(made[v] + out[v])) {
                // A skirt is not pushed by an arm at all: even 3 cm of it went along with her hand (user 2026-12-31). All of a
                // skirt swings, the hand passes into it as in the game without the mod.
                if !known.is_empty() && self.sways.iter().any(|s| s.all_swings(v as usize)) { continue }
                if made[v as usize].z < ARMS_FROM { continue }
                if let Some(d) = a(v as usize).undo_way(by).filter(|d| d.is_finite() && d.norm() < FAR) { out[v as usize] += d }
            }
        }
    }

    /// Adds the points of the near meshes to `out`, the way of all others as made.
    fn near(&self, s: &Stand, on: &[Rule], (share, turn): (f32, Turn), (lift, pull): (&[V3], &[V3]), (now, dt, last, close): (bool, f32, &mut Vec<[Vec<V3>; 7]>, &mut Vec<[Eased; 3]>), drawn: &mut Vec<Drawn>, out: &mut Vec<V3>) {
        if self.fine.is_empty() {
            return;
        }
        let m = &s.m;
        // Without what the coarse mesh came forward by.
        let mut plain = out.clone();
        let (clothes, skin) = plain.split_at_mut(self.made.len());
        for (part, hang, lift) in [(clothes, &self.hang, lift), (skin, &self.skin_hang, lift.get(self.made.len()..).unwrap_or(&[]))] {
            let moved: Vec<usize> = (0..part.len().min(lift.len())).filter(|v| lift[*v] != V3::ZERO).collect();
            let a = bend(m, &moved.iter().map(|v| hang[*v]).collect::<Hang>());
            moved.iter().zip(&a).for_each(|(v, a)| if let Some(d) = a.undo_way(lift[*v]).filter(|d| d.is_finite() && d.norm() < FAR) { part[*v] = part[*v] - d });
        }
        last.resize(self.fine.len(), Default::default());
        close.resize_with(self.fine.len(), Default::default);
        drawn.resize_with(self.fine.len(), Drawn::default);
        // What looser cloth is kept off: her skin, with the tight tops on it, and the garments under it.
        let worn: Vec<V3> = if self.fine.iter().any(|f| f.guard.is_some() || f.open.is_some()) {
            s.dressed.iter().copied().chain(s.hang.iter().zip(&self.made).zip(&*out).map(|((a, p), by)| a.point(*p + *by))).collect()
        } else { Vec::new() };
        let mut straps_at = Vec::new();
        for (i, (((f, [last, to, taut, ironed, even, cleared, clear]), [close, hug, atop]), drawn)) in self.fine.iter().zip(last).zip(close).zip(drawn).enumerate() {
            let by = |all: &[V3]| f.of.iter().map(|v| at(all, *v)).collect::<Vec<V3>>();
            if f.tent.is_none() && f.open.is_none() && f.cups.is_none() && f.guard.is_none() && f.hug.is_empty() { let by = by(out); out.extend(by); continue }
            let a = bend(m, &f.hang);
            let own = place(&a, &f.made);
            // Dear to have: once a frame, and only when asked for.
            let below: &[V3] = if f.cups.is_some() { &s.bare } else { &worn };
            let mut skin = None;
            let mut x: Vec<V3> = by(&plain).iter().zip(&a).zip(&own).map(|((by, a), own)| *own + a.way(*by)).collect();
            // An edge goes down to the skin before the rest is kept over it, or it would end up inside.
            let down = if pull.is_empty() { Vec::new() } else { by(pull) };
            x.iter_mut().zip(&down).for_each(|(x, by)| *x = *x + *by);
            if let Some(cups) = &f.cups {
                let by = close.take(now, dt, || {
                    let mut all = [below, &x].concat();
                    cups.keep_low(skin.get_or_insert_with(|| cups.skin(below)), &mut all, |v| down.get(v - below.len()).is_some_and(|d| d.norm() > PULLED), |v| s.pressed.get(v).copied().unwrap_or(0.0));
                    self.undo(&a, &x, &all[below.len()..])
                });
                x.iter_mut().zip(&by).zip(&a).filter(|x| *x.0.1 != V3::ZERO).for_each(|((x, by), a)| *x += a.way(*by));
            }
            if let (None, Some(guard), false) = (&f.cups, &f.guard, s.pressed.is_empty()) {
                let by = close.take(now, dt, || {
                    let mut all = [below, &x].concat();
                    guard.press(skin.get_or_insert_with(|| guard.skin(below)), &mut all, |v| s.pressed.get(v).copied().unwrap_or(0.0));
                    self.undo(&a, &x, &all[below.len()..])
                });
                x.iter_mut().zip(&by).zip(&a).filter(|x| *x.0.1 != V3::ZERO).for_each(|((x, by), a)| *x += a.way(*by));
            }
            if now || to.is_empty() {
                *to = vec![V3::ZERO; f.made.len()];
                if let Some(tent) = &f.tent { tent.lift(m, on, |v| x[v], to) }
                if let Some(open) = f.open.as_ref().filter(|o| hangs_open(o, on)) { open.lift(m, |v| worn[v], |v| x[v]).into_iter().for_each(|(v, d)| to[v as usize] = d) }
            }
            go_over(last, to, share);
            x.iter_mut().zip(&*last).for_each(|(x, by)| *x = *x + *by);
            let from = if f.cups.is_some() { x.clone() } else { Vec::new() };
            turn.draw(i + 1, &f.firm, &own, &mut x, |v| f.laid(v, on), drawn);
            // What was drawn together may be drawn into the skin.
            if let Some(cups) = &f.cups {
                if now || cleared.is_empty() {
                    let mut out = x.clone();
                    cups.clear_drawn(skin.get_or_insert_with(|| cups.skin(below)), below.len(), &mut out, &from, &own, DRAWN);
                    *cleared = self.undo(&a, &x, &out);
                }
                go_over(clear, cleared, share);
                x.iter_mut().zip(&*clear).zip(&a).filter(|x| *x.0.1 != V3::ZERO).for_each(|((x, d), a)| *x = *x + a.way(*d));
            }
            // Sharp lines out, last of all: what comes after would make some again. Dear, and slow to change: it has its turn less
            // often, and goes along on the bones in between. In two halves, one a pose, so that no pose has to wait for both.
            let half = (turn.frame / 2 + i) % IRONED;
            let both = ironed.is_empty() || turn.frame == usize::MAX;
            if both || now && half == 0 {
                let mut from = x.clone();
                // Nothing before kept the near mesh of looser cloth out of the skin: it only follows the one that was.
                if let (None, Some(guard)) = (&f.cups, &f.guard) {
                    guard.clear_all(skin.get_or_insert_with(|| guard.skin(below)), below.len(), &mut from, &x, &own, |v| !f.firm.stays(v));
                }
                // Straps taut, hems and undersides even, and then once more out of the skin.
                if let Some(cups) = f.cups.as_ref().or(f.guard.as_ref()) {
                    let was = from.clone();
                    let skin = &*skin.get_or_insert_with(|| cups.skin(below));
                    if let Some(c) = self.chest_at { f.even.out(&f.made, &m[c], &mut from) }
                    let moved: Vec<bool> = from.iter().zip(&was).map(|(a, b)| (*a - *b).norm2() > BARELY).collect();
                    if moved.contains(&true) { cups.clear_all(skin, below.len(), &mut from, &was, &own, |v| moved[v]) }
                    f.firm.flat_again(&own, &x, &mut from);
                    // Where skin lies on skin there is no way out for some of it.
                    cups.give_back(skin, below.len(), &mut from, &was, |v| moved[v]);
                    let even = from.clone();
                    f.straps.pull(skin, &mut from);
                    let pulled: Vec<bool> = from.iter().zip(&even).map(|(a, b)| a != b).collect();
                    if pulled.contains(&true) { cups.give_back(skin, below.len(), &mut from, &even, |v| pulled[v]) }
                    // On a few garments of many pieces it tears more than it evens, and a torn one is shown as the game has it.
                    let torn = f.firm.spoilt(&own, &from, |v| f.is_laid(v, on));
                    if torn > SPOILT / 3.0 && torn > f.firm.spoilt(&own, &was, |v| f.is_laid(v, on)) { from = was }
                }
                *taut = self.undo(&a, &x, &from);
            }
            if both || now && half == 1 {
                let from: Vec<V3> = x.iter().zip(&*taut).zip(&a).map(|((x, d), a)| if *d == V3::ZERO { *x } else { *x + a.way(*d) }).collect();
                let mut all = from.clone();
                // Looser cloth stays in front of where it was: another garment may be under it, and the skin next to it may be that of
                // another fold.
                let before = |v: usize, n: V3| Some((from[v] - n * DOWN, n));
                match f.cups.as_ref().or(f.guard.as_ref()) {
                    Some(cups) => {
                        let skin = &*skin.get_or_insert_with(|| cups.skin(below));
                        let tight = f.cups.is_some();
                        f.iron.smooth(&own, &mut all, |v, p, n| if tight { cups.below(skin, p) } else { before(v, n) });
                        let moved: Vec<bool> = all.iter().zip(&from).map(|(a, b)| (*a - *b).norm2() > BARELY).collect();
                        cups.clear_all(skin, below.len(), &mut all, &from, &own, |v| moved[v]);
                    }
                    None => f.iron.smooth(&own, &mut all, |v, _, n| before(v, n)),
                }
                // Loose cloth has lines that were there before, and evening those out may leave more than it takes. Then it is let be.
                let worth = f.iron.lines(&all) < f.iron.lines(&from) * if ironed.iter().any(|d| *d != V3::ZERO) { WORTH[1] } else { WORTH[0] };
                if !worth { all.clone_from(&from) }
                f.firm.flat_again(&own, &from, &mut all);
                *ironed = self.undo(&a, &x, &all);
            }
            go_over(even, ironed, share);
            x.iter_mut().zip(&*even).zip(&a).filter(|x| *x.0.1 != V3::ZERO).for_each(|((x, d), a)| *x = *x + a.way(*d));
            f.firm.leave(&own, &mut x);
            if !f.hug.is_empty() {
                let by = hug.take(now, dt, || { let by = f.hug.ways(&s.bare, &x); self.undo(&a, &x, &x.iter().zip(by).map(|(x, by)| *x + by).collect::<Vec<_>>()) });
                x.iter_mut().zip(&by).zip(&a).filter(|x| *x.0.1 != V3::ZERO).for_each(|((x, by), a)| *x += a.way(*by));
            }
            let [room, to] = &mut drawn.room;
            if let (true, Some(cups)) = (both || now && half == 2, f.cups.as_ref().or(f.guard.as_ref())) {
                let skin = &*skin.get_or_insert_with(|| cups.skin(below));
                *to = f.lining.room(&x, |p| cups.off(skin, p));
                if room.len() != to.len() { room.clone_from(to) }
            }
            room.iter_mut().zip(&*to).for_each(|(now, to)| *now += (*to - *now) * share);
            f.lining.keep(&mut x, room);
            f.hard.keep(&mut x);
            if let (Some(c), Some(tent)) = (self.chest_at, &f.tent) { tent.pull(&m[c], on, &mut x) }
            // Last: a suit pulled taut stays on her skin where its straps meet the cups.
            if let (Some(tent), Some(cups)) = (&f.tent, f.cups.as_ref().or(f.guard.as_ref())) {
                let points: Vec<usize> = (0..x.len()).filter(|&v| f.made[v].y < 0.0 && f.made[v].z > crate::atop::FROM && tent.is_stretched(v, on)).collect();
                if !points.is_empty() {
                    let by = atop.take(now, dt, || { let by = crate::atop::out(skin.get_or_insert_with(|| cups.skin(below)), (below, &self.skin_short), &f.made, &points, &x); self.undo(&a, &x, &x.iter().zip(by).map(|(x, by)| *x + by).collect::<Vec<_>>()) });
                    x.iter_mut().zip(&by).zip(&a).filter(|x| *x.0.1 != V3::ZERO).for_each(|((x, by), a)| *x += a.way(*by));
                }
            }
            if let Some(c) = self.chest_at.filter(|_| hangs_free(f.cords.1, on)) { f.cords.0.pull(&m[c], &mut x, |v| s.bare[v]) }
            // Last of all: the suit's straps and cup corners up and out, and her skin is told of them where they then are.
            if let (Some(c), Some(tent)) = (self.chest_at, &f.tent) {
                for v in 0..x.len().min(f.made.len()) {
                    let by = crate::atop::lift(f.made[v]);
                    if by != V3::ZERO && tent.is_stretched(v, on) { x[v] = x[v] + m[c].way(by) }
                }
            }
            // And her straps onto her skin as it is drawn, every time, so that they go with her as she bounces.
            if let (Some(tent), true) = (&f.tent, f.cups.is_some() || f.guard.is_some()) {
                let points: Vec<usize> = (0..x.len().min(f.made.len())).filter(|&v| crate::atop::strap(f.made[v]) > 0.0 && tent.is_stretched(v, on)).collect();
                if !points.is_empty() {
                    let by = crate::drawn::lay(&f.made, &points, &x, &s.m);
                    x.iter_mut().zip(by).for_each(|(x, by)| *x = *x + by);
                }
            }
            let from = out.len();
            out.extend(x.iter().zip(&own).zip(&a).map(|((x, own), a)| a.undo_way(*x - *own).filter(|d| d.is_finite() && d.norm() < FAR).unwrap_or(V3::ZERO)));
            if let Some(tent) = &f.tent {
                // Told as places of her skin as made: as her skin next to them is turned and moved now. Her bones and the suit's
                // are not the same, so as the suit is made says nothing about where on her it is drawn.
                let mut told = std::collections::HashMap::<u32, Option<V3>>::new();
                let mut on_her = |v: u32| *told.entry(v).or_insert_with(|| {
                    let at = own[v as usize] + a[v as usize].way(out[from + v as usize]);
                    let k = (0..s.bare.len()).min_by(|i, j| (s.bare[*i] - at).norm2().total_cmp(&(s.bare[*j] - at).norm2()))?;
                    Some(s.skin[k].inverse()?.point(at))
                });
                straps_at.extend(f.straps_at.iter().filter(|s| tent.is_stretched(s.0 as usize, on)).filter_map(|&(a, b, t)| { let p = on_her(a)? * (1.0 - t) + on_her(b)? * t; Some([p.x, p.y, p.z]) }));
            }
        }
        crate::atop::say(straps_at);
    }

    /// The answer `held` taken along to another pose, in the space of the shape as made. `lift`: see there. `turn`: with a
    /// share of 0 `drawn` stays as it is. After the points
    /// of the clothes come those of the skin, of which only suits move.
    fn ride(&self, held: &Held, Stand { m, hang, skin, bare, dressed, game, .. }: &Stand, lift: &[V3], on: &[Rule], turn: Turn, drawn: &mut Drawn) -> Vec<V3> {
        let laid = |v: usize| self.laid(v, on);
        let mut x: Vec<V3> = hang.par_iter().zip(&self.made).zip(&held.moved).with_min_len(1024).map(|((a, p), by)| a.point(*p + *by)).collect();
        let own = x.clone();
        x.iter_mut().zip(lift).for_each(|(x, l)| *x = *x + *l);
        // Where they are without the layers below.
        let free = x.clone();
        x.extend(dressed);
        let n = own.len();
        x[n..].iter_mut().zip(lift.get(n..).unwrap_or(&[])).for_each(|(x, l)| *x = *x + *l);
        // From the skin outwards, so that what one layer gives way the next one gets to feel.
        for (l, holds) in held.holds.iter().enumerate() {
            let shares: Vec<f32> = holds.par_iter().with_min_len(1024).map(|h| h.share(game)).collect();
            push(holds, &shares, KEEP, &mut x);
            self.even_out(self.from[l]..self.from[l + 1], &free, &mut x);
            push(holds, &shares, LEAST, &mut x);
            // Last, or the push tears it again.
            if let Some(firm) = self.firm.get(l) { turn.draw(l, firm, game, &mut x, laid, drawn) }
        }
        self.firm.iter().enumerate().skip(held.holds.len()).for_each(|(i, f)| turn.draw(i, f, game, &mut x, laid, drawn));
        self.hard.keep(&mut x[..n]);
        if let (Some(c), Some(tent)) = (self.chest_at, &self.tent) { tent.pull(&m[c], on, &mut x) }
        if let Some(c) = self.chest_at { self.cords.iter().filter(|c| hangs_free(c.1, on)).for_each(|(cords, _)| cords.pull(&m[c], &mut x, |v| bare[v])) }
        let mut out: Vec<V3> = x.par_iter().zip(&own).zip(hang).zip(&held.moved).with_min_len(1024).map(|(((x, o), a), by)| {
            let d = *x - *o;
            if d == V3::ZERO { *by } else { a.undo_way(d).filter(|d| d.is_finite() && d.norm() < FAR).map_or(*by, |d| *by + d) }}).collect();
        out.extend(skin.iter().zip(bare).zip(&x[n..]).map(|((a, was), x)| if x == was { V3::ZERO } else { a.undo_way(*x - *was).filter(|d| d.is_finite() && d.norm() < FAR).unwrap_or(V3::ZERO) }));
        out
    }

    /// The holds push single points. Evened out with those around it, a garment gives way as a whole and not in dents.
    fn even_out(&self, points: std::ops::Range<usize>, own: &[V3], x: &mut [V3]) {
        let from = points.start;
        let mut by: Vec<V3> = points.clone().map(|v| x[v] - own[v]).collect();
        if by.iter().all(|b| *b == V3::ZERO) {
            return;
        }
        for _ in 0..EVEN {
            by = points.clone().into_par_iter().with_min_len(1024).map(|v| {
                let near = self.ring.get(v);
                near.iter().fold(by[v - from], |a, &o| a + by[o as usize - from]) * (1.0 / (near.len() + 1) as f32)
            }).collect();
        }
        points.for_each(|v| x[v] = own[v] + by[v - from]);
    }

    /// `moved` as an answer for `pose`.
    pub fn held(&self, sheets: &mut Sheets, moved: Vec<V3>, pose: &[Trs], skin: &Body) -> Held {
        let m = self.mats(pose);
        let free: Vec<V3> = bend(&m, &self.hang).iter().zip(&self.made).zip(&moved).map(|((a, p), by)| a.point(*p + *by)).collect();
        let mut held = Held { holds: Vec::new(), moved };
        let stand = self.stand(pose, &Press::default());
        let (lift, _) = self.lift(&held, &stand, &self.straight(), None);
        let mut x = free.clone();
        x.iter_mut().zip(&lift).for_each(|(x, l)| *x = *x + *l);
        held.holds = {
            let on = self.straight();
            let anew = |v: usize| self.opens.iter().any(|o| hangs_open(o, &on) && o.is_laid(v));
            sheets.holds(&free, &x, &lift, skin, self.opens.iter().any(|o| hangs_open(o, &on)).then_some(&anew))
        };
        held.holds.iter_mut().for_each(|l| l.par_iter_mut().with_min_len(1024).for_each(|h| h.was = h.lies(&stand.game)));
        held
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bones::Trs;
    use ogc::math::v3;
    use ogc::mesh::Mesh;

    /// Flat sheets of 6 by 6 points a cm apart, one over the other, each on a bone of its own.
    fn sheet(z: f32) -> Vec<V3> {
        (0..36).map(|i| v3((i % 6) as f32 * 0.01, (i / 6) as f32 * 0.01, z)).collect()
    }

    fn faces(from: u32) -> Vec<[u32; 3]> {
        (0..25).flat_map(|i| { let a = from + i / 5 * 6 + i % 5; [[a, a + 1, a + 6], [a + 1, a + 7, a + 6]] }).collect()
    }

    fn at(z: f32) -> Trs {
        Trs { q: [0.0, 0.0, 0.0, 1.0], t: v3(0.0, 0.0, z), s: v3(1.0, 1.0, 1.0) }
    }

    #[test]
    fn an_outer_layer_that_sinks_is_held_off_and_one_that_rises_is_left_alone() {
        let made = [sheet(0.01), sheet(0.02)].concat();
        let tris = [faces(0), faces(36)].concat();
        let layer = (0..72).map(|v| (v >= 36) as u8).collect();
        let mut cloth = Cloth::new(Mesh::new(72, &tris), made.clone(), layer, vec![1.0; tris.len()]);
        cloth.body_r = vec![0.002; 72];
        let skin = Body::new(36, &faces(0), &sheet(0.0));
        let on = |b: u16| [(b, 1.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0)];
        let rig = Rig { wall: Default::default(), wall_made: Vec::new(), follow: Vec::new(), untie: None, skin_short: Vec::new(),
            bones: (0..3).map(|_| Bone { undo: at(0.0).matrix(), made: at(0.0) }).collect(),
            skin_made: sheet(0.0), skin_hang: vec![on(0); 36], skins: vec![(8, (0..36).collect())], made: made.clone(), hang: (0..72).map(|v| on(1 + (v >= 36) as u16)).collect(),
            ring: cloth.mesh.v_nbr.clone(), from: vec![0, 36, 72], chest: None, chest_at: None, tent: None, cords: Vec::new(), opens: Vec::new(), cups: Vec::new(), edges: Vec::new(), pieces: Vec::new(), fine: Vec::new(), arms: Default::default(), sides: Vec::new(), firm: Vec::new(), faces: Default::default(), hard: Default::default(), own: Vec::new(), sways: Vec::new(), slides: Vec::new(), tops: Vec::new(),
        };
        let held = rig.held(&mut Sheets::new(&cloth, &made), vec![V3::ZERO; 72], &[at(0.0), at(0.0), at(0.0)], &skin);
        let off = |pose: [f32; 3]| {
            let moved = rig.ride(&held, &rig.stand(&pose.map(at), &Press::default()), &[], &[], Turn::ALL, &mut Drawn::default());
            (0..36).map(|v| (moved[v].z + pose[1], moved[v + 36].z + pose[2])).collect::<Vec<_>>()
        };
        assert!(off([0.0; 3]).iter().all(|o| o.0.abs() < 1e-5 && o.1.abs() < 1e-5));
        // The jacket sinks 25 mm: it stays over the top, which stays.
        assert!(off([0.0, 0.0, -0.025]).iter().all(|o| o.0.abs() < 1e-5 && o.1.abs() < 1e-3));
        // It rises: it goes where its bone takes it.
        assert!(off([0.0, 0.0, 0.02]).iter().all(|o| (o.1 - 0.02).abs() < 1e-5));
        // The skin rises: both give way.
        assert!(off([0.02, 0.0, 0.0]).iter().all(|o| (o.0 - 0.02).abs() < 1e-3 && (o.1 - 0.02).abs() < 1e-3));
        // Skin that bulges pushes them out as well, and what is pressed in pulls nothing.
        let bulge = |points: usize, by: f32| rig.ride(&held, &rig.stand(&[at(0.0); 3], &Press::new(points, (0..36).map(|v| (v, v3(0.0, 0.0, by))).collect())), &[], &[], Turn::ALL, &mut Drawn::default());
        assert!((0..36).all(|v| { let m = bulge(8, 0.02); (m[v].z - 0.02).abs() < 1e-3 && (m[v + 36].z - 0.02).abs() < 1e-3 }));
        assert!(bulge(8, -0.01).iter().chain(&bulge(9, 0.02)).all(|m| m.norm() < 1e-5));
    }

    #[test]
    fn a_hold_counts_while_the_bones_keep_its_two_places_together() {
        let t = [v3(0.0, 0.0, 0.0), v3(0.1, 0.0, 0.0), v3(0.0, 0.1, 0.0)];
        let with = |by: V3| [t[0], t[1], t[2], t[0] + by, t[1] + by, t[2] + by];
        let one = [1.0 / 3.0; 3];
        let mut h = Hold { up: ([3, 4, 5], one), low: ([0, 1, 2], one), gap: 0.01, was: [0.0; 2] };
        h.was = h.lies(&with(v3(0.0, 0.0, 0.01)));
        assert_eq!(h.share(&with(v3(0.0, 0.0, 0.01))), 1.0);
        assert_eq!(h.share(&with(v3(0.05, 0.0, 0.01))), 1.0);
        assert!((0.3..0.7).contains(&h.share(&with(v3(0.09, 0.0, 0.01)))));
        assert_eq!(h.share(&with(v3(0.3, 0.0, -0.1))), 0.0);
        // One that no longer counts moves nothing.
        let mut x = with(v3(0.3, 0.0, -0.1)).to_vec();
        let was = x.clone();
        push(&[h], &[0.0], KEEP, &mut x);
        assert_eq!(x, was);
    }

    #[test]
    fn a_shape_that_jumps_to_and_fro_is_calmed() {
        let (mut shown, mut most, mut last) = (Vec::new(), 0.0f32, 0.0f32);
        for f in 0..40 {
            let mut out = [v3(0.0, 0.0, if f % 2 == 0 { 0.004 } else { 0.0 })];
            calm(&mut shown, &mut out, 0.025);
            if f > 20 { most = most.max((out[0].z - last).abs()) }
            last = out[0].z;
        }
        assert!(most < 0.0007, "{most}");
        let mut other = [V3::ZERO; 2];
        calm(&mut shown, &mut other, 0.025);
        assert_eq!(shown.len(), 2);
    }

    #[test]
    fn another_answer_is_gone_over_to_little_by_little() {
        let made = sheet(0.01);
        let cloth = Cloth::new(Mesh::new(36, &faces(0)), made.clone(), vec![0; 36], vec![1.0; 50]);
        let on = |b: u16| [(b, 1.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0)];
        let rig = Rig { wall: Default::default(), wall_made: Vec::new(), follow: Vec::new(), untie: None, skin_short: Vec::new(),
            bones: vec![Bone { undo: at(0.0).matrix(), made: at(0.0) }],
            skin_made: sheet(0.0), skin_hang: vec![on(0); 36], skins: vec![], made, hang: vec![on(0); 36], ring: cloth.mesh.v_nbr.clone(), from: vec![0, 36], chest: None, chest_at: None, tent: None, cords: Vec::new(), opens: Vec::new(), cups: Vec::new(), edges: Vec::new(), pieces: Vec::new(), fine: Vec::new(), arms: Default::default(), sides: Vec::new(), firm: Vec::new(), faces: Default::default(), hard: Default::default(), own: Vec::new(), sways: Vec::new(), slides: Vec::new(), tops: Vec::new(),
        };
        let answer = |by: f32| Arc::new(Held { moved: vec![v3(0.0, 0.0, by); 36], holds: vec![vec![]] });
        let (one, two, mut rider) = (answer(0.0), answer(0.01), Rider::default());
        let mut go = |a: &Arc<Held>| rider.ride(&rig, a, &[at(0.0)], &Press::default(), 0.033)[7].z;
        assert_eq!(go(&one), 0.0);
        // Nothing jumps in the frame that brings the new answer, and it gets there.
        let mut last = go(&two);
        assert!(last < 1e-6);
        for _ in 0..40 {
            let now = go(&two);
            assert!(now >= last && now - last < 0.0025);
            last = now;
        }
        assert!((last - 0.01).abs() < 1e-4);
    }

    #[test]
    fn trembling_tells_the_ribcage_from_the_other_bones() {
        let made: Vec<V3> = (0..80).map(|i| v3(0.0, -0.1, 0.15 + i as f32 * 0.002)).collect();
        let on = |b: u16| [(b, 1.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0), (0, 0.0)];
        let rig = Rig { wall: Default::default(), wall_made: Vec::new(), follow: Vec::new(), untie: None, skin_short: Vec::new(),
            bones: (0..2).map(|_| Bone { undo: at(0.0).matrix(), made: at(0.0) }).collect(),
            skin_made: vec![], skin_hang: vec![], skins: vec![], made, hang: vec![on(1); 80], ring: Csr::default(), from: vec![0, 80], chest: Some(0), chest_at: None, tent: None, cords: Vec::new(), opens: Vec::new(), cups: Vec::new(), edges: Vec::new(), pieces: Vec::new(), fine: Vec::new(), arms: Default::default(), sides: Vec::new(), firm: Vec::new(), faces: Default::default(), hard: Default::default(), own: Vec::new(), sways: Vec::new(), slides: Vec::new(), tops: Vec::new(),
        };
        let still = vec![V3::ZERO; 80];
        let mut t = Trembling::default();
        // The ribcage rises evenly, the other bone goes 1 mm up and down with it.
        let all: Vec<_> = (0..20).filter_map(|i| t.look(&rig, &still, &[at(i as f32 * 0.01), at(i as f32 * 0.01 + (i % 2) as f32 * 1e-3)])).collect();
        assert_eq!(all.len(), 16);
        let [half, worst] = typical(&all);
        assert!(half[0] < 0.01 && worst[0] < 0.01 && half[1] > 1.0 && (half[1] - half[2]).abs() < 1e-3 && worst[1] < 2.0, "{half:?} {worst:?}");
    }
}

/// Her trunk in level cuts: round each the outline a band stretched about it takes (the skin's convex hull), so that a top
/// on the move wraps her breasts as they are.
struct Round {
    low: f32,
    rows: Vec<Vec<[f32; 2]>>,
}

const ROW: f32 = 0.005;
const SLAB: f32 = 0.006;
/// Further from her middle than this is an arm.
const TRUNK: f32 = 0.2;
const THICK: f32 = 0.003;

impl Round {
    fn new(skin: &[V3], low: f32, high: f32) -> Self {
        let low = low - 0.02;
        let mut cuts: Vec<Vec<[f32; 2]>> = vec![Vec::new(); ((high + 0.02 - low) / ROW).max(0.0) as usize + 1];
        for p in skin.iter().filter(|p| p.x.abs() < TRUNK) {
            let from = ((p.z - SLAB - low) / ROW).ceil().max(0.0) as usize;
            let to = ((p.z + SLAB - low) / ROW).floor();
            if to >= 0.0 { for cut in cuts.iter_mut().take(to as usize + 1).skip(from) { cut.push([p.x, p.y]) } }
        }
        Self { low, rows: cuts.into_iter().map(hull).collect() }
    }

    /// Where the outline of the cut at this height is met going from its middle through `p`.
    fn on(&self, p: V3) -> Option<V3> {
        let hull = self.rows.get(((p.z - self.low) / ROW).round().max(0.0) as usize).filter(|h| h.len() > 2)?;
        let (lo, hi) = hull.iter().fold((hull[0], hull[0]), |a, q| ([a.0[0].min(q[0]), a.0[1].min(q[1])], [a.1[0].max(q[0]), a.1[1].max(q[1])]));
        let c = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        let d = [p.x - c[0], p.y - c[1]];
        let len = d[0].hypot(d[1]);
        if len < 1e-4 { return None }
        let d = [d[0] / len, d[1] / len];
        (0..hull.len()).find_map(|i| {
            let (a, b) = (hull[i], hull[(i + 1) % hull.len()]);
            let (e, f) = ([b[0] - a[0], b[1] - a[1]], [a[0] - c[0], a[1] - c[1]]);
            let turn = d[0] * e[1] - d[1] * e[0];
            if turn.abs() < 1e-9 { return None }
            let (t, s) = ((f[0] * e[1] - f[1] * e[0]) / turn, (f[0] * d[1] - f[1] * d[0]) / turn);
            (t > 0.0 && (-1e-3..=1.001).contains(&s)).then(|| v3(c[0] + d[0] * (t + THICK), c[1] + d[1] * (t + THICK), p.z))
        })
    }

    /// `share` of the way from where `out` has each point to lying round her.
    fn wrap(&self, share: f32, made: &[V3], out: &mut [V3]) {
        // The front only: at the back and sides the hull takes in her arms, which pulled the band's edge to them.
        const SIDE: f32 = 0.05;
/// The cloth over a breast, metres from her middle, and the height it is averaged over.
const CUP: (f32, f32) = (0.06, 0.09);
const BAND: f32 = 0.01;
/// How much of the sides' move the middle takes.
const SPAN: f32 = 0.7;
        let (lo, hi) = made.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.y), a.1.max(p.y)));
        let middle = (lo + hi) / 2.0;
        let mut by: Vec<V3> = made.iter().zip(out.iter()).map(|(p, o)| {
            let front = ((middle - p.y) / SIDE).clamp(0.0, 1.0);
            if front > 0.0 && let Some(to) = self.on(*p + *o) { (to - (*p + *o)) * (share * front) } else { v3(0.0, 0.0, 0.0) }
        }).collect();
        // Between her breasts it spans: the middle moves as the cloth beside it at its height does, or it is pulled back
        // to her ribs while the sides stay on her breasts.
        let row = |z: f32| (z / BAND).floor() as i32;
        let mut cups = std::collections::HashMap::<i32, (f32, f32)>::new();
        for ((p, b), o) in made.iter().zip(&by).zip(out.iter()) {
            if p.y < middle && (CUP.0..CUP.1).contains(&p.x.abs()) {
                let c = cups.entry(row(p.z)).or_default();
                *c = (c.0 + b.y, c.1 + 1.0);
            }
        }
        for ((p, b), o) in made.iter().zip(&mut by).zip(out.iter()) {
            if p.y >= middle || p.x.abs() >= CUP.1 { continue }
            let (sum, n) = (-1..=1).filter_map(|d| cups.get(&(row(p.z) + d))).fold((0.0, 0.0), |a, c| (a.0 + c.0, a.1 + c.1));
            if n == 0.0 { continue }
            let near = ((CUP.1 - p.x.abs()) / (CUP.1 - CUP.0)).clamp(0.0, 1.0);
            let near = near * ((middle - p.y) / SIDE).clamp(0.0, 1.0);
            b.x *= 1.0 - near;
            b.y += (sum / n * SPAN - b.y) * near;
        }
        for (o, b) in out.iter_mut().zip(by) { *o = *o + b }
    }
}

/// The convex hull of points of a plane, round one way.
fn hull(mut p: Vec<[f32; 2]>) -> Vec<[f32; 2]> {
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    if p.len() < 3 { return p }
    let cross = |o: [f32; 2], a: [f32; 2], b: [f32; 2]| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut out: Vec<[f32; 2]> = Vec::new();
    for half in [false, true] {
        let from = out.len();
        let points: Box<dyn Iterator<Item = &[f32; 2]>> = if half { Box::new(p.iter().rev()) } else { Box::new(p.iter()) };
        for &q in points {
            while out.len() >= from + 2 && cross(out[out.len() - 2], out[out.len() - 1], q) <= 0.0 { out.pop(); }
            out.push(q);
        }
        out.pop();
    }
    out
}
