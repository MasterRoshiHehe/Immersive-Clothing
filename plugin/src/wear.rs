//! The meshes a person wears, read from the game's memory: shape as made, faces, and the bones each point hangs on.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use ogc::math::{V3, v3};
use rayon::prelude::*;

use crate::bones::{Made, joaat, records};
use crate::garment::{BOX, BOX_WORDS, Geometry, HEADER, Model, POSITION, Packing, Piece, drawables};
use crate::mem::{bytes, pointer, read};
use crate::press::{Press, now};
use crate::shade;

/// Bone numbers and shares of a point, four and four more.
const BONES: [(u8, u8); 2] = [(20, 16), (21, 17)];
/// Below this share of clothing bones a piece lies on the skin like paint and counts as skin.
const CLOTH: f32 = 0.08;
/// Above this share of the body's shape bones a piece without clothing bones is skin, or as tight as skin.
const SKIN: f32 = 0.2;
/// A closed suit that also covers hands and legs hangs on those less, but by more than this.
const SUIT: f32 = 0.1;
/// As made, a garment this much further out than another at the chest is worn over it.
const OVER_TOP: f32 = 0.002;
/// With more points than this in front of the breasts a tight piece is kept over the skin there.
const CUPS: usize = 50;
/// More points than this mostly on fingers are hands.
const HANDS: usize = 100;

/// Room added to the box of a mesh. No point is moved further than `scene::MOST`.
const MARGIN: f32 = 0.16;
const LIFTED: f32 = 0.6;
const DOWN: f32 = 1.2;
/// Whether that is done at all.
pub static WIDE: AtomicBool = AtomicBool::new(true);

/// Times pressed skin is read again because it was pressed anew meanwhile.
const REREAD: usize = 8;

/// One mesh in the game's memory, and how to write its points.
#[derive(Clone, Debug)]
pub struct Part {
    pub at: Geometry,
    pub level: usize,
    /// The box ours are packed in: the game's own is as tight as the mesh, and points pushed out of it would be cut off.
    pub packing: Packing,
    /// The words of our box in the header, then those of the game.
    pub header: [[u64; BOX_WORDS]; 2],
    /// The game's own points, in the game's own box.
    pub own: Vec<u64>,
    /// Points the game moves by itself, on a coarse sheet named above the bone numbers.
    pub loose: Vec<bool>,
    /// Only seen from further away.
    pub far: bool,
    /// The names of the bones each point of it hangs on, for a mesh that only follows; empty where that is not known.
    pub hung: Vec<[(u32, f32); 8]>,
    /// Which way its points look, where the mesh has that the usual way.
    pub look: Option<Look>,
    /// The stream of the bone numbers where we take points from the game's sheet: where it is, as it was, and without the names
    /// of the sheet's corners for those points.
    pub taken: Option<(usize, Vec<u8>, Vec<u8>)>,
    /// `taken` only while a pair of shorts is on its way down or up: worn, they are as the game has them.
    pub while_slid: bool,
}

/// A garment that lies on the breasts is held by the game's own sheet to where they would be without us: points higher up than
/// this are taken from it. What hangs further down flutters on.
pub const TAKEN: f32 = 0.05;
/// Cloth from the chest that reaches below this hangs from her breasts, m over her waist.

/// The two streams the game lights a mesh by, see `shade`: where they are after `points`, and what was in them.
#[derive(Clone, Debug)]
pub struct Look {
    pub at: usize,
    pub words: Vec<u32>,
    /// Of the slopes, which not every mesh has: where, and all bytes.
    pub slopes: Option<(usize, Vec<u8>)>,
}

/// Level 0 of a drawable, all its meshes together, and the parts of every level.
#[derive(Clone, Debug, Default)]
pub struct Shape {
    pub made: Vec<V3>,
    pub tris: Vec<[u32; 3]>,
    /// Up to eight bones for each point: number in `names`, share.
    pub hang: Vec<[(u16, f32); 8]>,
    pub names: Vec<u32>,
    pub parts: Vec<Part>,
    /// Of each part: its points in the shape's own space.
    pub places: Vec<Vec<V3>>,
    /// How many of the parts make up `made`. The others show the same piece in more or less detail.
    pub main: usize,
    /// Points and faces of the near drawable, when `made` is not from that one: what is seen from close by.
    pub near: Option<Near>,
    /// Its drawables.
    pub drawables: Vec<usize>,
    /// Whether it runs across the gap between the breasts, by its shape alone. `None`: it doesn't cover them.
    pub across: Option<bool>,
    /// Her own trunk.
    pub trunk: bool,
    /// Her own skin from the waist down, and whether it is a part of her body at all.
    pub lower: bool,
    pub hers: bool,
    /// Tight too and lies over the breasts: it is kept over the skin.
    pub cups: bool,
    /// Some of it lies over the breasts, like an open jacket that is too narrow to cover them.
    pub chest: bool,
    /// In another size than made: `made` and `hang` as the game has them.
    pub own: Option<crate::size::Own>,
    /// How much each point goes with the skin under it, in a small size. Empty: none does.
    pub with_her: Vec<f32>,
    /// Its front was taken up further than its back ([`crate::fit::Fit::lifts_front`]).
    pub high: bool,
}

impl Shape {
    /// Whether it counts as skin and is moved all the same.
    pub fn moves(&self) -> bool {
        self.cups || self.across.is_some() || crate::sway::kind(self).is_some_and(|k| k.legs)
    }
}

/// The near drawable of a piece: its points, faces and bones, and which of the parts of the shape these are.
#[derive(Clone, Debug, Default)]
pub struct Near {
    pub made: Vec<V3>,
    pub tris: Vec<[u32; 3]>,
    pub hang: Vec<[(u16, f32); 8]>,
    pub names: Vec<u32>,
    pub parts: std::ops::Range<usize>,
    pub own: Option<crate::size::Own>,
}

/// One of a mesh's streams, `size` bytes a point.
pub(crate) fn stream(g: &Geometry, all: &[u8], slot: u8) -> Option<(Vec<u8>, usize)> {
    let s = g.streams.iter().find(|s| s.slot == slot)?;
    let (at, size) = (s.at as usize, s.size as usize);
    Some((all.get(at..at + size * g.count)?.to_vec(), size))
}

fn u32s(b: &[u8]) -> impl Iterator<Item = u32> + '_ {
    b.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap()))
}

/// Faces of a list of meshlets (as in JUNKYARD's part.py, GPL-3): groups of at most 128 points, a list of faces with
/// 7-bit numbers into the group, and the points of all groups.
pub(crate) fn faces(b: &[u8], points: usize) -> Option<Vec<[u32; 3]>> {
    let half = |o: usize| b.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let word = |o: usize| b.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let (groups, tris, refs) = (half(0)? as usize, word(4)? as usize, word(8)? as usize);
    let list = 12 + 16 * groups;
    let names = list.checked_add(tris.checked_mul(4)?)?;
    let wide = names + 2 * refs > b.len() || names + 4 * refs <= b.len() && (0..refs).all(|i| word(names + 4 * i).is_some_and(|v| (v as usize) < points));
    let point = |i: usize| {
        let v = if wide { word(names + 4 * i)? } else { u32::from(half(names + 2 * i)?) };
        (i < refs && (v as usize) < points).then_some(v)
    };
    // First point and first face of every group are 16-bit and run over.
    let (mut first, mut at) = (Vec::with_capacity(groups), (0usize, 0usize));
    for g in 0..groups {
        let next = |last: usize, low: u16| last + (low as usize).wrapping_sub(last) % 0x1_0000;
        at = (next(at.0, half(12 + 16 * g + 4)?), next(at.1, half(12 + 16 * g + 6)?));
        first.push(at);
    }
    let mut out = Vec::with_capacity(tris);
    let mut g = 0;
    for t in 0..tris {
        while g + 1 < groups && first[g + 1].1 <= t {
            g += 1;
        }
        let v = word(list + 4 * t)? as usize;
        let f = first.get(g)?.0;
        out.push([point(f + (v & 127))?, point(f + (v >> 7 & 127))?, point(f + (v >> 14 & 127))?]);
    }
    Some(out)
}

impl Look {
    fn read(g: &Geometry, all: &[u8]) -> Option<Look> {
        let s = g.streams.iter().find(|s| s.slot == shade::SLOT).filter(|s| s.format == shade::FORMAT && s.size == 4)?;
        let slopes = g.streams.iter().find(|s| s.slot == 33);
        let slopes = match slopes {
            None => None,
            Some(s) if s.size == 16 && s.format == 2 || s.size == 8 && s.format == 10 => Some((s.at as usize, stream(g, all, 33)?.0)),
            Some(_) => return None,
        };
        Some(Look { at: s.at as usize, words: u32s(&stream(g, all, shade::SLOT)?.0).collect(), slopes })
    }
}

impl Part {
    /// Takes the upper points from the game's sheet, to be moved by their bones and by us. `at`: its points as made.
    /// `from`: the points above this.
    fn take(&mut self, at: &[V3], from: f32) {
        let mine: Vec<bool> = self.loose.iter().zip(at).map(|(l, p)| *l && p.z > from).collect();
        let Some(s) = self.at.streams.iter().find(|s| s.slot == 20 && s.size == 16 && mine.contains(&true)) else { return };
        let Some(own) = bytes(self.at.points + s.at as usize, 16 * self.at.count) else { return };
        let mut ours = own.clone();
        for (b, _) in ours.chunks_exact_mut(16).zip(&mine).filter(|m| *m.1) {
            b.chunks_exact_mut(4).for_each(|w| (w[1], w[2], w[3]) = (w[1] & 0xF, 0, 0));
        }
        self.loose.iter_mut().zip(&mine).for_each(|(l, m)| *l &= !m);
        self.taken = Some((s.at as usize, own, ours));
    }

    /// What the game has from `BOX` on: its box and its points.
    pub fn as_was(&self) -> Vec<u64> {
        [&self.header[1], self.own.as_slice()].concat()
    }

    /// Whether any point is more than `most` metres away, of two lists as `Target::pack` makes them.
    pub fn differ(&self, a: &[u64], b: &[u64], most: f64) -> bool {
        let far = |a: u64, b: u64| {
            let (a, b) = (self.packing.unpack(a), self.packing.unpack(b));
            (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>() > most * most
        };
        a.iter().zip(b).skip(BOX_WORDS).any(|(a, b)| a != b && far(*a, *b))
    }

    /// Which points the game moves by itself, as it is now.
    pub fn loose_now(&self) -> Option<Vec<bool>> {
        let s = self.at.streams.iter().find(|s| s.slot == 20)?;
        if s.size != 16 {
            return Some(vec![false; self.at.count]);
        }
        let b = bytes(self.at.points + s.at as usize, 16 * self.at.count)?;
        Some(b.chunks_exact(16).map(|b| u32s(b).any(|v| v >> 12 != 0)).collect())
    }

    /// Its points as they are now, in the box they are in now.
    pub fn made_now(&self) -> Option<Vec<V3>> {
        let all = bytes(self.at.points, HEADER + 8 * self.at.count)?;
        let its = Packing::read(&all)?;
        Some(all[HEADER..].chunks_exact(8).map(|b| { let p = its.unpack(u64::from_le_bytes(b.try_into().unwrap())); v3(p[0] as f32, p[1] as f32, p[2] as f32) }).collect())
    }

    /// For what goes further than a contact ever moves it.
    fn more_room(&mut self, by: f32) {
        if WIDE.load(Relaxed) {
            self.packing = self.packing.wider(by);
            self.header[0] = self.packing.header(self.header[1]);
        }
    }

    fn read(g: &Geometry, level: usize, all: &[u8]) -> Option<(Part, Vec<V3>)> {
        let p = g.streams.iter().find(|s| s.slot == POSITION).filter(|s| s.at as usize == HEADER && s.size == 8)?;
        let its = Packing::read(all.get(..HEADER)?)?;
        let packing = its.wider(if WIDE.load(Relaxed) { MARGIN } else { 0.0 });
        let old: Vec<u64> = all[BOX..HEADER].chunks_exact(8).map(|b| u64::from_le_bytes(b.try_into().unwrap())).collect();
        let old: [u64; BOX_WORDS] = old.try_into().ok()?;
        let own: Vec<u64> = all.get(p.at as usize..)?.chunks_exact(8).take(g.count).map(|b| u64::from_le_bytes(b.try_into().unwrap())).collect();
        let loose = match stream(g, all, 20).filter(|_| cfg!(windows) || std::env::var("NOMARKS").is_err()) {
            Some((b, 16)) => u32s(&b).collect::<Vec<_>>().chunks_exact(4).map(|w| w.iter().any(|v| v >> 12 != 0)).collect(),
            _ => vec![false; g.count],
        };
        let at = own.iter().map(|q| { let p = its.unpack(*q); v3(p[0] as f32, p[1] as f32, p[2] as f32) }).collect();
        (own.len() == g.count).then_some((Part { at: g.clone(), level, packing, header: [packing.header(old), old], own, loose, far: level > 0, hung: Vec::new(), look: Look::read(g, all), taken: None, while_slid: false }, at))
    }
}

impl Worn {
    /// Reads the skin that is pressed once more, together with the press: both have to come from the same moment, and
    /// reading everything takes too long for that.
    pub fn press(&mut self) -> Arc<Press> {
        let mut press = now(&Arc::default());
        for _ in 0..REREAD {
            let mut from = 0;
            let found = self.skin.iter_mut().find_map(|s| {
                from = 0;
                let part = s.parts.iter().take(s.main).find(|p| p.at.points == press.points || { from += p.own.len(); false })?;
                Some((part.made_now()?, &mut s.made))
            });
            let Some((at, made)) = found else { break };
            made[from..from + at.len()].copy_from_slice(&at);
            let after = now(&press);
            if after == press {
                break;
            }
            press = after;
        }
        press
    }
}

/// The bones of each point of a mesh, by their place in its list, and the shares, together 1.
fn hung(g: &Geometry, all: &[u8]) -> Option<Vec<[(usize, f32); 8]>> {
    let mut hang = vec![[(0, 0.0f32); 8]; g.count];
    let mut any = false;
    for (set, (b, w)) in BONES.into_iter().enumerate() {
        let (Some((b, size)), Some((w, 4))) = (stream(g, all, b), stream(g, all, w)) else { continue };
        any = true;
        for (v, h) in hang.iter_mut().enumerate() {
            for k in 0..4 {
                let bone = match size {
                    16 => u32::from_le_bytes(b[16 * v + 4 * k..16 * v + 4 * k + 4].try_into().unwrap()) as usize & 0xFFF,
                    4 => b[4 * v + k] as usize,
                    _ => return None,
                };
                h[4 * set + k] = (bone, f32::from(w[4 * v + k]));
            }
        }
    }
    if !any { return None }
    for h in &mut hang {
        let sum: f32 = h.iter().map(|h| h.1).sum();
        if sum <= 0.0 { return None }
        h.iter_mut().for_each(|h| h.1 /= sum);
    }
    Some(hang)
}

impl Shape {
    /// A drawable's models. `None` when a mesh of its nearest level is not understood.
    pub fn read(models: &[Model]) -> Option<Shape> {
        let mut s = Shape::default();
        let mut number = HashMap::<u32, u16>::new();
        for m in models {
            for g in &m.geometries {
                let mut all = bytes(g.points, g.points_len)?;
                crate::recall::original(g.points, &mut all);
                let Some((mut part, at)) = Part::read(g, m.level, &all) else {
                    if m.level == 0 { return None } else { continue }
                };
                if m.level == 0 {
                    let from = s.made.len() as u32;
                    let mut hang = vec![[(0u16, 0.0f32); 8]; g.count];
                    let mine: Vec<u16> = m.bones.iter().map(|n| *number.entry(*n).or_insert_with(|| { s.names.push(*n); s.names.len() as u16 - 1 })).collect();
                    for (h, by) in hang.iter_mut().zip(hung(g, &all)?) { for (h, (b, w)) in h.iter_mut().zip(by).filter(|x| x.1.1 > 0.0) { *h = (*mine.get(b)?, w) } }
                    s.hang.extend(hang);
                    s.made.extend(&at);
                    s.tris.extend(faces(&crate::lid::as_made(g.meshlets, bytes(g.meshlets, g.meshlets_len)?), g.count)?.iter().map(|t| t.map(|v| v + from)));
                }
                // For a distance it hangs on other and fewer bones.
                if m.level > 0 {
                    part.hung = hung(g, &all).and_then(|all| all.into_iter().map(|h| {
                        let mut out = [(0, 0.0); 8];
                        for (o, h) in out.iter_mut().zip(h).filter(|x| x.1.1 > 0.0) { *o = (*m.bones.get(h.0)?, h.1) }
                        Some(out)
                    }).collect::<Option<Vec<_>>>()).unwrap_or_default();
                }
                s.main += usize::from(m.level == 0);
                s.parts.push(part);
                s.places.push(at);
            }
        }
        (!s.made.is_empty() && !s.tris.is_empty()).then_some(s)
    }

    /// How much of the shape hangs on bones for which `of` is true.
    pub fn share(&self, of: impl Fn(u32) -> bool) -> f32 {
        let on: Vec<bool> = self.names.iter().map(|n| of(*n)).collect();
        self.hang.iter().flatten().filter(|h| on[h.0 as usize]).map(|h| h.1).sum::<f32>() / self.made.len().max(1) as f32
    }
}

/// Shape bones of the body between neck, wrists and ankles. Clothes that hang on nothing else sit as tight as skin.
const BODY: [&str; 95] = [
    "L_Calf", "L_Thigh", "L_ThighInner", "L_Quadriceps", "L_Hamstrings", "R_Calf", "R_Thigh", "R_ThighInner", "R_Quadriceps",
    "R_Hamstrings", "pelvis", "L_Butt", "L_Pelvis", "pelvisFront", "pelvisRear", "pelvisRearLo", "R_Butt", "R_Pelvis",
    "Stomach_low", "Stomach_L_low", "Stomach_R_low", "Stomach_WeaponTuck", "L_Forearm", "L_Brachioradialis", "L_UpperArm",
    "L_BicepDefinition", "L_UpperArmLo", "L_DeltoidDefinition", "L_Tricep", "L_Bicep", "L_Clavicle", "L_Armpit",
    "L_DeltoidMid", "L_DeltoidBack", "L_DeltoidFront", "L_Trapezius", "L_Scapula", "L_Deltoid", "L_Trap", "R_Trap",
    "R_Forearm", "R_Brachioradialis", "R_UpperArm", "R_BicepDefinition", "R_UpperArmLo", "R_Bicep", "R_Tricep",
    "R_DeltoidDefinition", "R_Clavicle", "R_Armpit", "R_DeltoidMid", "R_DeltoidFront", "R_DeltoidBack", "R_Scapula",
    "R_Trapezius", "R_Deltoid", "Spine5", "L_Pectoralis", "L_PectoralisLo", "R_Pectoralis", "R_PectoralisLo", "RearSpine5",
    "Spine4", "L_Spine4", "R_Spine4", "L_Breast", "L_Bot_Breast", "L_Top_Breast", "Cleavage", "R_Breast", "R_Bot_Breast",
    "R_Top_Breast", "RearSpine4", "Spine3", "L_Spine3", "L_Spine3Pinch", "R_Spine3", "R_Spine3Pinch", "StomachUpper",
    "RearSpine3", "Spine2", "L_Spine2", "R_Spine2", "RearSpine2", "Spine1", "L_Spine1", "R_Spine1", "Stomach", "RearSpine1",
    "Spine0", "L_RearSpine0", "L_Spine0", "R_RearSpine0", "R_Spine0", "RearSpine0",
];

/// Bra bones follow the breast exactly, so what hangs on them is as tight as skin too.
const BRA: [&str; 10] = [
    "Breast01_C", "Breast02_C", "Breast02_I", "Breast02_O", "Breast03_C", "Breast03_I", "Breast03_O", "Breast04_C", "Breast04_I", "Strap01_C",
];

pub fn bra() -> Vec<u32> {
    BRA.iter().flat_map(|n| ["L", "R"].map(|s| joaat(&format!("GM_BRA_{s}_{n}")))).collect()
}

/// The stream of a mesh that only skin has.
pub(crate) const SKIN_ONLY: u8 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Is {
    Skin,
    Cloth,
    /// Hair, shoes, jewellery and the like.
    Other,
}

/// Everything worn that matters here.
#[derive(Clone, Debug, Default)]
pub struct Worn {
    /// An open garment over another whose front the game still moves: vi_body takes it from the game soon.
    pub soon: bool,
    pub skin: Vec<Shape>,
    pub cloth: Vec<Shape>,
    /// Parts of her body that nothing lies on, and what is worn that is left alone: only its shape as made.
    pub body: Vec<Shape>,
    pub others: Vec<(Vec<V3>, Vec<[u32; 3]>)>,
    /// Clothing bones as made. They come with the garments.
    pub bones: Vec<(u32, Made)>,
    pub said: Vec<String>,
}

/// The skeletons that come with a drawable: one of its own, and more in a list.
pub fn skeletons(drawable: usize) -> Vec<usize> {
    let n = read::<u32>(drawable + 0x9C).filter(|n| *n <= 32).unwrap_or(0) as usize;
    let list = pointer(drawable + 0xA0);
    let more = (0..n).filter_map(|i| pointer(list? + 8 * i));
    pointer(drawable + 0x18).into_iter().chain(more).collect()
}

fn own_bones(drawable: usize) -> Vec<(u32, Made)> {
    skeletons(drawable).into_iter().filter_map(|s| records(s, None)).flatten().collect()
}

/// A drawable of a piece. The game holds up to three, for near, middle and far, in words 6, 3 and 0 of the piece.
pub struct Found {
    pub piece: usize,
    pub word: usize,
    pub at: usize,
    pub models: Vec<Model>,
    pub bones: Vec<(u32, Made)>,
}

pub fn find(pieces: &[Piece]) -> Vec<Found> {
    let each: Vec<Vec<Found>> = pieces.par_iter().enumerate().map(|(i, piece)| {
        let mut out: Vec<Found> = Vec::new();
        for (w, &word) in piece.words.iter().enumerate() {
            for (_, at, models) in drawables(word) {
                if !out.iter().any(|f| f.at == at) {
                    out.push(Found { piece: i, word: w, at, models, bones: own_bones(at) });
                }
            }
        }
        out
    }).collect();
    // What two pieces lead to belongs to the first.
    let mut out: Vec<Found> = Vec::new();
    for f in each.into_iter().flatten() {
        if !out.iter().any(|o| o.at == f.at) { out.push(f) }
    }
    out
}

/// Whether these are a part of her body: only skin has this stream, which says how it takes on colour. No garment has it.
/// vi_body changes such a piece while it is worn, and for a moment the stream may be missing: what was hers once stays hers.
fn hers(group: &[Found]) -> bool {
    static KNOWN: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());
    let each: Vec<_> = group.iter().map(|f| {
        let all = || f.models.iter().flat_map(|m| &m.geometries);
        ((f.at, all().map(|g| g.count).sum()), all().any(|g| g.streams.iter().any(|s| s.slot == SKIN_ONLY)))
    }).collect();
    known_as_hers(&mut KNOWN.lock().unwrap(), &each)
}

/// Remembered is only what has the stream itself, never what came with it: while the game puts other clothes on, the word of
/// a piece may lead to something that names every drawable she wears, and her jacket was taken for skin from then on.
fn known_as_hers<K: PartialEq + Copy>(known: &mut Vec<K>, each: &[(K, bool)]) -> bool {
    for (k, _) in each.iter().filter(|e| e.1) {
        if !known.contains(k) { known.push(*k) }
    }
    each.iter().any(|(k, _)| known.contains(k))
}

/// Whether a point as made is in front of the breasts.
fn over(p: &V3) -> bool {
    p.y < -0.06 && p.x.abs() < 0.15 && (0.15..0.3).contains(&p.z)
}

/// How far off her skin the way out of tights is looked for.
const TIGHTS: f32 = 0.05;

/// Fishnets are made of two faces in every place, back to back, so that the net is seen from both sides. Which way is out could not
/// be told on them, and shorts over them were pulled into her. Only the faces that look away from her own skin count. What is
/// moved itself stays as it is.
fn one_sided(worn: &mut Worn) {
    let (mut made, mut tris) = (Vec::new(), Vec::new());
    for s in worn.skin.iter().chain(&worn.body).filter(|s| s.trunk || s.lower) {
        let from = made.len() as u32;
        made.extend(&s.made);
        tris.extend(s.tris.iter().map(|t| t.map(|v| v + from)));
    }
    if tris.is_empty() { return }
    let her = ogc::contact::Body::new(made.len(), &tris, &made);
    for s in worn.skin.iter_mut().filter(|s| !s.hers && !s.trunk && !s.moves()) {
        outside(&s.made, &mut s.tris, &her);
        if let Some(n) = &mut s.near { outside(&n.made, &mut n.tris, &her) }
    }
}

/// Of two faces back to back leaves out the one that looks at her.
fn outside(made: &[V3], tris: &mut Vec<[u32; 3]>, her: &ogc::contact::Body) {
    // Points of the same place are one. Turned so that the smallest comes first, a face and its back differ in the other two.
    let key = |v: u32| { let p = made[v as usize]; [p.x, p.y, p.z].map(|c| (c * 2e4).round() as i32) };
    let turned = |t: &[u32; 3]| { let k = t.map(key); let i = (0..3).min_by_key(|i| k[*i]).unwrap(); [k[i], k[(i + 1) % 3], k[(i + 2) % 3]] };
    let all: std::collections::HashSet<_> = tris.iter().map(turned).collect();
    tris.retain(|t| {
        let [a, b, c] = turned(t);
        if a == b || b == c || !all.contains(&[a, c, b]) { return true }
        let [a, b, c] = t.map(|v| made[v as usize]);
        her.nearest((a + b + c) / 3.0, TIGHTS).is_none_or(|(_, n, _)| (b - a).cross(c - a).dot(n) > 0.0)
    });
}

/// `on_person`: the bones of the person's own skeleton. Of each piece the middle drawable is the one worked with: the near
/// one has two to three times the points for the same shape. The others follow it.
///
/// What belongs to her body is only ever something to stay off, whatever it looks like: it is never moved.
pub fn read_worn(found: &[Found], on_person: &HashMap<u32, Made>) -> Worn {
    let body: Vec<u32> = BODY.iter().map(|n| joaat(&format!("BM_{n}"))).collect();
    let bra = bra();
    let mut out = Worn::default();
    let read: Vec<Option<Shape>> = found.par_iter().map(|f| Shape::read(&f.models)).collect();
    let mut read = read.into_iter();
    for group in found.chunk_by(|a, b| a.piece == b.piece) {
        let i = group[0].piece;
        let mut shapes: Vec<(&Found, Shape)> = group.iter().zip(read.by_ref()).filter_map(|(f, shape)| match shape {
            Some(s) => Some((f, s)),
            None => { out.said.push(format!("piece {i} at {:#x}: a mesh of another kind, left alone", f.at)); None }
        }).collect();
        let Some(best) = (0..shapes.len()).min_by_key(|&k| match shapes[k].0.word { 3 => 0, 6 => 1, _ => 2 }) else { continue };
        let (f, mut shape) = shapes.remove(best);
        // Clothing bones are the ones a garment brings along that the person does not have.
        let brought = |n: u32| !on_person.contains_key(&n) && !bra.contains(&n);
        let (cloth, skin) = (shape.share(brought), shape.share(|n| body.contains(&n) || bra.contains(&n)));
        let hers = hers(group);
        let is = if cloth >= CLOTH && !hers { Is::Cloth } else if skin >= SKIN { Is::Skin } else { Is::Other };
        // Her own trunk is closed too. It ends in hands and has no legs, which no suit does.
        let of = |names: Vec<String>| -> Vec<bool> { let all: Vec<u32> = names.iter().map(|n| joaat(n)).collect(); shape.names.iter().map(|n| all.contains(n)).collect() };
        let hand = of(["L", "R"].iter().flat_map(|s| (0..5).flat_map(move |f| (0..4).map(move |k| format!("SKEL_{s}_Finger{f}{k}")))).collect());
        let leg = of(["SKEL_L_Calf", "SKEL_R_Calf", "BM_L_Calf", "BM_R_Calf"].map(str::to_owned).to_vec());
        // Long sleeves hang on the fingers a little as well.
        let hands = shape.hang.iter().filter(|h| h.iter().filter(|h| hand[h.0 as usize]).map(|h| h.1).sum::<f32>() > 0.5).count() > HANDS;
        let legs = shape.hang.iter().flatten().any(|h| h.1 > 0.0 && leg[h.0 as usize]);
        shape.trunk = hands && !legs;
        (shape.lower, shape.hers) = (hers && legs && !hands, hers);
        shape.drawables = group.iter().map(|f| f.at).collect();
        if !hers && !shape.trunk && (is != Is::Other || skin > SUIT) {
            shape.across = crate::tent::across(&shape.made, &shape.tris);
        }
        // A towel is cloth however its mesh is rigged: taken for skin, each of its halves would lie around a breast of its own.
        let towel = !hers && crate::sway::kind(&shape).is_some_and(|k| k.press > 0.0);
        let is = if towel { Is::Cloth } else if is == Is::Other && shape.across.is_some() { Is::Skin } else { is };
        shape.chest = !hers && is != Is::Other && !shape.trunk && shape.made.iter().filter(|p| over(p)).count() > CUPS;
        shape.cups = shape.chest && is == Is::Skin;
        crate::bridge::note(&shape.drawables, shape.across.filter(|a| *a || crate::tent::between(&shape.made, &shape.tris)));
        crate::bridge::note_drape(&shape.drawables, towel);
        crate::bridge::note_taut(&shape.drawables, crate::tent::TAUT.contains(&[shape.made.len(), shape.tris.len()]));
        let loose = shape.parts[..shape.main].iter().flat_map(|p| &p.loose).filter(|l| **l).count();
        for (f, mut s) in shapes {
            if f.word == 6 {
                let from = shape.parts.len();
                shape.near = Some(Near { made: std::mem::take(&mut s.made), tris: std::mem::take(&mut s.tris), hang: std::mem::take(&mut s.hang), names: std::mem::take(&mut s.names), parts: from..from + s.main, own: None });
            }
            if f.word == 0 {
                s.parts.iter_mut().for_each(|p| p.far = true);
                let mut from = 0;
                for p in &mut s.parts[..s.main] {
                    p.hung = s.hang[from..from + p.own.len()].iter().map(|h| h.map(|h| if h.1 > 0.0 { (s.names[h.0 as usize], h.1) } else { (0, 0.0) })).collect();
                    from += p.own.len();
                }
            }
            shape.parts.extend(s.parts);
            shape.places.extend(s.places);
        }
        // What swings here does not also hang on the sheet.
        let kind = crate::sway::kind(&shape);
        let swings = kind.is_some();
        // Shorts travel from her hips to her ankles, further than any skirt.
        if kind.is_some_and(|k| k.lifts || k.off || k.legs) {
            let by = if kind.is_some_and(|k| k.legs) { DOWN } else { LIFTED };
            shape.parts.iter_mut().for_each(|p| p.more_room(by));
        }
        if kind.is_some_and(|k| k.legs) { shape.parts.iter_mut().for_each(|p| p.while_slid = true) }
        // From a distance too it has to go with every frame: what is late by a moment hangs where the cloth was then.
        if swings { shape.parts.iter_mut().for_each(|p| p.far = false) }
        if swings && (!shape.chest || kind.is_some_and(|k| k.press > 0.0)) {
            shape.parts.iter_mut().zip(&shape.places).for_each(|(p, at)| p.take(at, f32::MIN));
        } else if shape.across == Some(true) || shape.cups || !hers && !shape.trunk && is != Is::Other && (crate::size::chosen(&shape.drawables) != 1.0 || crate::size::tune(&shape.drawables).loosens()) {
            shape.parts.iter_mut().zip(&shape.places).for_each(|(p, at)| p.take(at, TAKEN));
        }
        out.said.push(format!(
            "piece {i} at {:#x} (word {}): {is:?}, {} points, {} faces, {} meshes and {} that follow, {:.0}% on clothing bones, {:.0}% on body bones, {loose} moved by the game, {} of these taken{}{}",
            f.at, f.word, shape.made.len(), shape.tris.len(), shape.main, shape.parts.len() - shape.main, cloth * 100.0, skin * 100.0, loose - shape.parts[..shape.main].iter().flat_map(|p| &p.loose).filter(|l| **l).count(), match shape.across { Some(a) => if a { ", across the gap" } else { ", not across the gap" }, None => "" },
            if hers { ", part of her body" } else { "" }
        ));
        match is {
            Is::Cloth => out.cloth.push(shape),
            Is::Skin => out.skin.push(shape),
            Is::Other if hers => { out.body.push(shape); continue }
            Is::Other => { out.others.push((shape.made, shape.tris)); continue }
        }
        out.bones.extend(group.iter().flat_map(|f| f.bones.iter().copied()));
    }
    one_sided(&mut out);
    // A vest that hangs on her breasts like a bra does is still no bra when there is another top under it.
    let chest = |s: &Shape, t: &Shape| crate::tent::further_out((&s.made, &s.tris), (&t.made, &t.tris)).is_some_and(|by| by > OVER_TOP);
    while let Some(i) = (0..out.skin.len()).find(|i| out.skin[*i].cups && out.cloth.iter().chain(&out.skin).any(|t| t.chest && !std::ptr::eq(t, &out.skin[*i]) && chest(&out.skin[*i], t))) {
        let mut s = out.skin.remove(i);
        s.cups = false;
        out.said.push(format!("the one with {} points lies over another top", s.made.len()));
        out.cloth.push(s);
    }
    // Over a top vi_body takes an open jacket from the game's sheet. Over bare skin nobody does, and the sheet holds its front to
    // where her breasts were as made. A blazer may be too narrow to count as covering them.
    let lies = |s: &Shape| s.across == Some(false) || s.across.is_none() && !s.trunk && s.parts[..s.main].iter().zip(&s.places).flat_map(|(p, at)| p.loose.iter().zip(at)).filter(|(l, p)| **l && over(p)).count() > CUPS;
    let mut chest: Vec<&mut Shape> = out.cloth.iter_mut().filter(|s| s.moves() || lies(s)).chain(out.skin.iter_mut().filter(|s| s.moves())).collect();
    let soon = chest.len() > 1 && chest.iter().any(|s| lies(s) && s.parts[..s.main].iter().any(|p| p.taken.is_none() && p.loose.iter().any(|l| *l)));
    if let [one] = chest.as_mut_slice() && lies(one) && one.parts.iter().all(|p| p.taken.is_none()) {
        let from = if crate::sway::kind(one).is_some() { f32::MIN } else { TAKEN };
        one.parts.iter_mut().zip(&one.places).for_each(|(p, at)| p.take(at, from));
        if one.parts.iter().any(|p| p.taken.is_some()) { out.said.push("open over bare skin: its front is taken from the game's sheet".into()) }
    }
    out.soon = soon;
    out
}

#[cfg(test)]
mod hers {
    use super::known_as_hers;

    #[test]
    fn a_jacket_read_together_with_her_skin_once_is_a_jacket_afterwards() {
        let mut known = Vec::new();
        assert!(!known_as_hers(&mut known, &[("jacket", false)]));
        assert!(known_as_hers(&mut known, &[("skin", true), ("jacket", false), ("shoe", false)]));
        assert!(!known_as_hers(&mut known, &[("jacket", false)]));
        assert!(!known_as_hers(&mut known, &[("shoe", false)]));
        assert!(known_as_hers(&mut known, &[("skin", false), ("skin from afar", false)]));
    }
}

#[cfg(test)]
mod one_sided {
    use super::*;

    /// A tube round her, and the same with a back to every face.
    fn tube(r: f32) -> (Vec<V3>, Vec<[u32; 3]>) {
        let made = (0..10).flat_map(|z| (0..36).map(move |i| { let a = (i as f32 * 10.0).to_radians(); v3(r * a.sin(), -r * a.cos(), z as f32 * 0.02) })).collect();
        let at = |i: u32, z: u32| z * 36 + i % 36;
        (made, (0..9).flat_map(|z| (0..36).flat_map(move |i| [[at(i, z), at(i + 1, z), at(i, z + 1)], [at(i + 1, z), at(i + 1, z + 1), at(i, z + 1)]])).collect())
    }

    fn both(tris: &[[u32; 3]], n: u32) -> Vec<[u32; 3]> { tris.iter().map(|t| t.map(|v| v + n)).map(|[a, b, c]| [a, c, b]).chain(tris.iter().copied()).collect() }

    #[test]
    fn of_fishnets_only_the_outside_counts() {
        let ((skin, skin_tris), (net, tris)) = (tube(0.15), tube(0.152));
        let n = net.len() as u32;
        // The back has points of its own.
        let twice = [net.clone(), net.clone()].concat();
        let mut worn = Worn::default();
        worn.skin.push(Shape { made: skin, tris: skin_tris, hers: true, lower: true, ..Default::default() });
        worn.skin.push(Shape { made: twice.clone(), tris: both(&tris, n), ..Default::default() });
        // A top that is moved itself.
        worn.skin.push(Shape { made: twice, tris: both(&tris, n), cups: true, ..Default::default() });
        one_sided(&mut worn);
        assert_eq!(worn.skin[1].tris, tris);
        assert_eq!(worn.skin[2].tris.len(), 2 * tris.len());
        let over = |s: &Shape| ogc::contact::Body::new(s.made.len(), &s.tris, &s.made).height(v3(0.0, -0.155, 0.09), 0.02).unwrap();
        assert!((over(&worn.skin[1]) - 0.003).abs() < 1e-3);
        // Tights with one side only stay as they are.
        let before = worn.skin[1].tris.clone();
        one_sided(&mut worn);
        assert_eq!(worn.skin[1].tris, before);
    }
}
