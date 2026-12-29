//! An open jacket keeps the place it has in the game: both halves of its front lie where they were made, apart from each other.
//! On larger breasts the bones it hangs on spread and pull them together in the middle. Here each half is laid over what is worn
//! below it from her side on, as wide as it was made: what goes over a breast is missing in the middle, so there it opens more.
use std::ops::Range;

use ogc::math::V3;

use crate::bones::Aff;
use crate::tent::{CELL, H, LEFT, TRUNK, W, even, fill, front, seen, x_of, y_of};

/// So far to the sides, as made, a half is held by the rest of the jacket, and toward the middle it is laid anew more and more.
/// Over a short way what slides to the side piles up in creases beside the breast.
const HELD: [f32; 2] = [0.175, 0.06];
/// The same at the shoulders and toward the hips.
const TOP: [f32; 2] = [0.42, 0.35];
const LOW: [f32; 2] = [0.0, 0.07];
/// It has two halves when both sides have cloth over the breasts and most rows there have none in the middle. As made: how far
/// from the middle that is, from where to where up, and the least number of rows.
const APART: f32 = 0.006;
const UP: [f32; 2] = [0.13, 0.30];
const OVER: [f32; 2] = [0.05, 0.16];
const ROWS: usize = 10;
const MOSTLY: f32 = 0.6;
/// Joined somewhere below the first and somewhere above the second there is a hole in the front, such as over the knot of a crop top,
/// and no open front. One of the two alone is a collar or a buckle.
const RING: [f32; 2] = [0.21, 0.26];
/// From where it is furthest forward it goes back by no more than this share of the way down, and toward the middle.
const FALLS: f32 = 0.7;
const INWARD: f32 = 0.5;
/// Finer steps than the grid along a row.
const FINE: usize = 4;
/// Points further behind the front than this as made are no part of it.
const BEHIND: f32 = 0.03;
/// At least so far over what is below it, and no point goes further than this.
const OFF: f32 = 0.004;
const FARTHEST: f32 = 0.18;

/// What lies below, from the front: how far forward at each place of the grid.
struct Hills(Vec<f32>);

impl Hills {
    fn new(p: &[V3], tris: &[[u32; 3]]) -> Option<Hills> {
        let mut z = front(p, tris);
        if z.iter().filter(|z| z.is_finite()).count() < W * H / 4 { return None }
        z.chunks_exact_mut(W).for_each(fill);
        for i in 0..W {
            let mut c: Vec<f32> = (0..H).map(|j| z[j * W + i]).collect();
            fill(&mut c);
            // It hangs down from where it is furthest forward.
            for j in (0..H - 1).rev() { c[j] = c[j].max(c[j + 1] - FALLS * CELL) }
            c.into_iter().enumerate().for_each(|(j, v)| z[j * W + i] = v);
        }
        // Nor does it fall into the gap between them.
        for row in z.chunks_exact_mut(W) {
            for i in 1..=W / 2 { row[i] = row[i].max(row[i - 1] - INWARD * CELL) }
            for i in (W / 2..W - 1).rev() { row[i] = row[i].max(row[i + 1] - INWARD * CELL) }
            let v = even(row, &[0.2]);
            row.copy_from_slice(&v);
        }
        z.iter().all(|z| z.is_finite()).then_some(Hills(z))
    }

    fn at(&self, x: f32, y: f32) -> f32 {
        let ((x, y), z) = ((((x - LEFT) / CELL).clamp(0.0, W as f32 - 1.001), ((y - y_of(0)) / CELL).clamp(0.0, H as f32 - 1.001)), &self.0);
        let (i, j, a, b) = (x as usize, y as usize, x.fract(), y.fract());
        let on = |j: usize| z[j * W + i] * (1.0 - a) + z[j * W + i + 1] * a;
        on(j) * (1.0 - b) + on(j + 1) * b
    }

    /// How long the way over them is in row `j`, from `from` on toward the middle, in steps of a part of a cell.
    fn long(&self, j: usize, side: f32, from: f32, steps: usize) -> Vec<f32> {
        let d = CELL / FINE as f32;
        let y = y_of(j);
        let mut was = self.at(from * side, y);
        // From the side of the ribs forward it is a way too.
        let mut all = vec![was.max(0.0)];
        for k in 1..=steps {
            let z = self.at((from - k as f32 * d) * side, y);
            all.push(all[k - 1] + (z - was).hypot(d));
            was = z;
        }
        all
    }
}

/// The front of one open garment.
pub struct Open {
    chest: usize,
    /// Which garment this is.
    pub piece: usize,
    points: Vec<u32>,
    /// As made, to her left, up, forward, how far over what is below it, and how much each is laid anew.
    made: Vec<V3>,
    over: Vec<f32>,
    share: Vec<f32>,
    /// By row and for each side, how long the way over what is below is as made.
    long: [Vec<Vec<f32>>; 2],
    /// Faces of what is below, by the number of the point there.
    below: Vec<[u32; 3]>,
    laid: Vec<bool>,
    /// Worn over another top.
    pub on_top: bool,
}

/// Whether a garment is open in front, by its shape as made.
pub fn is_open(made: &[V3], tris: &[[u32; 3]]) -> bool {
    let z = front(&made.iter().map(|p| seen(*p)).collect::<Vec<_>>(), tris);
    let rows: Vec<usize> = (0..H).filter(|j| (UP[0]..UP[1]).contains(&y_of(*j))).filter(|j| [-1.0, 1.0].iter().all(|s| (0..W).any(|i| (OVER[0]..OVER[1]).contains(&(x_of(i) * s)) && z[j * W + i].is_finite()))).collect();
    let apart = rows.iter().filter(|j| !(0..W).any(|i| x_of(i).abs() < APART && z[**j * W + i].is_finite())).count();
    let joined: Vec<f32> = (0..H).filter(|j| (0..W).any(|i| x_of(i).abs() < APART && z[*j * W + i].is_finite())).map(y_of).collect();
    let ring = joined.iter().any(|y| *y < RING[0]) && joined.iter().any(|y| *y > RING[1]);
    rows.len() >= ROWS && apart as f32 >= MOSTLY * rows.len() as f32 && !ring
}

/// The way over what is below is measured from here on, at the side of the ribs, which breasts of any size leave as it is.
const FROM: f32 = -LEFT - CELL;
const STEPS: usize = (FROM / CELL) as usize * FINE;
/// So far each point goes to the side at most; never does it go toward the middle.
const OPENS: f32 = 0.05;

fn ease(v: f32, [from, to]: [f32; 2]) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Open {
    /// `mine`: its points in `made`. `below`: what is below it as made, points and faces.
    pub fn new((chest, piece): (usize, usize), made: &[V3], tris: &[[u32; 3]], mine: Range<usize>, still: impl Fn(usize) -> bool, (skin, below): (&[V3], &[[u32; 3]])) -> Option<Open> {
        let own: Vec<[u32; 3]> = tris.iter().filter(|t| mine.contains(&(t[0] as usize))).copied().collect();
        if cfg!(not(windows)) && std::env::var("NOOPEN").is_ok() || !is_open(made, &own) { return None }
        let skin: Vec<V3> = skin.iter().map(|p| seen(*p)).collect();
        let below: Vec<[u32; 3]> = below.iter().filter(|t| t.iter().all(|v| { let p = skin[*v as usize]; p.x.abs() < TRUNK + 0.02 && p.z > -0.02 && p.y > 0.0 && p.y < 0.5 })).copied().collect();
        let hills = Hills::new(&skin, &below)?;
        let at: Vec<V3> = made.iter().map(|p| seen(*p)).collect();
        let share = |p: &V3| ease(p.x.abs(), HELD) * ease(p.y, TOP) * ease(p.y, LOW);
        let points: Vec<u32> = mine.filter(|v| { let p = &at[*v]; p.z > 0.0 && p.x.abs() < HELD[0] && share(p) > 0.0 && p.z - hills.at(p.x, p.y) > -BEHIND && !still(*v) }).map(|v| v as u32).collect();
        let made: Vec<V3> = points.iter().map(|v| at[*v as usize]).collect();
        let mut laid = vec![false; at.len()];
        points.iter().for_each(|v| laid[*v as usize] = true);
        Some(Open {
            chest, piece, over: made.iter().map(|p| p.z - hills.at(p.x, p.y)).collect(), share: made.iter().map(share).collect(),
            long: [1.0, -1.0].map(|side| (0..H).map(|j| hills.long(j, side, FROM, STEPS)).collect()), points, made, below, laid, on_top: false,
        })
    }

    pub fn on_top(mut self, is: bool) -> Open {
        self.on_top = is;
        self
    }

    pub fn is_laid(&self, v: usize) -> bool {
        self.laid.get(v).is_some_and(|l| *l)
    }

    /// The points of the front and the way of each from where it is. `below`: where what is below it is now. `at`: where a point of its own
    /// mesh is.
    pub fn lift(&self, m: &[Aff], below: impl Fn(usize) -> V3, at: impl Fn(usize) -> V3) -> Vec<(u32, V3)> {
        let Some(back) = m[self.chest].inverse() else { return Vec::new() };
        let mut skin = vec![V3::ZERO; self.below.iter().flatten().max().map_or(0, |v| *v as usize + 1)];
        self.below.iter().flatten().for_each(|v| if skin[*v as usize] == V3::ZERO { skin[*v as usize] = seen(back.point(below(*v as usize))) });
        let Some(hills) = Hills::new(&skin, &self.below) else { return Vec::new() };
        // By row, how far from the middle each way as made leads now.
        let to: Vec<Vec<f32>> = [1.0f32, -1.0].iter().zip(&self.long).map(|(side, long)| {
            let mut x = vec![0.0; H * (STEPS + 1)];
            for j in 0..H {
                let now = hills.long(j, *side, FROM, STEPS);
                let mut k = 0;
                for (s, want) in long[j].iter().enumerate() {
                    while k + 2 < now.len() && now[k + 1] < *want { k += 1 }
                    let t = ((want - now[k]) / (now[k + 1] - now[k])).clamp(0.0, 1.0);
                    x[j * (STEPS + 1) + s] = {
                        let made = FROM - s as f32 * CELL / FINE as f32;
                        (FROM - (k as f32 + t) * CELL / FINE as f32).clamp(made, made + OPENS)
                    };
                }
            }
            // One cloth: a row does not slide past the next.
            for s in 0..=STEPS {
                let mut c: Vec<f32> = (0..H).map(|j| x[j * (STEPS + 1) + s]).collect();
                for _ in 0..3 { c = even(&c, &[0.2, 0.12, 0.05]) }
                c.into_iter().enumerate().for_each(|(j, v)| x[j * (STEPS + 1) + s] = v);
            }
            x
        }).collect();
        let go: Vec<V3> = self.points.iter().zip(&self.made).zip(&self.over).zip(&self.share).map(|(((v, made), over), share)| {
            let (k, side) = if made.x < 0.0 { (1, -1.0) } else { (0, 1.0) };
            let p = seen(back.point(at(*v as usize)));
            let (s, y) = (((FROM - made.x.abs()) / CELL * FINE as f32).clamp(0.0, STEPS as f32 - 0.001), ((made.y - y_of(0)) / CELL).clamp(0.0, H as f32 - 1.001));
            let (i, j, a, b) = (s as usize, y as usize, s.fract(), y.fract());
            let on = |j: usize| to[k][j * (STEPS + 1) + i] * (1.0 - a) + to[k][j * (STEPS + 1) + i + 1] * a;
            // Beyond the way that is measured it goes on as it was.
            let x = (on(j) * (1.0 - b) + on(j + 1) * b + (made.x.abs() - FROM).max(0.0)) * side;
            let to = V3 { x, y: made.y, z: hills.at(x, made.y) + over.max(OFF) };
            let d = (to - p) * *share;
            if d.is_finite() { d * (FARTHEST / d.norm().max(FARTHEST)) } else { V3::ZERO }
        }).collect();
        go.into_iter().zip(&self.points).map(|(d, v)| (*v, m[self.chest].way(V3 { x: d.x, y: -d.z, z: d.y }))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    /// A sheet over the front, from `from` to `to` across, by how far forward it is.
    fn sheet(from: f32, to: f32, by: impl Fn(f32, f32) -> f32) -> (Vec<V3>, Vec<[u32; 3]>) {
        let (cols, rows) = (((to - from) / 0.01).round() as u32, 46u32);
        let p = (0..rows * (cols + 1)).map(|k| { let (x, z) = (from + (k % (cols + 1)) as f32 * 0.01, 0.02 + (k / (cols + 1)) as f32 * 0.01); v3(x, -by(x, z), z) }).collect();
        let t = (0..rows - 1).flat_map(|r| (0..cols).flat_map(move |c| { let a = r * (cols + 1) + c; [[a, a + 1, a + cols + 1], [a + 1, a + cols + 2, a + cols + 1]] })).collect();
        (p, t)
    }

    /// Round breasts, `big` further out than her chest.
    fn her(big: f32) -> impl Fn(f32, f32) -> f32 {
        move |x, z| { let d = ((x.abs() - 0.08).powi(2) + (z - 0.22).powi(2)) / 0.07f32.powi(2); 0.10 * (1.0 - (x / 0.24).powi(4)).max(0.0) + big * (1.0 - d).max(0.0).sqrt() }
    }

    #[test]
    fn both_halves_open_over_larger_breasts_and_stay_outside() {
        let (small, body) = sheet(-0.20, 0.20, her(0.02));
        let large = sheet(-0.20, 0.20, her(0.09)).0;
        let off = |x: f32, z: f32| her(0.02)(x, z) + 0.01;
        let ((mut made, mut tris), (left, more)) = (sheet(0.03, 0.20, off), sheet(-0.20, -0.03, off));
        tris.extend(more.iter().map(|t| t.map(|v| v + made.len() as u32)));
        made.extend(left);
        assert!(is_open(&made, &tris) && !is_open(&small, &body), "one closed sheet is not open");
        let m = [Aff { m: [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)], t: V3::ZERO }];
        let open = Open::new((0, 0), &made, &tris, 0..made.len(), |_| false, (&small, &body)).unwrap();
        let go = |skin: &[V3]| { let mut x = made.clone(); open.lift(&m, |v| skin[v], |v| made[v]).into_iter().for_each(|(v, d)| x[v as usize] = x[v as usize] + d); x };
        let same = go(&small);
        let most = same.iter().zip(&made).map(|(a, b)| (*a - *b).norm()).fold(0.0, f32::max);
        assert!(most < 0.012, "on the body it was made for it stays: {most}");
        let x = go(&large);
        for (p, was) in x.iter().zip(&made) {
            assert!(p.x * was.x > 0.0 && p.x.abs() > was.x.abs() - 0.004, "never toward the middle: {was:?} {p:?}");
            if was.x.abs() < HELD[1] && (0.08..0.34).contains(&was.z) { assert!(-p.y > her(0.09)(p.x, p.z) - 0.002, "outside her skin: {p:?}") }
        }
        let edge = |x: &[V3]| x.iter().zip(&made).filter(|(_, w)| w.x.abs() < 0.031 && (w.z - 0.22).abs() < 0.03).map(|(p, _)| p.x.abs()).fold(1.0, f32::min);
        assert!(edge(&x) > edge(&made) + 0.02, "it opens over the breasts: {}", edge(&x));
        assert!(made.iter().enumerate().all(|(v, p)| open.is_laid(v) || p.x.abs() > 0.12 || p.z < 0.06 || p.z > 0.33));
    }
}
