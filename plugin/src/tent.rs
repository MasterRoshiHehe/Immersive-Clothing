//! Cloth over a chest goes straight from one breast to the other. High up most tops hang on bones of the skin there and sink
//! in between, and closed one-pieces hang on nothing else. Looked at from the front in the space of the ribcage, row by row:
//! what lies behind the straight line between the foremost cloth on both sides comes forward to it and spreads out along it
//! as it was made. (The rule is the clip report thread's, `tent2.py`, worked out on 444 garments.)
use std::ops::Range;

use ogc::math::V3;

use crate::bones::Aff;
use crate::scene::{Hang, bend};

/// The grid: cells of 8 mm, from her right to her left and from the waist to the neck.
const CELL: f32 = 0.008;
const LEFT: f32 = -0.20;
const LOW: f32 = 0.06;
const W: usize = 51;
const H: usize = 51;
/// Only what is made on the trunk: a sleeve in front of the chest is no part of it.
const TRUNK: f32 = 0.18;
/// A row without cloth this near the middle is open there.
const MIDDLE: f32 = 0.013;
/// Where the foremost cloth of a side is looked for.
const SIDE: [f32; 2] = [0.03, 0.17];
/// Below the neckline it takes this long to come fully forward.
const NECK: f32 = 0.04;
/// So far under the foremost cloth all of it does, and nothing from there on down.
const UNDER: [f32; 2] = [0.09, 0.14];
/// As made, a closed garment has cloth in the middle all the way from here to there: from the belly to over the breasts.
const CLOSED: [f32; 2] = [0.15, 0.33];
/// And so far to both sides without a gap.
const WHOLE: f32 = 0.05;
/// What hangs on the bones of a bra by more than this is to follow the skin.
const BRA: f32 = 0.5;
/// Made further behind the garment's own front than this, a point is no part of the front.
const LINING: f32 = 0.012;
/// So much of that does not count, and at most so much is kept.
const THICK: f32 = 0.004;
/// Where the breasts are as made, from the middle.
const CREST: f32 = 0.085;
/// Points this deep behind the line are fully spread out along it.
const DEEP: f32 = 0.012;
/// Over this share of the way from the breast to the middle that sets in.
const TAPER: f32 = 0.8;
/// A point this far behind the foremost cloth around it is not in front in this pose, such as a hem below a breast that hangs
/// over it: it stays. A nearer one goes, and in between a part of the way. Higher up on a suit nothing hangs over anything, but
/// the gap can be narrower than a cell.
const COVERED: [f32; 2] = [0.006, 0.018];
/// So far under the foremost cloth that holds in full.
const BELOW: f32 = 0.03;
/// No point goes further.
const FARTHEST: f32 = 0.09;

/// The part of one garment that lies over the front of the trunk.
struct Front {
    points: Vec<u32>,
    made: Vec<V3>,
    hang: Hang,
    /// By number in `points`.
    tris: Vec<[u32; 3]>,
    /// How far behind the front of the garment each point stays. `None`: it is not on the front.
    behind: Vec<Option<f32>>,
    /// Whether points also spread out along the line. Those of a suit lie bunched up in the gap, those of a top do not.
    spread: bool,
}

pub struct Tent {
    /// The bone of the ribcage.
    chest: usize,
    fronts: Vec<Front>,
}

fn x_of(i: usize) -> f32 {
    LEFT + i as f32 * CELL
}

fn y_of(j: usize) -> f32 {
    LOW + j as f32 * CELL
}

/// To her left, up, forward.
fn seen(p: V3) -> V3 {
    V3 { x: p.x, y: p.z, z: -p.y }
}

/// Whether a garment as made is closed in front without a gap, from the belly up over the breasts.
pub fn closed(made: &[V3], tris: &[[u32; 3]]) -> bool {
    let (z, _) = front(&made.iter().map(|p| seen(*p)).collect::<Vec<_>>(), tris);
    (0..H).filter(|j| (CLOSED[0]..CLOSED[1]).contains(&y_of(*j))).all(|j| (0..W).filter(|i| x_of(*i).abs() < WHOLE).all(|i| z[j * W + i].is_finite()))
}

impl Tent {
    /// `of`: the points of each garment, and whether it is known to be closed. `bra`: whether a bone is one of a bra.
    pub fn new(chest: usize, made: &[V3], hang: &Hang, tris: &[[u32; 3]], of: &[(Range<usize>, bool)], bra: impl Fn(u16) -> bool) -> Tent {
        let on = |v: u32| { let p = made[v as usize]; p.x.abs() < TRUNK && p.y < 0.02 && p.z > 0.0 && p.z < 0.5 };
        let fronts = of.iter().filter_map(|(mine, closed)| {
            let mut number = std::collections::HashMap::new();
            let mut points = Vec::new();
            let tris: Vec<[u32; 3]> = tris.iter().filter(|t| mine.contains(&(t[0] as usize)) && t.iter().all(|v| on(*v)))
                .map(|t| t.map(|v| *number.entry(v).or_insert_with(|| { points.push(v); points.len() as u32 - 1 }))).collect();
            let tight: f32 = points.iter().flat_map(|v| hang[*v as usize]).filter(|h| h.1 > 0.0 && bra(h.0)).map(|h| h.1).sum();
            if tris.is_empty() || !closed && tight >= BRA * points.len() as f32 {
                return None;
            }
            let made: Vec<V3> = points.iter().map(|v| made[*v as usize]).collect();
            let from_front: Vec<V3> = made.iter().map(|p| seen(*p)).collect();
            let (z, _) = front(&from_front, &tris);
            let behind = from_front.iter().map(|p| {
                let cell = |v: f32, from: f32, n: usize| ((v - from) / CELL).round().clamp(0.0, (n - 1) as f32) as usize;
                let by = z[cell(p.y, LOW, H) * W + cell(p.x, LEFT, W)] - p.z;
                (by < LINING && p.z > 0.02 && p.x.abs() < 0.16).then(|| (by - THICK).clamp(0.0, THICK))
            }).collect();
            Some(Front { hang: points.iter().map(|v| hang[*v as usize]).collect(), made, points, tris, behind, spread: *closed })
        }).collect();
        Tent { chest, fronts }
    }

    /// The way each point is to go, into `out`. `m`: from the shape as made to the pose, by bone.
    pub fn lift(&self, m: &[Aff], moved: &[V3], out: &mut [V3]) {
        let Some(back) = m[self.chest].inverse() else { return };
        for f in &self.fronts {
            let p: Vec<V3> = bend(m, &f.hang).iter().zip(&f.made).zip(&f.points)
                .map(|((a, p), v)| seen(back.point(a.point(*p + moved.get(*v as usize).copied().unwrap_or(V3::ZERO))))).collect();
            let Some(line) = Line::new(&p, &f.tris) else { continue };
            for (((p, made), behind), v) in p.iter().zip(&f.made).zip(&f.behind).zip(&f.points) {
                let Some(behind) = behind else { continue };
                let (x, z) = line.way(*p, f.spread.then_some(made.x), *behind);
                let d = V3 { x, y: -z, z: 0.0 };
                out[*v as usize] = m[self.chest].way(d * (FARTHEST / d.norm().max(FARTHEST)));
            }
        }
    }
}

/// The foremost cloth at each place of the grid, and how high up the cloth in the middle goes. In between two points it goes
/// on evenly, so that nothing jumps when the cloth moves a little.
fn front(p: &[V3], tris: &[[u32; 3]]) -> (Vec<f32>, f32) {
    let mut z = vec![f32::NAN; W * H];
    let mut top = f32::MIN;
    for t in tris {
        let [a, b, c] = t.map(|v| p[v as usize]);
        if a.z.min(b.z).min(c.z) < -0.02 {
            continue;
        }
        let cells = |lo: f32, hi: f32, from: f32, n: usize| ((lo - from) / CELL).ceil().max(0.0) as usize..(((hi - from) / CELL).floor() + 1.0).clamp(0.0, n as f32) as usize;
        let (cols, rows) = (cells(a.x.min(b.x).min(c.x), a.x.max(b.x).max(c.x), LEFT, W), cells(a.y.min(b.y).min(c.y), a.y.max(b.y).max(c.y), LOW, H));
        let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        for i in cols {
            let x = x_of(i);
            if x.abs() < MIDDLE {
                for (a, b) in [(a, b), (b, c), (c, a)] {
                    if (a.x - x) * (b.x - x) <= 0.0 && a.x != b.x {
                        top = top.max(a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x));
                    }
                }
            }
            if area.abs() < 1e-12 {
                continue;
            }
            for j in rows.clone() {
                let y = y_of(j);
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
    (z, top)
}

/// Where the cloth is to be: how far forward at each place of the grid, and by row where the breasts are to both sides and how
/// much of all this is done.
struct Line {
    to: Vec<f32>,
    /// The least far forward of the foremost cloth at each place and those next to it.
    front: Vec<f32>,
    crest: [Vec<f32>; 2],
    share: Vec<f32>,
    /// How high up the foremost cloth is.
    height: f32,
}

/// Fills in what is not known between and beyond the known values.
fn fill(all: &mut [f32]) {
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
fn even(all: &[f32], near: &[f32]) -> Vec<f32> {
    let last = all.len() as isize - 1;
    let own = 1.0 - 2.0 * near.iter().sum::<f32>();
    (0..=last).map(|i| own * all[i as usize] + near.iter().enumerate().map(|(k, w)| { let k = k as isize + 1; w * (all[(i - k).max(0) as usize] + all[(i + k).min(last) as usize]) }).sum::<f32>()).collect()
}

impl Line {
    fn new(p: &[V3], tris: &[[u32; 3]]) -> Option<Line> {
        let (z, top) = front(p, tris);
        let mut to = vec![f32::NAN; W * H];
        let mut crest = [vec![f32::NAN; H], vec![f32::NAN; H]];
        let mut most = [f32::NAN; H];
        for j in 0..H {
            let row = &z[j * W..(j + 1) * W];
            let known: Vec<usize> = (0..W).filter(|&i| row[i].is_finite() && x_of(i).abs() < SIDE[1]).collect();
            if known.len() < 8 || !known.iter().any(|&i| x_of(i).abs() < MIDDLE) || known.iter().filter(|&&i| x_of(i).abs() > 0.05).count() < 4 {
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
            (crest[0][j], crest[1][j], most[j]) = (at_l, at_r, z[l].max(z[r]));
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
        let rows: Vec<usize> = (0..H).filter(|j| most[*j].is_finite()).collect();
        if rows.len() < 4 {
            return None;
        }
        // The height of the foremost cloth, again as a mean.
        let foremost = most.iter().copied().fold(f32::NAN, f32::max);
        let (sum, all) = rows.iter().fold((0.0, 0.0), |(s, n), &j| { let w = (most[j] - foremost + 0.02).max(0.0); (s + w * y_of(j), n + w) });
        let height = sum / all;
        // A neckline that goes down to the breasts leaves the gap open.
        let deep_neck = ((top - height) / NECK).clamp(0.0, 1.0);
        let share = (0..H).map(|j| if (rows[0]..=rows[rows.len() - 1]).contains(&j) {
            ((top - y_of(j)) / NECK).clamp(0.0, 1.0) * deep_neck * ((y_of(j) - height + UNDER[1]) / (UNDER[1] - UNDER[0])).clamp(0.0, 1.0)
        } else { 0.0 }).collect();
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
        Some(Line { to, front: near, crest, share, height })
    }

    /// How far a point at `p` goes to her left and forward. `made`: how far to her left it was made, when it is to spread out.
    fn way(&self, p: V3, made: Option<f32>, behind: f32) -> (f32, f32) {
        let y = ((p.y - LOW) / CELL).clamp(0.0, H as f32 - 1.001);
        let (j, b) = (y as usize, y.fract());
        let row = |a: &[f32]| a[j] * (1.0 - b) + a[j + 1] * b;
        let mut share = row(&self.share);
        let cell = |v: f32, from: f32, n: usize| (((v - from) / CELL).clamp(0.0, n as f32 - 1.0)).round() as usize;
        let covered = self.front[cell(p.y, LOW, H) * W + cell(p.x, LEFT, W)] - p.z;
        if covered > COVERED[0] {
            let below = if made.is_some() { ((self.height - p.y) / BELOW).clamp(0.0, 1.0) } else { 1.0 };
            share *= 1.0 - below * ((covered - COVERED[0]) / (COVERED[1] - COVERED[0])).min(1.0);
        }
        if share <= 0.0 || !(p.x.is_finite() && p.z.is_finite()) {
            return (0.0, 0.0);
        }
        let to = |x: f32| {
            let x = ((x - LEFT) / CELL).clamp(0.0, W as f32 - 1.001);
            let (i, a) = (x as usize, x.fract());
            let on = |j: usize| self.to[j * W + i] * (1.0 - a) + self.to[j * W + i + 1] * a;
            on(j) * (1.0 - b) + on(j + 1) * b - behind
        };
        let (l, r) = (row(&self.crest[0]), row(&self.crest[1]));
        let x = made.map_or(p.x, |made| {
            let s = made / CREST;
            let want = if s < 0.0 { -s * l } else { s * r };
            let deep = ((to(p.x) - p.z) / DEEP).clamp(0.0, 1.0);
            let spread = deep * deep * (3.0 - 2.0 * deep) * share * ((1.0 - s.abs()) / TAPER).clamp(0.0, 1.0);
            p.x + spread * (want - p.x)
        });
        let inside = x > l && x < r;
        (x - p.x, if inside { (to(x) - p.z).max(0.0) * share } else { 0.0 })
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

    fn lifted(open: bool, bra: bool) -> (Vec<V3>, Vec<V3>) {
        let (made, tris) = sheet(open, hills);
        let mut one = [(0u16, 0.0f32); 8];
        one[0].1 = 1.0;
        let t = Tent::new(0, &made, &vec![one; made.len()], &tris, &[(0..made.len(), false)], |_| bra);
        // Turned and moved: the same comes out.
        let m = [Trs { q: [0.0, 0.0, 0.6, 0.8], t: v3(1.0, 2.0, 3.0), s: v3(1.0, 1.0, 1.0) }.matrix()];
        let mut out = vec![V3::ZERO; made.len()];
        t.lift(&m, &[], &mut out);
        out.iter_mut().for_each(|o| *o = m[0].undo_way(*o).unwrap());
        (made, out)
    }

    #[test]
    fn cloth_between_two_hills_comes_forward_to_the_line_and_no_further() {
        let (made, by) = lifted(false, false);
        let at = |x: i32, z: i32| ((z - 10) * 31 + x + 15) as usize;
        let mid = at(0, 25);
        assert!((-made[mid].y - by[mid].y - 0.18).abs() < 0.004, "{:?}", by[mid]);
        assert!(by[at(8, 25)].norm() < 0.002 && by[at(15, 25)].norm() < 0.002);
        // Nothing at the neckline, nothing far under the hills, never backwards, never past the line.
        assert!(by[at(0, 40)].norm() < 1e-3 && by[at(0, 10)].norm() < 1e-3);
        assert!(made.iter().zip(&by).all(|(p, b)| b.y <= 1e-6 && -p.y - b.y < 0.1815 && b.z.abs() < 1e-6));
    }

    #[test]
    fn open_fronts_and_bras_are_left_alone() {
        assert!(lifted(true, false).1.iter().all(|b| *b == V3::ZERO));
        assert!(lifted(false, true).1.iter().all(|b| *b == V3::ZERO));
    }
}
