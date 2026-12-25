//! What can be seen: rays from all around, first surface hit, and what lies just behind it. No picture, only shares.
use ogc::math::*;

/// Share of the outside of `under` + `over` where `under` lies on top although `over` is right behind it.
/// tris: (corner points, kind). Returns per (front kind, back kind) how many pixels, and the depth sum in mm.
/// Then for every face how many of its pixels lie in front of a later kind that close.
/// Last: per pair, how many pixels where the later kind really lies under the surface seen, not just beside it.
/// `out_n`: the way out of every face.
pub fn through(tris: &[([V3; 3], u8)], out_n: &[V3], kinds: usize) -> (Vec<Vec<(usize, f32)>>, Vec<Vec<u32>>, Vec<Vec<usize>>) {
    const N: usize = 420;
    const DEEP: f32 = 0.025;
    let views = 12;
    let mut per = vec![vec![0u32; kinds]; tris.len()];
    let mut out = vec![vec![(0usize, 0f32); kinds]; kinds];
    let mut real = vec![vec![0usize; kinds]; kinds];
    let of: Vec<Vec<usize>> = (0..kinds).map(|k| (0..tris.len()).filter(|&t| tris[t].1 as usize == k).collect()).collect();
    let (mut lo, mut hi) = (tris[0].0[0], tris[0].0[0]);
    for t in tris { for p in t.0 { lo = lo.min(p); hi = hi.max(p); } }
    let (mid, r) = ((lo + hi) * 0.5, (hi - lo).norm() * 0.5);
    for a in 0..views {
        let a = a as f32 / views as f32 * std::f32::consts::TAU;
        let (dir, side, up) = (v3(a.sin(), a.cos(), 0.0), v3(a.cos(), -a.sin(), 0.0), v3(0.0, 0.0, 1.0));
        let mut near = vec![vec![f32::MAX; N * N]; kinds];
        let mut who = vec![vec![0u32; N * N]; kinds];
        for (id, (p, k)) in tris.iter().enumerate() {
            let q = p.map(|p| { let p = p - mid; [(p.dot(side) / r + 1.0) * 0.5 * N as f32, (p.dot(up) / r + 1.0) * 0.5 * N as f32, -p.dot(dir)] });
            let area = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[1][1] - q[0][1]) * (q[2][0] - q[0][0]);
            if area.abs() < 1e-6 { continue; }
            let b = |i: usize, f: fn(f32, f32) -> f32| q.iter().map(|v| v[i]).reduce(f).unwrap();
            for y in b(1, f32::min).max(0.0) as usize..=(b(1, f32::max) as usize).min(N - 1) {
                for x in b(0, f32::min).max(0.0) as usize..=(b(0, f32::max) as usize).min(N - 1) {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let w = |i: usize, j: usize| ((q[j][0] - q[i][0]) * (py - q[i][1]) - (q[j][1] - q[i][1]) * (px - q[i][0])) / area;
                    let (w2, w0) = (w(0, 1), w(1, 2));
                    let w1 = 1.0 - w0 - w2;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 { continue; }
                    let z = w0 * q[0][2] + w1 * q[1][2] + w2 * q[2][2];
                    let c = &mut near[*k as usize][y * N + x];
                    if z < *c { *c = z; who[*k as usize][y * N + x] = id as u32; }
                }
            }
        }
        for i in 0..N * N {
            let (f, z) = (0..kinds).map(|k| (k, near[k][i])).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
            if z == f32::MAX { continue; }
            out[f][f].0 += 1;
            for k in f + 1..kinds {
                let d = near[k][i] - z;
                if d < DEEP { out[f][k].0 += 1; out[f][k].1 += d * 1e3; per[who[f][i] as usize][k] += 1;
                    let id = who[f][i] as usize;
                    let (px, py) = (((i % N) as f32 + 0.5) / N as f32 * 2.0 - 1.0, ((i / N) as f32 + 0.5) / N as f32 * 2.0 - 1.0);
                    let p = mid + side * (px * r) + up * (py * r) - dir * z;
                    let n = out_n[id];
                    let hit = |way: V3| of[k].iter().filter(|&&t| out_n[t].dot(n) > 0.3).any(|&t| ray(p, way, tris[t].0).is_some_and(|d| d < DEEP));
                    if hit(-n) && !hit(n) { real[f][k] += 1; }
                }
            }
        }
    }
    (out, per, real)
}

fn ray(p: V3, d: V3, [a, b, c]: [V3; 3]) -> Option<f32> {
    let (e, f) = (b - a, c - a);
    let h = d.cross(f);
    let det = e.dot(h);
    if det.abs() < 1e-14 { return None; }
    let s = p - a;
    let u = s.dot(h) / det;
    let q = s.cross(e);
    let v = d.dot(q) / det;
    let t = f.dot(q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 0.0).then_some(t)
}
#[allow(dead_code)]
fn main() {}
