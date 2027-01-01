//! Cloth over a chest is one taut sheet from one breast to the other. In the game most tops hang on bones of the skin there and
//! sink in between, and closed one-pieces hang on nothing else. What lies between the breasts as made is laid out anew in every
//! pose: like an elastic sheet that is held by the cloth all around it, so that a print stays as it was made and nothing
//! bunches up, and never behind the straight line from the foremost cloth on one side to that on the other.
use std::ops::Range;

use ogc::math::V3;

use crate::bones::Aff;

/// The grid: cells of 8 mm, from her right to her left and from the waist to the neck.
pub(crate) const CELL: f32 = 0.008;
pub(crate) const LEFT: f32 = -0.20;
const LOW: f32 = 0.06;
pub(crate) const W: usize = 51;
pub(crate) const H: usize = 51;
/// Only what is made on the trunk: a sleeve in front of the chest is no part of it.
pub(crate) const TRUNK: f32 = 0.18;
/// A row without cloth this near the middle is open there.
const MIDDLE: f32 = 0.013;
/// Where the foremost cloth of a side is looked for.
const SIDE: [f32; 2] = [0.03, 0.17];
/// Cloth runs across the gap when, in most of the rows where it covers both breasts, there is some in the middle too. As made:
/// the breasts from here to there to the sides and up, how much of a row that is, the share of the rows, and their least number.
const BREASTS: [[f32; 2]; 2] = [[0.03, 0.10], [0.17, 0.30]];
const COVERS: f32 = 0.7;
const ACROSS: f32 = 0.7;
/// What goes on below them, here, is no bra: a neckline may be deeper there, and this share of the rows will do.
const BELLY: [f32; 2] = [0.11, 0.155];
const TOP: f32 = 0.45;
const ROWS: usize = 6;
/// Above the breasts, where only straps, sleeves and necklines are.
const STRAPS: [f32; 2] = [0.36, 0.44];
/// So many places of the grid two garments must share to be held against each other.
const BOTH: usize = 20;
/// Made further behind the garment's own front than this, a point is no part of the front.
const LINING: f32 = 0.012;
/// So much of that does not count, and at most so much is kept.
const THICK: f32 = 0.004;
/// What is laid out anew, as made: so far to both sides, and from the belly to the neck.
const SHEET: f32 = 0.085;
const UP: [f32; 2] = [0.11, 0.40];
/// Linings, seams and buttons go with the point of the sheet next to them, within this.
const NEXT: f32 = 0.025;
/// This near the middle, points of two halves that are made this close to each other hang together.
const MEET: [f32; 2] = [0.03, 0.006];
/// The sheet goes over from hanging free to lying on the line within this.
const SOFT: f32 = 0.008;
/// A point this far behind the foremost cloth around it is not in front in this pose, such as a hem below a breast that hangs
/// over it: it stays. A nearer one goes, and in between a part of the way.
const COVERED: [f32; 2] = [0.006, 0.018];
/// So far over the lowest point of a neckline its sides still hang on the line, less and less.
const OVER: f32 = 0.05;
/// So far over and under it they are laid out anew with it, or the neckline and the hem have a step there.
const ALONG: f32 = 0.024;
/// No point goes further.
const FARTHEST: f32 = 0.16;

/// A loose top hangs from where it is furthest forward: below that it goes back by no more than this share of the way down. All of
/// it so far to the sides, and less and less up to there. Only where the garment ends above the hips, as made: a long one lies on
/// her belly and is not looked into from below.
const BACK: f32 = 0.12;
/// What goes on down below the hips (towels, dresses, one-pieces) hangs from her breasts all across them, comes back to her
/// gently and then follows her: the angle, and so far to the sides.
const BACK_DRAPED: f32 = 0.3;
const ROUND: f32 = 0.13;
/// Cloth that spans a gap sags back by this much.
const SLACK: f32 = 0.006;
/// This far to the sides of her middle the top edge is made level.
const LEVEL: f32 = 0.15;
/// As made: how high the belly is where a stretched one-piece comes back to her.
const BELLY_AT: f32 = 0.04;
/// As made: from how low to how high a stretched one-piece is pulled tight.
const STRETCHED: [f32; 2] = [0.05, 0.21];
const WAIST_AT: f32 = 0.12;
/// As made: from how high up a stretched one-piece is slimmer at the sides: her waist below stays as it was.
const SLIM_FROM: f32 = 0.09;
/// So far round her, as an arc on a circle of `ROUND`, a stretched one-piece spans in front; from there to the sides less and less.
const TAUT_ROUND: [f32; 2] = [0.03, 0.09];
const ROUNDS_STRETCH: usize = 300;
/// So far to the sides of her middle a hanging garment is followed.
const DRAPED_WIDE: f32 = 0.30;
/// Down to here below her waist a garment is followed.
const DRAPED_LOW: f32 = -0.45;
/// Where the breasts may reach furthest out: over this height and so far from her middle. So much around it counts.
const APEX_FROM: f32 = 0.17;
const APEX_ACROSS: f32 = 0.12;
const APEX_BAND: f32 = 0.025;
/// Cloth spans hollows across of so many cells to each side.
const SPAN: usize = 14;
const HANGS: [f32; 2] = [0.11, 0.17];
const ENDS: [f32; 2] = [0.07, 0.02];

/// What is asked of a garment: to run straight from breast to breast, and how loose it is, from 0 to 1.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Rule {
    pub straight: bool,
    pub loose: f32,
    /// It hangs from her breasts all the way, wherever it ends.
    pub drapes: bool,
    /// Between her breasts it is pulled as tight as the string of a bikini top is ([`crate::cord`]): each row of it goes
    /// straight from where it lies furthest forward on one breast to the same on the other.
    pub taut: bool,
}

/// The garments that are pulled taut, by their points and faces: the game's Basic Swimsuit (user 2026-12-31, to try).
pub const TAUT: [[usize; 2]; 1] = [[2272, 2352]];
/// The rows that are, as made: from and to, and over what height that comes and goes.
const ROWS_TAUT: ([f32; 2], f32) = ([0.16, 0.34], 0.03);
/// So far in from each of the two places the breast goes over into the straight middle, so that no line shows between them.
const FEATHER: f32 = 0.035;

/// The part of one garment that lies over the front of the trunk.
struct Front {
    /// Which garment this is.
    piece: usize,
    /// All of its front, down to the hem: its points, them as made, and its faces.
    all: Vec<u32>,
    all_made: Vec<V3>,
    all_tris: Vec<[u32; 3]>,
    points: Vec<u32>,
    /// As made, to her left, up, forward.
    made: Vec<V3>,
    /// By number in `points`.
    tris: Vec<[u32; 3]>,
    /// How far behind the front of the garment each point stays. `None`: it is not on the front.
    behind: Vec<Option<f32>>,
    /// The points of the sheet, those that hold it, and for each of the first the shares of the second, one row after the other.
    sheet: Vec<u32>,
    rim: Vec<u32>,
    shares: Vec<f32>,
    /// Points that go with one of the sheet, by its place in `sheet`.
    with: Vec<(u32, u32)>,
    /// How much of it hangs free below the breasts when it is loose: a garment that ends high up does.
    short: f32,
}

pub struct Tent {
    /// The bone of the ribcage.
    pub chest: usize,
    fronts: Vec<Front>,
    /// By point, one more than the number of the garment whose sheet it is laid out in, or 0.
    laid: Vec<u16>,
    /// The same for the points that hang from her breasts.
    hung: Vec<u16>,
}

pub(crate) fn x_of(i: usize) -> f32 {
    LEFT + i as f32 * CELL
}

pub(crate) fn y_of(j: usize) -> f32 {
    LOW + j as f32 * CELL
}

/// To her left, up, forward.
pub(crate) fn seen(p: V3) -> V3 {
    V3 { x: p.x, y: p.z, z: -p.y }
}

pub fn numbered(tris: impl Iterator<Item = [u32; 3]>) -> (Vec<u32>, Vec<[u32; 3]>) {
    let (mut points, mut number) = (Vec::new(), std::collections::HashMap::new());
    let tris = tris.map(|t| t.map(|v| *number.entry(v).or_insert_with(|| { points.push(v); points.len() as u32 - 1 }))).collect();
    (points, tris)
}

/// By row, how much of the gap between the breasts a garment covers: all of it where it has cloth there as made, and over the
/// neckline less and less.
pub fn covers_gap(made: &[V3], tris: &[[u32; 3]]) -> Vec<f32> {
    let z = front(&made.iter().map(|p| seen(*p)).collect::<Vec<_>>(), tris);
    let mut left = 0.0f32;
    (0..H).map(|j| {
        let closed = (0..W).any(|i| x_of(i).abs() < MIDDLE && z[j * W + i].is_finite());
        left = if closed { 1.0 } else { (left - CELL / OVER).max(0.0) };
        left
    }).collect()
}

/// Whether there is cloth between the breasts at all, so that it could be drawn straight.
pub fn between(made: &[V3], tris: &[[u32; 3]]) -> bool {
    let z = front(&made.iter().map(|p| seen(*p)).collect::<Vec<_>>(), tris);
    let up = BREASTS[1];
    (0..H).filter(|j| (up[0]..up[1]).contains(&y_of(*j)) && (0..W).any(|i| x_of(i).abs() < MIDDLE && z[j * W + i].is_finite())).count() >= ROWS
}

/// Brings the skin (`p`, in a pose) forward to the straight line from breast to breast, by row as far as `across` says.
pub fn fill_gap(chest: &Aff, across: &[f32], p: &mut [V3], tris: &[[u32; 3]]) {
    let Some(back) = chest.inverse() else { return };
    let at: Vec<V3> = p.iter().map(|p| seen(back.point(*p))).collect();
    let Some(line) = Line::new(&at, tris) else { return };
    for (p, at) in p.iter_mut().zip(&at) {
        let (j, b) = Line::row(at.y);
        let by = line.gap(*at) * (across[j] * (1.0 - b) + across[j + 1] * b);
        if by > 0.0 && by.is_finite() && at.z > 0.0 {
            *p = *p + chest.way(V3 { x: 0.0, y: -by, z: 0.0 });
        }
    }
}

/// How much further out one garment lies than another at the front of the chest, as made, where both have cloth.
pub fn further_out(a: (&[V3], &[[u32; 3]]), b: (&[V3], &[[u32; 3]])) -> Option<f32> {
    let [a, b] = [a, b].map(|(made, tris)| front(&made.iter().map(|p| seen(*p)).collect::<Vec<_>>(), tris));
    let mut by: Vec<f32> = a.iter().zip(&b).map(|(a, b)| a - b).filter(|d| d.is_finite()).collect();
    by.sort_unstable_by(f32::total_cmp);
    (by.len() >= BOTH).then(|| by[by.len() / 2])
}

/// Whether a garment runs across the gap between the breasts, by its shape as made alone. `None`: it doesn't cover them.
pub fn across(made: &[V3], tris: &[[u32; 3]]) -> Option<bool> {
    let z = front(&made.iter().map(|p| seen(*p)).collect::<Vec<_>>(), tris);
    let [side, up] = BREASTS;
    let (mut rows, mut across) = (0, 0);
    let covers = |j: usize, s: f32| {
        let is = |i: usize| z[j * W + i].is_finite();
        let all: Vec<bool> = (0..W).filter(|i| (side[0]..side[1]).contains(&(x_of(*i) * s))).map(is).collect(); all.iter().filter(|a| **a).count() as f32 >= COVERS * all.len() as f32
    };
    let within = |up: [f32; 2]| (0..H).filter(move |j| (up[0]..up[1]).contains(&y_of(*j)));
    for j in within(up) {
        if covers(j, 1.0) && covers(j, -1.0) {
            rows += 1;
            across += usize::from((0..W).any(|i| x_of(i).abs() < MIDDLE && z[j * W + i].is_finite()));
        }
    }
    let top = within(BELLY).any(|j| covers(j, 1.0) && covers(j, -1.0));
    // What no strap holds up is held by its own pull around her: a band, however low it is cut in the middle.
    let band = !within(STRAPS).any(|j| (0..W).any(|i| z[j * W + i].is_finite()));
    (rows >= ROWS).then(|| band && across > 0 || across as f32 >= if top { TOP } else { ACROSS } * rows as f32)
}

/// An elastic net that is held at some of its points: which others hang on those, and by which shares, row by row. `ties`:
/// between two points, with how strong it pulls. `up`: how high each point is.
fn net(up: &[f32], free: &[bool], ties: &std::collections::BTreeMap<(u32, u32), f32>) -> (Vec<u32>, Vec<u32>, Vec<f32>) {
    let n = up.len();
    let mut near: Vec<Vec<(u32, f64)>> = vec![Vec::new(); n];
    for (&(a, b), &w) in ties {
        near[a as usize].push((b, f64::from(w)));
        near[b as usize].push((a, f64::from(w)));
    }
    // Only what hangs together with a held point.
    let mut rim: Vec<u32> = (0..n as u32).filter(|v| !free[*v as usize] && near[*v as usize].iter().any(|o| free[o.0 as usize])).collect();
    let (mut place, mut sheet, mut next) = (vec![usize::MAX; n], Vec::new(), rim.clone());
    while let Some(v) = next.pop() {
        for (o, _) in &near[v as usize] {
            if free[*o as usize] && place[*o as usize] == usize::MAX {
                place[*o as usize] = 0;
                sheet.push(*o);
                next.push(*o);
            }
        }
    }
    // Row by row, so that what hangs together is close together in the list.
    sheet.sort_unstable_by(|a, b| up[*a as usize].total_cmp(&up[*b as usize]));
    rim.sort_unstable();
    sheet.iter().enumerate().for_each(|(k, v)| place[*v as usize] = k);
    rim.iter().enumerate().for_each(|(k, v)| place[*v as usize] = k);
    // Every free point is at the mean of those it is tied to: solved for all held points at once (Cholesky).
    let (m, r) = (sheet.len(), rim.len());
    let (mut a, mut b) = (vec![0.0f64; m * m], vec![0.0f64; m * r]);
    for (k, v) in sheet.iter().enumerate() {
        for (o, w) in &near[*v as usize] {
            a[k * m + k] += w;
            if free[*o as usize] { a[k * m + place[*o as usize]] -= w } else { b[k * r + place[*o as usize]] += w }
        }
    }
    let first: Vec<usize> = (0..m).map(|k| a[k * m..k * m + k].iter().position(|x| *x != 0.0).unwrap_or(k)).collect();
    for k in 0..m {
        let (done, rest) = a.split_at_mut(k * m);
        let row = &mut rest[..m];
        for j in first[k]..k {
            let (other, from) = (&done[j * m..j * m + m], first[k].max(first[j]));
            let sum: f64 = row[from..j.max(from)].iter().zip(&other[from..j.max(from)]).map(|(x, y)| x * y).sum();
            row[j] = (row[j] - sum) / other[j];
        }
        row[k] = (row[k] - row[..k].iter().map(|x| x * x).sum::<f64>()).max(1e-12).sqrt();
        let (done, rest) = b.split_at_mut(k * r);
        let mine = &mut rest[..r];
        for (j, l) in row[..k].iter().enumerate().filter(|l| *l.1 != 0.0) {
            mine.iter_mut().zip(&done[j * r..]).for_each(|(x, y)| *x -= l * y);
        }
        mine.iter_mut().for_each(|x| *x /= row[k]);
    }
    for k in (0..m).rev() {
        let (rest, done) = b.split_at_mut((k + 1) * r);
        let mine = &mut rest[k * r..];
        for j in k + 1..m {
            let l = a[j * m + k];
            if first[j] <= k && l != 0.0 {
                mine.iter_mut().zip(&done[(j - k - 1) * r..]).for_each(|(x, y)| *x -= l * y);
            }
        }
        mine.iter_mut().for_each(|x| *x /= a[k * m + k]);
    }
    (sheet, rim, b.into_iter().map(|x| x as f32).collect())
}

impl Tent {
    /// `of`: the points of each garment that may run straight across, and its number.
    pub fn new(chest: usize, made: &[V3], tris: &[[u32; 3]], of: &[(Range<usize>, usize)]) -> Tent {
        let (made_as, tris_of) = (made, tris);
        let on = |v: u32| { let p = made[v as usize]; p.x.abs() < TRUNK && p.y < 0.02 && p.z > 0.0 && p.z < 0.5 };
        let fronts = of.iter().filter_map(|(mine, piece)| {
            let mut number = std::collections::HashMap::new();
            let mut points = Vec::new();
            let tris: Vec<[u32; 3]> = tris.iter().filter(|t| mine.contains(&(t[0] as usize)) && t.iter().all(|v| on(*v)))
                .map(|t| t.map(|v| *number.entry(v).or_insert_with(|| { points.push(v); points.len() as u32 - 1 }))).collect();
            let at: Vec<V3> = points.iter().map(|v| made[*v as usize]).collect();
            if tris.is_empty() {
                return None;
            }
            let made: Vec<V3> = at.iter().map(|p| seen(*p)).collect();
            let low = |v: u32| { let p = made_as[v as usize]; p.x.abs() < DRAPED_WIDE && p.y < 0.02 && p.z > DRAPED_LOW && p.z < 0.5 };
            let (all, all_tris) = numbered(tris_of.iter().filter(|t| mine.contains(&(t[0] as usize)) && t.iter().all(|v| low(*v))).copied());
            let all_made: Vec<V3> = all.iter().map(|v| seen(made_as[*v as usize])).collect();
            let z = front(&made, &tris);
            let behind: Vec<Option<f32>> = made.iter().map(|p| {
                let by = next_to(&z, *p) - p.z;
                (by < LINING && p.z > 0.02 && p.x.abs() < 0.16).then(|| (by - THICK).clamp(0.0, THICK))
            }).collect();
            // Beside a neckline there is nothing to be straight with: straps stay.
            let closed: Vec<bool> = (0..H).map(|j| (0..W).any(|i| x_of(i).abs() < MIDDLE && z[j * W + i].is_finite())).collect();
            // A hem ends between two rows: the one next to it counts.
            let closed_at = |y: f32| { let at = ((y - LOW) / CELL).clamp(0.0, (H - 1) as f32); closed[at.floor() as usize] || closed[at.ceil() as usize] };
            let inside = |p: &V3| p.x.abs() < SHEET && (UP[0]..UP[1]).contains(&p.y) && (closed_at(p.y) || closed_at(p.y - ALONG) || closed_at(p.y + ALONG));
            let free: Vec<bool> = made.iter().zip(&behind).map(|(p, b)| b.is_some() && inside(p)).collect();
            let mut ties = std::collections::BTreeMap::new();
            for t in &tris {
                for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    if behind[a as usize].is_some() && behind[b as usize].is_some() {
                        ties.insert((a.min(b), a.max(b)), 1.0 / (made[a as usize] - made[b as usize]).norm().max(1e-3));
                    }
                }
            }
            // Two halves that meet in the middle, buttoned or laid over each other, stay together.
            let mut meet: Vec<u32> = (0..points.len() as u32).filter(|v| behind[*v as usize].is_some() && made[*v as usize].x.abs() < MEET[0] && inside(&made[*v as usize])).collect();
            meet.sort_unstable_by(|a, b| made[*a as usize].y.total_cmp(&made[*b as usize].y));
            for (k, a) in meet.iter().enumerate() {
                for b in meet[k + 1..].iter().take_while(|b| made[**b as usize].y - made[*a as usize].y < MEET[1]) {
                    let far = (made[*a as usize] - made[*b as usize]).norm();
                    if far < MEET[1] { ties.entry((*a.min(b), *a.max(b))).or_insert(1.0 / far.max(1e-3)); }
                }
            }
            let (sheet, rim, shares) = net(&made.iter().map(|p| p.y).collect::<Vec<_>>(), &free, &ties);
            let mut in_sheet = vec![false; points.len()];
            sheet.iter().for_each(|v| in_sheet[*v as usize] = true);
            let with = (0..points.len() as u32).filter(|v| !in_sheet[*v as usize] && inside(&made[*v as usize]) && made[*v as usize].z > 0.02).filter_map(|v| {
                let far = |o: &u32| (made[*o as usize] - made[v as usize]).norm();
                let (k, o) = sheet.iter().enumerate().min_by(|a, b| far(a.1).total_cmp(&far(b.1)))?;
                (far(o) < NEXT).then_some((v, k as u32))
            }).collect();
            let low = made.iter().filter(|p| p.x.abs() < HANGS[0] && p.z > 0.02).map(|p| p.y).fold(f32::INFINITY, f32::min);
            let short = ((low - ENDS[1]) / (ENDS[0] - ENDS[1])).clamp(0.0, 1.0);
            Some(Front { all, all_made, all_tris, piece: *piece, short, made, points, tris, behind, sheet, rim, shares, with })
        }).collect::<Vec<Front>>();
        let mut laid = vec![0; made.len()];
        for f in &fronts {
            f.sheet.iter().chain(f.with.iter().map(|w| &w.0)).for_each(|v| laid[f.points[*v as usize] as usize] = f.piece as u16 + 1);
        }
        let mut hung = vec![0; made.len()];
        for f in &fronts {
            f.all.iter().zip(&f.all_made).filter(|p| p.1.y < APEX_FROM && p.1.z > 0.0).for_each(|p| hung[*p.0 as usize] = f.piece as u16 + 1);
        }
        Tent { chest, fronts, laid, hung }
    }

    /// Whether a point is of a garment that is stretched: it goes far on purpose and is not to be taken for torn.
    pub fn is_stretched(&self, v: usize, on: &[Rule]) -> bool {
        self.fronts.iter().any(|f| on.get(f.piece).is_some_and(|r| r.straight && r.taut) && f.all.contains(&(v as u32)))
    }

    /// Whether a point lies in a sheet that is laid out anew. `on`: which garments are to.
    pub fn is_laid(&self, v: usize, on: &[Rule]) -> bool {
        let by = |all: &[u16], does: fn(&Rule) -> bool| all.get(v).is_some_and(|p| *p > 0 && on.get(*p as usize - 1).is_some_and(does));
        by(&self.laid, |r| r.straight) || by(&self.hung, |r| r.drapes)
    }

    /// The points this is about.
    pub fn points(&self) -> impl Iterator<Item = u32> + '_ {
        self.fronts.iter().flat_map(|f| f.points.iter().chain(&f.all).copied())
    }

    /// Pulls the taut garments straight between the breasts. Like a string ([`crate::cord`]) this is the last thing done to
    /// them: what evens out and lines them would take them off the line again. `x`: the points in the pose.
    pub fn pull(&self, chest: &Aff, on: &[Rule], x: &mut [V3]) {
        let Some(back) = chest.inverse() else { return };
        for f in self.fronts.iter().filter(|f| on.get(f.piece).is_some_and(|r| r.straight && r.taut)) {
            let p: Vec<V3> = f.points.iter().map(|v| seen(back.point(x[*v as usize]))).collect();
            let mut to = p.clone();
            f.taut(&mut to);
            f.fill(&mut to);
            for ((v, p), to) in f.points.iter().zip(&p).zip(&to).filter(|v| v.0.1 != v.1 && v.1.is_finite()) {
                let d = *to - *p;
                let d = d * (FARTHEST / d.norm().max(FARTHEST));
                x[*v as usize] = x[*v as usize] + chest.way(V3 { x: d.x, y: -d.z, z: d.y });
            }
        }
    }

    /// The way each point is to go, into `out`. `m`: from the shape as made to the pose, by bone. `at`: where a point is.
    /// `on`: which garments are to.
    pub fn lift(&self, m: &[Aff], on: &[Rule], at: impl Fn(usize) -> V3, out: &mut [V3]) {
        let Some(back) = m[self.chest].inverse() else { return };
        for f in &self.fronts {
            let (rule, loose) = (on[f.piece], if on[f.piece].drapes { 1.0 } else { on[f.piece].loose * f.short });
            if !rule.straight && loose <= 0.0 {
                continue;
            }
            let p: Vec<V3> = f.points.iter().map(|v| seen(back.point(at(*v as usize)))).collect();
            let mut to = p.clone();
            if rule.straight { f.straight(&p, &mut to) }
            if !on[f.piece].drapes && loose > 0.0 { hang(loose, &f.tris, &mut to) }
            for ((v, p), to) in f.points.iter().zip(&p).zip(&to).filter(|v| v.0.1 != v.1) {
                let d = *to - *p;
                if d.is_finite() {
                    let d = d * (FARTHEST / d.norm().max(FARTHEST));
                    out[*v as usize] = m[self.chest].way(V3 { x: d.x, y: -d.z, z: d.y });
                }
            }
            if !on[f.piece].drapes && !rule.taut { continue }
            // From where the sheet between the breasts leaves them, down to the hem.
            let was: Vec<V3> = f.all.iter().map(|v| seen(back.point(at(*v as usize)))).collect();
            let mut hangs = was.clone();
            let laid: std::collections::HashMap<u32, V3> = f.points.iter().copied().zip(to.iter().copied()).collect();
            f.all.iter().zip(&mut hangs).for_each(|(v, p)| if let Some(to) = laid.get(v) { *p = *to });
            let laid_out = hangs.clone();
            drape(&f.all_made, &f.all_tris, &mut hangs, rule.taut);
            if rule.taut { stretch(&f.all_made, &f.all_tris, &was, &mut hangs) }
            for (((v, was), to), from) in f.all.iter().zip(&was).zip(&hangs).zip(&laid_out) {
                let d = *to - *was;
                if (*to != *from) && d.is_finite() {
                    let d = d * (FARTHEST / d.norm().max(FARTHEST));
                    out[*v as usize] = m[self.chest].way(V3 { x: d.x, y: -d.z, z: d.y });
                }
            }
        }
    }
}

impl Front {
    /// Lays the sheet out anew between the breasts. `p`: where the points are, `out`: where they go.
    fn straight(&self, p: &[V3], out: &mut [V3]) {
        let Some(line) = Line::new(p, &self.tris) else { return };
        // Around the sheet cloth only comes forward.
        let ahead: Vec<f32> = p.iter().zip(&self.behind).map(|(p, behind)| behind.map_or(0.0, |b| line.forward(*p, b))).collect();
        ahead.iter().zip(&self.behind).zip(&mut *out).filter(|a| a.0.1.is_some()).for_each(|((z, _), out)| out.z += z);
        // To the side and up each point of the rim takes along the way it went since it was made, forward its place.
        let held: Vec<V3> = self.rim.iter().map(|v| { let (p, made) = (p[*v as usize], self.made[*v as usize]); V3 { x: p.x - made.x, y: p.y - made.y, z: p.z + ahead[*v as usize] } }).collect();
        let ways: Vec<V3> = self.sheet.iter().zip(self.shares.chunks_exact(self.rim.len().max(1))).map(|(v, shares)| {
            let made = self.made[*v as usize];
            let mut to = V3 { x: made.x, y: made.y, z: 0.0 };
            held.iter().zip(shares).for_each(|(h, s)| to = to + *h * *s);
            let line = line.at(to.x, to.y) - self.behind[*v as usize].unwrap_or(0.0);
            let near = (SOFT - (line - to.z).abs()).max(0.0);
            to.z = to.z.max(line) + near * near / (4.0 * SOFT);
            to - p[*v as usize]
        }).collect();
        self.sheet.iter().zip(&ways).for_each(|(v, d)| out[*v as usize] = p[*v as usize] + *d);
        self.with.iter().for_each(|(v, k)| out[*v as usize] = p[*v as usize] + ways[*k as usize]);
    }

    /// Pulls each row straight from one breast to the other, backwards as much as forwards.
    /// Fills a dent left between her breasts by the stretching: these points only come forward.
    fn fill(&self, out: &mut [V3]) {
        let mut at = std::collections::HashMap::new();
        let one: Vec<usize> = self.made.iter().enumerate().map(|(i, p)| *at.entry([p.x, p.y, p.z].map(|v| (v * 1000.0).round() as i32)).or_insert(i)).collect();
        let mut next = vec![Vec::new(); out.len()];
        for t in &self.tris {
            let t = t.map(|v| one[v as usize]);
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                if a != b && !next[a].contains(&b) { next[a].push(b); next[b].push(a) }
            }
        }
        let dent: Vec<usize> = (0..out.len()).filter(|&i| one[i] == i && next[i].len() > 3 && self.made[i].x.abs() < 0.055 && (0.17..0.26).contains(&self.made[i].y)).collect();
        let mut q = out.to_vec();
        for _ in 0..80 {
            let had = q.clone();
            for &i in &dent {
                let mean = next[i].iter().fold(V3::ZERO, |a, &n| a + had[n]) * (1.0 / next[i].len() as f32);
                if mean.z > had[i].z { q[i] = had[i] + (mean - had[i]) * 0.7 }
            }
        }
        for i in 0..out.len() {
            if q[one[i]].is_finite() { out[i] = out[i] + (q[one[i]] - out[one[i]]) }
        }
    }

    fn taut(&self, out: &mut [V3]) {
        let ([low, high], fade) = ROWS_TAUT;
        let rows = ((high - low) / CELL) as usize + 1;
        // By row and side, the place (to her left, forward) where the front reaches furthest.
        let ends: Vec<Option<[(f32, f32); 2]>> = (0..rows).map(|j| {
            let y = low + j as f32 * CELL;
            let end = |side: f32| self.made.iter().zip(&self.behind).zip(&*out)
                .filter(|((m, b), _)| b.is_some() && (m.y - y).abs() <= CELL && (SIDE[0]..SIDE[1]).contains(&(m.x * side)))
                .map(|((_, b), p)| (p.x, p.z + b.unwrap_or(0.0)))
                .max_by(|a, b| a.1.total_cmp(&b.1));
            Some([end(-1.0)?, end(1.0)?])
        }).collect();
        // Over the rows next to each as well, so that no step is left between them.
        let even: Vec<Option<[(f32, f32); 2]>> = (0..rows).map(|j| {
            let near: Vec<[(f32, f32); 2]> = ends[j.saturating_sub(2)..(j + 3).min(rows)].iter().flatten().copied().collect();
            let mean = |s: usize| { let n = near.len().max(1) as f32; let (x, z) = near.iter().fold((0.0, 0.0), |a, e| (a.0 + e[s].0, a.1 + e[s].1)); (x / n, z / n) };
            ends[j].map(|_| [mean(0), mean(1)])
        }).collect();
        // What each row lacks to the line is found on a grid over the garment as made, evened out, and all of its front goes
        // by that, linings and seams with it: points moved each on its own left a step along a seam (user 2026-12-31).
        const WIDE: usize = 41;
        let x_at = |i: usize| (i as f32 - (WIDE / 2) as f32) * CELL;
        let cell = |m: &V3| (((m.x / CELL).round() as isize + (WIDE / 2) as isize), ((m.y - low) / CELL).round() as isize);
        // By cell, the place of the point furthest forward.
        let mut front: Vec<Option<(f32, f32)>> = vec![None; WIDE * rows];
        for ((made, behind), p) in self.made.iter().zip(&self.behind).zip(&*out) {
            let Some(behind) = behind else { continue };
            let (i, j) = cell(made);
            if i < 0 || i >= WIDE as isize || j < 0 || j >= rows as isize { continue }
            let at = &mut front[j as usize * WIDE + i as usize];
            if at.is_none_or(|a| a.1 < p.z + behind) { *at = Some((p.x, p.z + behind)) }
        }
        // A cell with only a turned-in edge in it says nothing about where the front is: the furthest forward beside it counts.
        let near: Vec<Option<(f32, f32)>> = (0..WIDE * rows).map(|k| {
            let at = front[k]?;
            let (i, j) = (k % WIDE, k / WIDE);
            let mut z = at.1;
            for b in j.saturating_sub(1)..(j + 2).min(rows) {
                for a in i.saturating_sub(1)..(i + 2).min(WIDE) {
                    if let Some(other) = front[b * WIDE + a] { z = z.max(other.1) }
                }
            }
            Some((at.0, z))
        }).collect();
        let mut lacks = vec![0.0f32; WIDE * rows];
        for j in 0..rows {
            let Some([(x0, z0), (x1, z1)]) = even[j] else { continue };
            if (x1 - x0).abs() < 0.02 { continue }
            let y = low + j as f32 * CELL;
            let by = smooth(((y - low).min(high - y)) / fade);
            let row = &near[j * WIDE..(j + 1) * WIDE];
            let mut depth: Vec<f32> = row.iter().map(|c| c.map_or(f32::NAN, |c| c.1)).collect();
            let mut across: Vec<f32> = row.iter().map(|c| c.map_or(f32::NAN, |c| c.0)).collect();
            fill(&mut depth);
            fill(&mut across);
            for i in 0..WIDE {
                let x = across[i];
                let inside = (x - x0.min(x1)).min(x0.max(x1) - x);
                if !inside.is_finite() || x_at(i).abs() >= SIDE[1] { continue }
                let line = z0 + (z1 - z0) * (x - x0) / (x1 - x0);
                lacks[j * WIDE + i] = (line - depth[i]) * by * smooth(inside / FEATHER);
            }
        }
        for _ in 0..2 {
            for row in lacks.chunks_exact_mut(WIDE) {
                let v = spread(row);
                row.copy_from_slice(&v);
            }
            for i in 0..WIDE {
                let column: Vec<f32> = (0..rows).map(|j| lacks[j * WIDE + i]).collect();
                for (j, v) in spread(&column).into_iter().enumerate() { lacks[j * WIDE + i] = v }
            }
        }
        for (made, p) in self.made.iter().zip(out) {
            let (a, b) = ((made.x / CELL + (WIDE / 2) as f32), (made.y - low) / CELL);
            if made.z <= 0.02 || a < 0.0 || a >= (WIDE - 1) as f32 || b < 0.0 || b >= (rows - 1) as f32 { continue }
            let (i, j, s, t) = (a as usize, b as usize, a.fract(), b.fract());
            let on = |j: usize| lacks[j * WIDE + i] * (1.0 - s) + lacks[j * WIDE + i + 1] * s;
            p.z += on(j) * (1.0 - t) + on(j + 1) * t;
        }
    }
}

/// Lets the front of a loose top hang from where it is furthest forward, instead of in under the breasts.
fn hang(loose: f32, tris: &[[u32; 3]], p: &mut [V3]) {
    let z = front(p, tris);
    let mut by = vec![0.0f32; W * H];
    for i in 0..W {
        let share = loose * (1.0 - ((x_of(i).abs() - HANGS[0]) / (HANGS[1] - HANGS[0])).clamp(0.0, 1.0));
        let (mut line, mut last) = (f32::NEG_INFINITY, 0.0);
        for j in (0..H).rev() {
            let k = j * W + i;
            // Below the hem as at the hem: it lies in between two rows.
            if z[k].is_finite() {
                line = (line - CELL * BACK).max(z[k]);
                last = (line - z[k]) * share;
            }
            by[k] = last;
        }
    }
    for row in by.chunks_exact_mut(W) {
        let v = even(&even(row, &[0.25]), &[0.25]);
        row.copy_from_slice(&v);
    }
    for p in p.iter_mut().filter(|p| p.z > 0.0 && p.x.abs() < HANGS[1]) {
        let ((j, b), x) = (Line::row(p.y), ((p.x - LEFT) / CELL).clamp(0.0, W as f32 - 1.001));
        let (i, a) = (x as usize, x.fract());
        let on = |j: usize| by[j * W + i] * (1.0 - a) + by[j * W + i + 1] * a;
        p.z += on(j) * (1.0 - b) + on(j + 1) * b;
    }
}

/// Lays all below the breasts as cloth that hangs from them. It goes round her upright middle line, so their sides count as
/// much as their front: at each angle it is taut from where they reach furthest out over whatever else stands out below
/// (belly, hips) down to the hem, and no further in than `BACK_DRAPED` allows. Heights are spread evenly between there and
/// the hem, which takes out the folds her breasts put in under them. Above, the top edge is made level.
/// `taut`: a stretched one-piece: straight from her breasts to her belly and nothing below that, and its top edge stays.
/// Below the widest part of her breasts a stretched one-piece is pulled tight like rubber, so no corner is left hanging:
/// each point goes to the middle of its neighbours, but never nearer her middle line than the cloth lay before (`under`).
fn stretch(made: &[V3], tris: &[[u32; 3]], under: &[V3], p: &mut [V3]) {
    let around = |p: V3| V3 { x: p.x.atan2(p.z) * ROUND, y: p.y, z: p.x.hypot(p.z) };
    let under_at = under;
    let under: Vec<V3> = under.iter().map(|p| around(*p)).collect();
    let mut floor = raster(&under, tris, LOW, H);
    // The cloth before lay in her folds: what holds the stretched cloth out is drawn taut from her waist up, so it takes none of them along.
    {
        let from = 0.07f32;
        for i in 0..W {
            let mut hull: Vec<(usize, f32)> = Vec::new();
            for c in (0..H).filter(|j| LOW + *j as f32 * CELL >= from).map(|j| (j, floor[j * W + i])).filter(|c| c.1.is_finite()) {
                while let [.., a, b] = hull[..] {
                    if (b.0 as f32 - a.0 as f32) * (c.1 - a.1) - (b.1 - a.1) * (c.0 as f32 - a.0 as f32) < 0.0 { break }
                    hull.pop();
                }
                hull.push(c);
            }
            for s in hull.windows(2) {
                for j in s[0].0..=s[1].0 { floor[j * W + i] = s[0].1 + (s[1].1 - s[0].1) * (j - s[0].0) as f32 / (s[1].0 - s[0].0) as f32 }
            }
        }
        for row in floor.chunks_exact_mut(W) {
            let had = row.to_vec();
            for i in 2..W - 2 {
                let near: Vec<f32> = had[i - 2..i + 3].iter().copied().filter(|v| v.is_finite()).collect();
                if had[i].is_finite() { row[i] = near.iter().sum::<f32>() / near.len() as f32 }
            }
        }
    }
    // Points made at one place are one: seams would open otherwise.
    let mut at = std::collections::HashMap::new();
    let one: Vec<usize> = made.iter().enumerate().map(|(i, p)| *at.entry([p.x, p.y, p.z].map(|v| (v * 1000.0).round() as i32)).or_insert(i)).collect();
    let mut edges = std::collections::HashMap::<(usize, usize), u32>::new();
    for t in tris {
        let t = t.map(|v| one[v as usize]);
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            if a != b { *edges.entry((a.min(b), a.max(b))).or_default() += 1 }
        }
    }
    // An open edge, such as around a leg, stays where it is.
    let mut next = vec![Vec::new(); p.len()];
    let mut open = vec![false; p.len()];
    for (&(a, b), &n) in &edges {
        next[a].push(b);
        next[b].push(a);
        if n == 1 { open[a] = true; open[b] = true }
    }
    let free: Vec<usize> = (0..p.len()).filter(|&i| one[i] == i && !open[i] && next[i].len() > 2 && {
        // To her belly in front, only to her waist at the sides: her waist stays as narrow as it is.
        let side = ((around(p[i]).x.abs() - TAUT_ROUND[0]) / (TAUT_ROUND[1] - TAUT_ROUND[0])).clamp(0.0, 1.0);
        (STRETCHED[0] + (WAIST_AT - STRETCHED[0]) * side..STRETCHED[1]).contains(&made[i].y)
    }).collect();
    let mut q = p.to_vec();
    for _ in 0..ROUNDS_STRETCH {
        for &i in &free {
            let mean = next[i].iter().fold(V3::ZERO, |a, &n| a + q[n]) * (1.0 / next[i].len() as f32);
            let mut to = around(q[i] + (mean - q[i]) * 1.5);
            let least = next_to(&floor, to);
            if least.is_finite() { to.z = to.z.max(least) }
            let angle = to.x / ROUND;
            q[i] = V3 { x: to.z * angle.sin(), y: to.y, z: to.z * angle.cos() };
        }
    }
    // Last, the ridge where the pulled part meets what was not pulled is rounded off.
    let ridge: Vec<usize> = (0..p.len()).filter(|&i| one[i] == i && !open[i] && next[i].len() > 2 && (0.10..0.26).contains(&made[i].y) && !(made[i].x.abs() < 0.05 && made[i].y > 0.16)).collect();
    for _ in 0..30 {
        let had = q.clone();
        for &i in &ridge {
            let mean = next[i].iter().fold(V3::ZERO, |a, &n| a + had[n]) * (1.0 / next[i].len() as f32);
            q[i] = had[i] + (mean - had[i]) * 0.5;
            let mut to = around(q[i]);
            let least = next_to(&floor, to);
            if least.is_finite() { to.z = to.z.max(least) }
            let angle = to.x / ROUND;
            q[i] = V3 { x: to.z * angle.sin(), y: to.y, z: to.z * angle.cos() };
        }
    }
    // A little slimmer: sideways some of the way back to where the cloth lay, evened so that none of its folds come along.
    let mut back: Vec<f32> = (0..p.len()).map(|i| {
        let d = under_at[i].x * under_at[i].z.signum().max(0.0) - q[one[i]].x;
        if under_at[i].x.abs() < q[one[i]].x.abs() && d.is_finite() && (0.03..0.24).contains(&made[i].y) { under_at[i].x - q[one[i]].x } else { 0.0 }
    }).collect();
    for _ in 0..20 {
        let had = back.clone();
        for i in (0..p.len()).filter(|&i| one[i] == i && !next[i].is_empty()) {
            back[i] = (had[i] + next[i].iter().map(|&n| had[n]).sum::<f32>() / next[i].len() as f32) * 0.5;
        }
    }
    // Her waist stays as it was: all of it only from just under her breasts.
    for i in 0..p.len() { if one[i] == i { let t = ((made[i].y - SLIM_FROM) / 0.05).clamp(0.0, 1.0); q[i].x += back[i] * t * t * (3.0 - 2.0 * t) } }
    for i in 0..p.len() {
        if q[one[i]].is_finite() { p[i] = q[one[i]] }
    }
}
fn drape(made: &[V3], tris: &[[u32; 3]], p: &mut [V3], taut: bool) {
    let rows = ((LOW - DRAPED_LOW) / CELL) as usize + H;
    let height = |j: usize| DRAPED_LOW + j as f32 * CELL;
    // Across as the arc on a circle of `ROUND`, up as it is, out as the distance from the middle line.
    let around = |p: V3| V3 { x: p.x.atan2(p.z) * ROUND, y: p.y, z: p.x.hypot(p.z) };
    let q: Vec<V3> = p.iter().map(|p| around(*p)).collect();
    let z = raster(&q, tris, DRAPED_LOW, rows);
    // In each direction, where her breasts reach furthest out, and how high that is.
    let top: Vec<Option<(f32, f32)>> = (0..W).map(|i| (0..rows).filter(|j| height(*j) > APEX_FROM && z[j * W + i].is_finite()).map(|j| (z[j * W + i], height(j))).max_by(|a, b| a.0.total_cmp(&b.0))).collect();
    // Only between and around them: the highest of the middle, and off to the sides what each direction has.
    let Some(apex) = (0..W).filter(|i| x_of(*i).abs() < APEX_ACROSS).filter_map(|i| top[i]).max_by(|a, b| a.0.total_cmp(&b.0)).map(|t| t.1) else { return };
    let apexes: Vec<f32> = (0..W).map(|i| {
        let near: Vec<f32> = top[i.saturating_sub(3)..(i + 4).min(W)].iter().flatten().map(|t| t.1.min(apex + APEX_BAND)).collect();
        if near.is_empty() { apex } else { near.iter().sum::<f32>() / near.len() as f32 }
    }).collect();
    // A stretched one ends its straight way on her belly: from the crotch it would stand off her all the way up.
    let foot = if taut {
        let mut all: Vec<f32> = made.iter().zip(&*p).filter(|c| c.0.z > 0.0 && (c.0.y - BELLY_AT).abs() < 0.015).map(|c| c.1.y).collect();
        all.sort_by(f32::total_cmp);
        all.get(all.len() / 2).copied().unwrap_or(f32::NEG_INFINITY)
    } else { f32::NEG_INFINITY };
    let mut lines = vec![f32::NEG_INFINITY; W * rows];
    for i in 0..W {
        // The upper hull of the profile, from the hem up.
        let mut hull: Vec<(f32, f32)> = Vec::new();
        for c in (0..rows).filter(|j| height(*j) <= apexes[i] + CELL && height(*j) >= foot).map(|j| (height(j), z[j * W + i])).filter(|c| c.1.is_finite()) {
            while let [.., a, b] = hull[..] {
                if (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0) < 0.0 { break }
                hull.pop();
            }
            hull.push(c);
        }
        for s in hull.windows(2) {
            for j in (0..rows).filter(|j| (s[0].0..=s[1].0).contains(&height(*j))) {
                lines[j * W + i] = s[0].1 + (s[1].1 - s[0].1) * (height(j) - s[0].0) / (s[1].0 - s[0].0);
            }
        }
        if let Some(top) = hull.last().filter(|_| !taut) {
            (0..rows).filter(|j| (hull[0].0..=top.0).contains(&height(*j))).for_each(|j| lines[j * W + i] = lines[j * W + i].max(top.1 - (top.0 - height(j)) * BACK_DRAPED));
        }
    }
    for row in lines.chunks_exact_mut(W) {
        // Across, it spans from breast to breast.
        let had = row.to_vec();
        for i in 0..W {
            let around = |d: std::ops::Range<usize>| d.map(|k| had[k]).fold(f32::NEG_INFINITY, f32::max);
            let (left, right) = (around(i.saturating_sub(SPAN)..i + 1), around(i..(i + SPAN + 1).min(W)));
            row[i] = had[i].max(left.min(right) - SLACK);
        }
        for _ in 0..3 {
            let had = row.to_vec();
            for i in 1..W - 1 {
                if had[i - 1].is_finite() && had[i + 1].is_finite() { row[i] = had[i].max((had[i - 1] + 2.0 * had[i] + had[i + 1]) / 4.0) }
            }
        }
    }
    // How high the hem and the widest part are now, against how high they were made.
    let hem = made.iter().filter(|m| m.z > 0.0).map(|m| m.y).fold(f32::INFINITY, f32::min);
    let now_at = |y: f32| {
        let mut all: Vec<f32> = made.iter().zip(&*p).filter(|c| c.0.z > 0.0 && (c.0.y - y).abs() < 0.015).map(|c| c.1.y).collect();
        all.sort_by(f32::total_cmp);
        all.get(all.len() / 2).copied()
    };
    // A stretched one is laid out evenly from her belly up, not from its hem.
    let hem = if taut { BELLY_AT - 0.01 } else { hem };
    let (Some(low), Some(high)) = (now_at(hem + 0.01), now_at(apex)) else { return };
    let soft = |from: f32, to: f32, x: f32| { let x = ((x - from) / (to - from)).clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) };
    // The top edge in front: how high it is in each strip across, and the level it is brought to.
    let strip = |x: f32| ((x - LEFT) / (CELL * 4.0)).round().clamp(0.0, (W / 4) as f32) as usize;
    let mut edge = vec![f32::NEG_INFINITY; W / 4 + 1];
    for (m, p) in made.iter().zip(&*p).filter(|c| c.0.z > 0.0 && c.0.y > apex && c.0.x.abs() < LEVEL) {
        edge[strip(m.x)] = edge[strip(m.x)].max(p.y);
    }
    let mut level: Vec<f32> = edge.iter().copied().filter(|e| e.is_finite()).collect();
    level.sort_by(f32::total_cmp);
    let level = level.get(level.len() / 2).copied();
    for (p, m) in p.iter_mut().zip(made) {
        if m.z <= 0.0 { continue }
        if let Some(level) = level.filter(|_| m.y > apex && !taut) {
            let at = edge[strip(m.x)];
            if at.is_finite() {
                p.y += (level - at) * soft(at - 0.07, at, p.y) * (1.0 - soft(LEVEL - 0.03, LEVEL, m.x.abs()));
            }
        }
        let q = around(*p);
        let x = ((q.x - LEFT) / CELL).clamp(0.0, W as f32 - 1.001);
        let (i, a) = (x as usize, x.fract());
        let apex_here = apexes[i] * (1.0 - a) + apexes[i + 1] * a;
        let w = soft(apex_here + 2.0 * CELL, apex_here - CELL, m.y) * (1.0 - if taut { soft(TAUT_ROUND[0], TAUT_ROUND[1], q.x.abs()) } else { soft(ROUND * 1.25, ROUND * 1.5, q.x.abs()) });
        // Below the belly it goes back to where it lay.
        let w = if taut { w * soft(BELLY_AT - 0.03, BELLY_AT + 0.02, m.y) } else { w };
        if w <= 0.0 { continue }
        let up = low + (m.y - hem - 0.01) * (high - low) / (apex - hem - 0.01);
        let y = (((up - DRAPED_LOW) / CELL).clamp(0.0, rows as f32 - 1.001)).max(0.0);
        let (j, b) = (y as usize, y.fract());
        let at = |j: usize| { let (l, r) = (lines[j * W + i], lines[j * W + i + 1]); if l.is_finite() && r.is_finite() { l * (1.0 - a) + r * a } else { l.max(r) } };
        let (under, over) = (at(j), at(j + 1));
        let line = if under.is_finite() && over.is_finite() { under * (1.0 - b) + over * b } else { under.max(over) };
        if !line.is_finite() { continue }
        let out = line.max(q.z);
        let angle = q.x / ROUND;
        *p = *p + (V3 { x: out * angle.sin(), y: up, z: out * angle.cos() } - *p) * w;
    }
}

/// The foremost cloth at each place of the grid. In between two points it goes
/// on evenly, so that nothing jumps when the cloth moves a little.
pub(crate) fn front(p: &[V3], tris: &[[u32; 3]]) -> Vec<f32> {
    raster(p, tris, LOW, H)
}

fn raster(p: &[V3], tris: &[[u32; 3]], low: f32, rows_in: usize) -> Vec<f32> {
    let mut z = vec![f32::NAN; W * rows_in];
    for t in tris {
        let [a, b, c] = t.map(|v| p[v as usize]);
        if a.z.min(b.z).min(c.z) < -0.02 {
            continue;
        }
        let cells = |lo: f32, hi: f32, from: f32, n: usize| ((lo - from) / CELL).ceil().max(0.0) as usize..(((hi - from) / CELL).floor() + 1.0).clamp(0.0, n as f32) as usize;
        let (cols, rows) = (cells(a.x.min(b.x).min(c.x), a.x.max(b.x).max(c.x), LEFT, W), cells(a.y.min(b.y).min(c.y), a.y.max(b.y).max(c.y), low, rows_in));
        let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        for i in cols {
            let x = x_of(i);
            if area.abs() < 1e-12 {
                continue;
            }
            for j in rows.clone() {
                let y = low + j as f32 * CELL;
                let v = ((x - a.x) * (c.y - a.y) - (y - a.y) * (c.x - a.x)) / area;
                let w = ((b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x)) / area;
                if v >= -1e-4 && w >= -1e-4 && v + w <= 1.0002 {
                    let at = a.z + (b.z - a.z) * v + (c.z - a.z) * w;
                    let old = &mut z[j * W + i];
                    if at > 0.0 && !(*old >= at) {
                        *old = at;
                    }
                }
            }
        }
    }
    z
}

/// The front next to a point. At a hem or a neckline the nearest place of the grid may lie beyond the edge.
fn next_to(z: &[f32], p: V3) -> f32 {
    let at = |v: f32, from: f32, n: usize| ((v - from) / CELL).clamp(0.0, (n - 1) as f32);
    let (x, y) = (at(p.x, LEFT, W), at(p.y, LOW, H));
    let (cols, rows) = ((x.round() as usize).saturating_sub(1)..(x.round() as usize + 2).min(W), (y.round() as usize).saturating_sub(1)..(y.round() as usize + 2).min(H));
    let far = |(i, j): (usize, usize)| (i as f32 - x).powi(2) + (j as f32 - y).powi(2);
    rows.flat_map(|j| cols.clone().map(move |i| (i, j))).filter(|(i, j)| z[j * W + i].is_finite())
        .min_by(|a, b| far(*a).total_cmp(&far(*b))).map_or(f32::NAN, |(i, j)| z[j * W + i])
}

/// The straight line from one side to the other: how far forward at each place of the grid.
struct Line {
    to: Vec<f32>,
    /// The least far forward of the foremost cloth at each place and those next to it.
    front: Vec<f32>,
    /// By row, where the foremost cloth of both sides is.
    crest: [Vec<f32>; 2],
}

/// A row of values evened out.
fn spread(all: &[f32]) -> Vec<f32> {
    even(all, &[0.25])
}

/// From 0 to 1, level at both ends.
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Fills in what is not known between and beyond the known values.
pub(crate) fn fill(all: &mut [f32]) {
    let known: Vec<usize> = (0..all.len()).filter(|i| all[*i].is_finite()).collect();
    let (Some(&first), Some(&last)) = (known.first(), known.last()) else { return };
    let ends = (all[first], all[last]);
    all[..first].fill(ends.0);
    all[last..].fill(ends.1);
    for w in known.windows(2) {
        let (a, b) = (all[w[0]], all[w[1]]);
        (w[0]..w[1]).for_each(|i| all[i] = a + (b - a) * (i - w[0]) as f32 / (w[1] - w[0]) as f32);
    }
}

/// Evens out a row of values; `near`: the shares of those 1, 2... away.
pub(crate) fn even(all: &[f32], near: &[f32]) -> Vec<f32> {
    let last = all.len() as isize - 1;
    let own = 1.0 - 2.0 * near.iter().sum::<f32>();
    (0..=last).map(|i| own * all[i as usize] + near.iter().enumerate().map(|(k, w)| { let k = k as isize + 1; w * (all[(i - k).max(0) as usize] + all[(i + k).min(last) as usize]) }).sum::<f32>()).collect()
}

impl Line {
    fn new(p: &[V3], tris: &[[u32; 3]]) -> Option<Line> {
        let z = front(p, tris);
        let mut to = vec![f32::NAN; W * H];
        let mut crest = [vec![f32::NAN; H], vec![f32::NAN; H]];
        for j in 0..H {
            let row = &z[j * W..(j + 1) * W];
            let known: Vec<usize> = (0..W).filter(|&i| row[i].is_finite() && x_of(i).abs() < SIDE[1]).collect();
            if known.len() < 8 || !known.iter().any(|&i| x_of(i).abs() < MIDDLE) || known.iter().filter(|&&i| x_of(i).abs() > 0.05).count() < 4 {
                // Open there, as beside a neckline: no line, all stays where it is.
                if known.len() >= 2 {
                    to[j * W..(j + 1) * W].copy_from_slice(row);
                    fill(&mut to[j * W..(j + 1) * W]);
                }
                continue;
            }
            let mut z: Vec<f32> = (0..W).map(|i| if x_of(i).abs() < SIDE[1] { row[i] } else { f32::NAN }).collect();
            fill(&mut z);
            let side = |side: f32| {
                let on: Vec<usize> = (0..W).filter(|&i| x_of(i) * side > SIDE[0] && x_of(i).abs() < SIDE[1]).collect();
                let best = on.iter().copied().max_by(|a, b| z[*a].total_cmp(&z[*b])).unwrap_or(W / 2);
                // As a mean over all that is about as far forward, so that it does not jump from cell to cell.
                let (sum, all) = on.iter().fold((0.0, 0.0), |(s, n), &i| { let w = (z[i] - z[best] + 0.005).max(0.0); (s + w * x_of(i), n + w) });
                (best, sum / all)
            };
            let ((l, at_l), (r, at_r)) = (side(-1.0), side(1.0));
            (crest[0][j], crest[1][j]) = (at_l, at_r);
            // The line around the front of what lies between the two.
            let mut line: Vec<usize> = Vec::new();
            for i in l..=r {
                while let [.., a, b] = line[..] {
                    if (b - a) as f32 * (z[i] - z[a]) - (z[b] - z[a]) * (i - a) as f32 >= 0.0 { line.pop(); } else { break }
                }
                line.push(i);
            }
            to[j * W..(j + 1) * W].copy_from_slice(&z);
            for w in line.windows(2) {
                (w[0]..=w[1]).for_each(|i| to[j * W + i] = z[w[0]] + (z[w[1]] - z[w[0]]) * (i - w[0]) as f32 / (w[1] - w[0]) as f32);
            }
        }
        if crest[0].iter().filter(|c| c.is_finite()).count() < 4 {
            return None;
        }
        for c in &mut crest {
            fill(c);
            *c = even(c, &[0.176, 0.121, 0.065, 0.027, 0.009]);
        }
        // Up and down, then across.
        for i in 0..W {
            let mut c: Vec<f32> = (0..H).map(|j| to[j * W + i]).collect();
            fill(&mut c);
            even(&c, &[0.228, 0.022]).into_iter().enumerate().for_each(|(j, v)| to[j * W + i] = v);
        }
        for row in to.chunks_exact_mut(W) {
            let v = even(row, &[0.107]);
            row.copy_from_slice(&v);
        }
        let near = (0..W * H).map(|k| {
            let (i, j) = (k % W, k / W);
            let (rows, cols) = (j.saturating_sub(1)..(j + 2).min(H), i.saturating_sub(1)..(i + 2).min(W));
            rows.flat_map(|j| cols.clone().map(move |i| j * W + i)).map(|k| z[k]).fold(f32::NAN, f32::min)
        }).collect();
        Some(Line { to, front: near, crest })
    }

    fn row(y: f32) -> (usize, f32) {
        let y = ((y - LOW) / CELL).clamp(0.0, H as f32 - 1.001);
        (y as usize, y.fract())
    }

    /// How far forward the line is at a place.
    fn at(&self, x: f32, y: f32) -> f32 {
        let ((j, b), x) = (Line::row(y), ((x - LEFT) / CELL).clamp(0.0, W as f32 - 1.001));
        let (i, a) = (x as usize, x.fract());
        let on = |j: usize| self.to[j * W + i] * (1.0 - a) + self.to[j * W + i + 1] * a;
        on(j) * (1.0 - b) + on(j + 1) * b
    }

    /// How far behind the line a point between the breasts is.
    fn gap(&self, p: V3) -> f32 {
        let (j, b) = Line::row(p.y);
        let [l, r] = [0, 1].map(|k| self.crest[k][j] * (1.0 - b) + self.crest[k][j + 1] * b);
        if p.x > l && p.x < r && p.y > LOW { (self.at(p.x, p.y) - p.z).max(0.0) } else { 0.0 }
    }

    /// How far a point at `p` comes forward to it.
    fn forward(&self, p: V3, behind: f32) -> f32 {
        let (j, b) = Line::row(p.y);
        let [l, r] = [0, 1].map(|k| self.crest[k][j] * (1.0 - b) + self.crest[k][j + 1] * b);
        let cell = |v: f32, from: f32, n: usize| (((v - from) / CELL).clamp(0.0, n as f32 - 1.0)).round() as usize;
        let covered = self.front[cell(p.y, LOW, H) * W + cell(p.x, LEFT, W)] - p.z;
        let share = 1.0 - ((covered - COVERED[0]) / (COVERED[1] - COVERED[0])).clamp(0.0, 1.0);
        if p.x > l && p.x < r && p.y > LOW { (self.at(p.x, p.y) - behind - p.z).max(0.0) * share } else { 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bones::Trs;
    use ogc::math::v3;

    /// A front from side to side and from 10 to 40 cm, `deep` at each place; without faces in the middle when `open`.
    fn sheet(open: bool, deep: impl Fn(f32, f32) -> f32) -> (Vec<V3>, Vec<[u32; 3]>) {
        let at = (0..31 * 31).map(|k| { let (x, z) = ((k % 31) as f32 * 0.01 - 0.15, 0.1 + (k / 31) as f32 * 0.01); v3(x, -deep(x, z), z) }).collect();
        let tris = (0..900).filter(|i| !open || !(12..18).contains(&(i % 30))).flat_map(|i| { let a = i / 30 * 31 + i % 30; [[a, a + 1, a + 31], [a + 1, a + 32, a + 31]] }).collect();
        (at, tris)
    }

    /// Two round hills 8 cm from the middle, 25 cm up.
    fn hills(x: f32, z: f32) -> f32 {
        0.1 + 0.08 * (-((x.abs() - 0.08).powi(2) + (z - 0.25).powi(2)) / 0.004).exp()
    }

    fn lifted(open: bool, on: bool) -> (Vec<V3>, Vec<V3>) {
        let (made, tris) = sheet(open, hills);
        let t = Tent::new(0, &made, &tris, &[(0..made.len(), 0)]);
        // Turned and moved: the same comes out.
        let m = [Trs { q: [0.0, 0.0, 0.6, 0.8], t: v3(1.0, 2.0, 3.0), s: v3(1.0, 1.0, 1.0) }.matrix()];
        let mut out = vec![V3::ZERO; made.len()];
        t.lift(&m, &[Rule { straight: on, ..Default::default() }], |v| m[0].point(made[v]), &mut out);
        out.iter_mut().for_each(|o| *o = m[0].undo_way(*o).unwrap());
        (made, out)
    }

    #[test]
    fn cloth_between_two_hills_comes_forward_to_the_line_and_no_further() {
        let (made, by) = lifted(false, true);
        let at = |x: i32, z: i32| ((z - 10) * 31 + x + 15) as usize;
        let mid = at(0, 25);
        assert!((-made[mid].y - by[mid].y - 0.18).abs() < 0.004, "{:?}", by[mid]);
        assert!(by[at(8, 25)].norm() < 0.004 && by[at(15, 25)].norm() < 0.002, "{:?} {:?}", by[at(8, 25)], by[at(15, 25)]);
        assert!(by[at(0, 10)].norm() < 1e-3);
        // Never far past the line.
        assert!(made.iter().zip(&by).all(|(p, b)| -p.y - b.y < 0.184));
        // Flat from one hill to the other.
        let row: Vec<f32> = (-7..=7).map(|x| -made[at(x, 25)].y - by[at(x, 25)].y).collect();
        assert!(row.windows(3).all(|w| (w[0] - 2.0 * w[1] + w[2]).abs() < 0.002), "{row:?}");
    }

    #[test]
    fn a_taut_front_goes_straight_from_one_hill_to_the_other_and_takes_back_what_stands_out() {
        // As above, with a ridge in the middle that stands forward of the line.
        let ridge = |x: f32, z: f32| hills(x, z) + if x.abs() < 0.015 { 0.22 } else { 0.0 };
        let (made, tris) = sheet(false, ridge);
        let t = Tent::new(0, &made, &tris, &[(0..made.len(), 0)]);
        let m = [Trs { q: [0.0, 0.0, 0.0, 1.0], t: V3::ZERO, s: v3(1.0, 1.0, 1.0) }.matrix()];
        let mid = ((25 - 10) * 31 + 15) as usize;
        let forward = |taut: bool| {
            let on = [Rule { straight: true, taut, ..Default::default() }];
            let mut by = vec![V3::ZERO; made.len()];
            t.lift(&m, &on, |v| made[v], &mut by);
            let mut x: Vec<V3> = made.iter().zip(&by).map(|(p, by)| *p + *by).collect();
            t.pull(&m[0], &on, &mut x);
            -x[mid].y
        };
        assert!(forward(false) > forward(true) + 0.02, "{} {}", forward(false), forward(true));
    }

    #[test]
    fn what_the_user_switched_off_is_left_alone() {
        assert!(lifted(false, false).1.iter().all(|b| *b == V3::ZERO));
    }

    #[test]
    fn a_front_is_across_when_it_has_cloth_between_the_breasts() {
        let of = |open: bool| { let (made, tris) = sheet(open, hills); across(&made, &tris) };
        assert_eq!((of(false), of(true)), (Some(true), Some(false)));
        // Trousers end below them.
        let (mut made, tris) = sheet(false, hills);
        made.iter_mut().for_each(|p| p.z -= 0.3);
        assert_eq!(across(&made, &tris), None);
    }

    #[test]
    fn a_loose_front_hangs_from_the_breasts_and_a_tight_one_goes_in_below_them() {
        let (made, tris) = sheet(false, hills);
        let t = Tent::new(0, &made, &tris, &[(0..made.len(), 0)]);
        let m = [Trs { q: [0.0, 0.0, 0.0, 1.0], t: V3::ZERO, s: v3(1.0, 1.0, 1.0) }.matrix()];
        let hung = |loose: f32| { let mut out = vec![V3::ZERO; made.len()]; t.lift(&m, &[Rule { straight: false, loose, ..Default::default() }], |v| made[v], &mut out); out };
        assert!(hung(0.0).iter().all(|d| *d == V3::ZERO));
        // Below the breast, 8 cm to the side and 13 cm up; the breast itself; and far to the side.
        let (by, at) = (hung(1.0), |x: i32, z: i32| ((z - 10) * 31 + x + 15) as usize);
        assert!(-by[at(8, 13)].y > 0.04, "{:?}", by[at(8, 13)]);
        assert!(by[at(8, 26)].norm() < 0.004);
        assert!(by[at(15, 13)].norm() < -by[at(8, 13)].y);
    }

    #[test]
    fn a_hem_between_two_rows_of_the_grid_is_laid_out_too() {
        let (made, tris) = sheet(false, hills);
        let t = Tent::new(0, &made, &tris, &[(0..made.len(), 0)]);
        // The lowest row above the belly in the middle, and the neckline.
        assert!([12, 38, 39].iter().all(|z| t.is_laid(((z - 10) * 31 + 15) as usize, &[Rule { straight: true, ..Default::default() }])));
        assert!(!t.is_laid((3 * 31 + 15) as usize, &[Rule::default()]));
    }
}
