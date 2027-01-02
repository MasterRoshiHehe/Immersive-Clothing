//! Plays a person through the mod's own code, without a game, and measures what is seen of the skin and of each layer.
//! args: `fake` folder (file virtual-size drawable)...      a made-up person (tests/fake/person.py), real clothing files
//!       `run` ogc-probe.log body.json outfit-NN.bin...     what the test plugin 0.1.0 saved from the running game; the
//!       (file virtual-size drawable)...                    first outfit gives the meshes, all of them the poses; after
//!                                                          `with`, files whose clothing bones are as those worn
//!       `mark` marks.log outfit-NN.bin game-NN.bin [outfit-NN.bin...]  what 0.2.1 and later save at the key for a clip report; also
//!                                                          measures the meshes as the mod had sent them (`sent`)
use std::collections::{HashMap, HashSet};
use std::time::Instant;

use ogc::distance::point_triangle;
use ogc::math::{V3, v3};
use ogc_cloth::bones::{Aff, Rest, Skeleton, Trs, check, records};
use ogc_cloth::wear::{Found, Shape};
use ogc_cloth::{garment, mem, scene, wear};
#[path = "dump.rs"]
mod dump;

fn leak(b: Vec<u8>) -> usize {
    let mut v = vec![0u64; b.len().div_ceil(8) + 64];
    unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), v.as_mut_ptr().cast(), b.len()) };
    let at = (v.as_ptr() as usize + 15) & !15;
    unsafe { std::ptr::copy(v.as_ptr().cast::<u8>(), at as *mut u8, b.len()) };
    std::mem::forget(v);
    at
}

/// A clothing file, with addresses in place of its offsets.
fn load(name: &str, virt: usize) -> usize {
    let b = std::fs::read(name).unwrap();
    let (mut v, p) = (b[..virt].to_vec(), leak(b[virt..].to_vec()));
    v.extend([0; 64]);
    let at = leak(v);
    for o in (0..virt).step_by(8) {
        let q = unsafe { &mut *((at + o) as *mut u64) };
        if (0x5000_0000..0x5000_0000 + virt as u64).contains(q) { *q = at as u64 + *q - 0x5000_0000 }
        else if (0x6000_0000..0x6000_0000 + (b.len() - virt) as u64).contains(q) { *q = p as u64 + *q - 0x6000_0000 }
    }
    at
}

/// Files of one garment one after the other are its far, middle and near drawable: "...+lo.zdd", "....zdd", "...+hi.zdd".
fn files(a: &[String]) -> Vec<garment::Piece> {
    let (mut out, mut last) = (Vec::<garment::Piece>::new(), (String::new(), String::new()));
    for c in a.chunks_exact(3) {
        let at = load(&c[0], c[1].parse().unwrap()) + c[2].parse::<usize>().unwrap();
        let name = c[0].rsplit('/').next().unwrap().trim_end_matches(".zdd");
        let stem = name.trim_end_matches("+lo").trim_end_matches("+hi").to_owned();
        if stem == last.0 && name != last.1 {
            out.last_mut().unwrap().words[if name.ends_with("+hi") { 6 } else { 3 }] = at;
        } else {
            let mut words = [0; 10];
            words[0] = at;
            out.push(garment::Piece { words });
        }
        last = (stem, name.to_owned());
    }
    out
}

fn var(n: &str, d: f32) -> f32 { std::env::var(n).map_or(d, |v| v.parse().unwrap()) }

type Pose = Vec<Trs>;

/// vi_body's `FOLLOWERS` over the breasts: left, right or both, and how much.
const FOLLOW: [(&str, usize, f32); 27] = [("GM_BRA_L_Strap01_C", 0, 0.05), ("GM_BRA_L_Breast01_C", 0, 0.61), ("GM_BRA_L_Breast02_C", 0, 0.63), ("GM_BRA_L_Breast02_I", 0, 0.28), ("GM_BRA_L_Breast02_O", 0, 0.44), ("GM_BRA_L_Breast03_C", 0, 0.50), ("GM_BRA_L_Breast03_I", 0, 0.47), ("GM_BRA_L_Breast03_O", 0, 0.46), ("GM_BRA_L_Breast04_C", 0, 0.24), ("GM_BRA_L_Breast04_I", 0, 0.21), ("GM_BRA_R_Strap01_C", 1, 0.05), ("GM_BRA_R_Breast01_C", 1, 0.61), ("GM_BRA_R_Breast02_C", 1, 0.63), ("GM_BRA_R_Breast02_I", 1, 0.28), ("GM_BRA_R_Breast02_O", 1, 0.44), ("GM_BRA_R_Breast03_C", 1, 0.50), ("GM_BRA_R_Breast03_I", 1, 0.47), ("GM_BRA_R_Breast03_O", 1, 0.46), ("GM_BRA_R_Breast04_C", 1, 0.24), ("GM_BRA_R_Breast04_I", 1, 0.21), ("GM_U01_C_Spine4_LF", 0, 0.64), ("GM_U01_C_Spine3_LF", 0, 0.12), ("GM_U01_C_Spine4_RF", 1, 0.64), ("GM_U01_C_Spine3_RF", 1, 0.12), ("GM_U01_C_Spine3_CF", 2, 0.28), ("GM_U01_C_Spine4_CF", 2, 0.62), ("GM_U01_C_Spine5_CF", 2, 0.03)];

/// What is worn, the person's bones as made, the name of every slot, and all poses by slot.
struct Case { found: Vec<Found>, data: usize, names: Vec<u32>, poses: Vec<Pose>, more: Vec<Found>, sent: HashMap<usize, Vec<V3>> }

fn fake(a: &[String]) -> Case {
    let b = std::fs::read(format!("{}/person.bin", a[0])).unwrap();
    let u = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as usize;
    let (own, all, poses) = (u(0), u(4), u(8));
    let mut at = 16;
    let mut part = |n: usize| { at += n; b[at - n..at].to_vec() };
    let (rec, par, names, mats) = (part(own * 80), part(own * 2), part(all * 4), part(own * 64));
    let inv: Vec<u8> = mats.chunks_exact(64).flat_map(|m| {
        let f = |i: usize| f32::from_le_bytes(m[4 * i..4 * i + 4].try_into().unwrap());
        let i = Aff { m: [v3(f(0), f(1), f(2)), v3(f(4), f(5), f(6)), v3(f(8), f(9), f(10))], t: v3(f(12), f(13), f(14)) }.inverse().unwrap();
        [i.m[0], i.m[1], i.m[2], i.t].into_iter().flat_map(|c| [c.x, c.y, c.z, 0.0]).flat_map(f32::to_le_bytes).collect::<Vec<_>>()
    }).collect();
    let mut data = vec![0u64; 16];
    (data[5], data[6], data[8], data[14]) = (leak(rec) as u64, leak(inv) as u64, leak(par) as u64, own as u64);
    let one = |k: usize| (0..all).map(|i| Skeleton::one(&b[at + k * all * 0x30..][..all * 0x30], i).unwrap_or(Trs { q: [0.0, 0.0, 0.0, 1.0], t: V3::ZERO, s: v3(1.0, 1.0, 1.0) })).collect();
    Case {
        found: wear::find(&files(&a[1..])),
        data: leak(data.iter().flat_map(|v| v.to_le_bytes()).collect()),
        names: names.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect(),
        poses: (0..poses).map(one).collect(),
        more: Vec::new(),
        sent: HashMap::new(),
    }
}

/// Real poses, with 30 steps from each to the next.
fn run(a: &[String]) -> Case {
    let with = a.iter().position(|v| v == "with").unwrap_or(a.len());
    let (mut found, sk) = dump::first(&a[0], &a[2]);
    let sk = Skeleton::read(sk).unwrap();
    let mine = records(sk.data, None).unwrap();
    let (names, agree) = dump::names(&a[1], &mine, 2048);
    println!("{agree} names of the person's own bones as in the report");
    let keys: Vec<Pose> = a[2..with].iter().map(|f| dump::pose(&a[0], f, names.len())).collect();
    let mut poses = Vec::new();
    for k in 0..keys.len() {
        let (a, b) = (&keys[k], &keys[(k + 1) % keys.len()]);
        poses.extend((0..30).map(|i| { let u = (1.0 - (i as f32 / 30.0 * std::f32::consts::PI).cos()) / 2.0; a.iter().zip(b).map(|(a, b)| a.toward(b, u)).collect::<Pose>() }));
    }
    let more = wear::find(&files(a.get(with + 1..).unwrap_or(&[])));
    // The saved blocks lack the skeletons of the garments; a clothing bone is the same in every garment.
    let bones: Vec<_> = more.iter().flat_map(|f| f.bones.iter().copied()).collect();
    found.iter_mut().for_each(|f| f.bones = bones.clone());
    Case { found, data: sk.data, names, poses, more: Vec::new(), sent: HashMap::new() }
}

/// How far along `n` from `at` a face is.
fn hit(at: V3, n: V3, p: V3, q: V3, r: V3) -> Option<f32> {
    let (e, f) = (q - p, r - p);
    let (h, s) = (n.cross(f), at - p);
    let det = e.dot(h);
    let g = s.cross(e);
    let (u, v) = (s.dot(h) / det, n.dot(g) / det);
    (det.abs() > 1e-12 && u >= 0.0 && v >= 0.0 && u + v <= 1.0).then(|| f.dot(g) / det).filter(|d| *d > 0.0)
}

/// One moment of the running game, held still.
/// MOVE=1: the seconds saved beside the first mark (`move-NN.bin`), played as they were: CLOCK=1 RIDE=1 with FROM and FRAMES
/// counted at FPS from the oldest moment. No SWING, WALK or PRESS with it.
fn moved() -> Option<Vec<ogc_cloth::tape::Moment>> {
    let args: Vec<String> = std::env::args().collect();
    std::env::var("MOVE").ok()?;
    let file = args.get(3)?.replace("outfit-", "move-");
    let moments = std::fs::read(&file).ok().and_then(|b| ogc_cloth::tape::read(&b)).filter(|m| !m.is_empty());
    Some(moments.unwrap_or_else(|| panic!("MOVE: {file} cannot be read")))
}

/// The moment at `t` seconds, the next one and how far between them.
fn moment(m: &[ogc_cloth::tape::Moment], t: f32) -> (usize, usize, f32) {
    let ms = (t.max(0.0) * 1e3) as u32;
    let i = m.partition_point(|m| m.ms <= ms).saturating_sub(1);
    let k = (i + 1).min(m.len() - 1);
    (i, k, if k == i { 0.0 } else { ((t * 1e3 - m[i].ms as f32) / (m[k].ms - m[i].ms).max(1) as f32).clamp(0.0, 1.0) })
}

/// What a press adds to each point of a part that begins at `from` in a shape.
fn said_on(press: &ogc_cloth::press::Press, from: usize, made: &mut [V3], by: f32) {
    for (k, (v, way)) in press.by.iter().enumerate() {
        if let Some(p) = made.get_mut(from + *v as usize) { *p = *p + (*way + press.tucked.get(k).copied().unwrap_or(V3::ZERO)) * by; }
    }
}

/// The shape as made of `shape`, with her skin as vi_body had it at `now` instead of at the mark.
fn as_then(shape: &Shape, mut made: Vec<V3>, mark: &ogc_cloth::press::Press, now: &ogc_cloth::press::Press) -> Vec<V3> {
    let mut from = 0;
    for part in shape.parts.iter().take(shape.main) {
        if part.at.points == now.points { said_on(mark, from, &mut made[..from + part.own.len()], -1.0); said_on(now, from, &mut made[..from + part.own.len()], 1.0); }
        from += part.own.len();
    }
    made
}

fn mark(a: &[String]) -> Case {
    let (mut found, sk) = dump::first(&a[0], &a[1]);
    // ADD="file virtual-size drawable": worn as well.
    // DROP="17 13": without these pieces.
    if let Ok(no) = std::env::var("DROP") { found.retain(|f| !no.split(' ').any(|n| n.parse() == Ok(f.piece))); }
    if let Ok(more) = std::env::var("ADD") { found.extend(wear::find(&files(&more.split(' ').map(str::to_owned).collect::<Vec<_>>()))); }
    // STREAMS=1: what the meshes of the garments hold beside the points.
    if std::env::var("STREAMS").is_ok() { for g in found.iter().flat_map(|f| &f.models).flat_map(|m| &m.geometries) { println!("streams {}", g.streams.iter().map(|s| format!("{}:{}x{:x}", s.slot, s.size, s.format)).collect::<Vec<_>>().join(" ")); } std::process::exit(0); }
    let sk = Skeleton::read(sk).unwrap();
    let mine = records(sk.data, None).unwrap();
    let (names, agree) = dump::named(&a[0], &a[1], &mine);
    println!("{agree} of the named bones are the person's own");
    let mut sent = HashMap::new();
    for s in found.iter().filter_map(|f| Shape::read(&f.models)) {
        for (p, at) in s.parts.iter().zip(&s.places) { sent.insert(p.at.points, at.clone()); }
    }
    dump::over(&a[2]);
    // More marks of the same outfit: their poses too, in turn, `WAYS` steps from each to the next.
    let keys: Vec<Pose> = std::iter::once(&a[1]).chain(&a[3..]).map(|f| dump::pose(&a[0], f, names.len())).collect();
    // ARM=mm: one arm hangs that much closer to the hip, or into it; with SWING=mm the second pose is there, the first away.
    let keys: Vec<Pose> = if let Ok(mm) = std::env::var("ARM") {
        let (mm, back) = (mm.parse::<f32>().unwrap() * 1e-3, var("AWAY", 0.0) * 1e-3);
        let all = Rest(mine.iter().copied().collect());
        let arm = ["SKEL_L_UpperArm", "SKEL_R_UpperArm"].map(ogc_cloth::bones::joaat);
        let moved = |by: f32| keys[0].iter().zip(&names).map(|(t, n)| { let mut t = *t; if t.t.x < -0.15 && all.below(*n, &arm) { t.t.x += by; } t }).collect::<Pose>();
        vec![moved(-back), moved(mm)]
    } else { keys };
    if std::env::var("BONES").is_ok() { for t in &keys[0] { println!("BONE {:.3} {:.3} {:.3}", t.t.x, t.t.y, t.t.z); } }
    let ways = var("WAYS", 10.0) as usize;
    let mut poses: Vec<Pose> = vec![keys[0].clone()];
    for k in keys.windows(2).filter(|k| k.len() == 2) {
        poses.extend((1..=ways).map(|i| k[0].iter().zip(&k[1]).map(|(a, b)| a.toward(b, i as f32 / ways as f32)).collect::<Pose>()));
    }
    if let Some(m) = moved() {
        poses = m.iter().map(|m| (0..names.len()).map(|i| Skeleton::one(&m.bones, i).unwrap_or(poses[0][i])).collect()).collect();
    }
    Case { found, data: sk.data, names, poses, more: Vec::new(), sent }
}

/// Where `p` meets the faces of `tris` going `way`, at most `most` away, only faces that look the way `n` does.
fn meets(p: V3, way: V3, most: f32, n: V3, tris: &[([V3; 3], V3)]) -> Option<f32> {
    let mut best = None;
    for ([a, b, c], tn) in tris {
        let (e, f, s) = (*b - *a, *c - *a, p - *a);
        if s.norm2() > 0.04 || tn.dot(n) < 0.2 { continue; }
        let h = way.cross(f);
        let det = e.dot(h);
        if det.abs() < 1e-14 { continue; }
        let (u, q) = (s.dot(h) / det, s.cross(e));
        let (v, t) = (way.dot(q) / det, f.dot(q) / det);
        if u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 0.0 && t < best.unwrap_or(most) { best = Some(t); }
    }
    best
}

/// One mesh to look at: faces with their way out, which layer it is (0 is skin).
struct Seen { piece: usize, level: usize, shape: Shape, layer: usize, bones: Vec<(usize, Option<Trs>)>, flip: Vec<f32> }

fn points(s: &Shape, made: &[V3], m: &[Aff]) -> Vec<V3> {
    s.hang.iter().zip(made).map(|(h, p)| h.iter().filter(|h| h.1 > 0.0).fold(V3::ZERO, |a, h| a + m[h.0 as usize].point(*p) * h.1)).collect()
}

const REACH: f32 = 0.06;

/// Of the points of each sheet that a sheet further out covers as made, the share that lies over it: nothing of that
/// sheet outside of the point, but within 6 cm inside of it. By (lower, upper), with the deepest in mm.
fn through(at: &[Vec<V3>], seen: &[Seen], cover: &mut Vec<Vec<Vec<bool>>>) -> Vec<((usize, usize), usize, usize, f32)> {
    use rayon::prelude::*;
    let faces: Vec<Vec<([V3; 3], V3)>> = seen.iter().zip(at).map(|(s, x)| s.shape.tris.iter().zip(&s.flip).map(|(t, f)| { let c = t.map(|v| x[v as usize]); (c, (c[1] - c[0]).cross(c[2] - c[0]).normalized() * *f) }).collect()).collect();
    let made = cover.is_empty();
    let shift = var("SHIFT", 0.0) * 1e-3;
    let mut out: Vec<((usize, usize), usize, usize, f32)> = Vec::new();
    let mut n_ = 0;
    for (a, s) in seen.iter().enumerate() {
        let mut n = vec![V3::ZERO; at[a].len()];
        for (t, f) in s.shape.tris.iter().zip(&faces[a]) { for v in t { n[*v as usize] = n[*v as usize] + f.1; } }
        for (b, over) in seen.iter().enumerate().filter(|(_, o)| o.layer > s.layer) {
            if made {
                let front = std::env::var("FRONT").is_ok();
                let c = (0..n.len()).into_par_iter().map(|v| { let w = n[v].normalized(); let q = at[a][v]; (!front || q.x.abs() < 0.17 && q.y < -0.02 && (0.02..0.36).contains(&q.z)) && meets(at[a][v] - w * 0.004, w, REACH, w, &faces[b]).is_some() }).collect();
                cover.push(vec![c]);
                continue;
            }
            let c = &cover[n_][0];
            n_ += 1;
            let deep: Vec<f32> = (0..n.len()).into_par_iter().filter(|&v| c[v]).filter_map(|v| {
                let w = n[v].normalized();
                let q = at[a][v] + w * shift;
                if meets(q, w, REACH, w, &faces[b]).is_some() { return None; }
                meets(q, -w, REACH, w, &faces[b]).filter(|d| *d > 0.0002)
            }).collect();
            if std::env::var("LIST").is_ok() {
                for v in (0..n.len()).filter(|&v| c[v]) {
                    let w = n[v].normalized();
                    if meets(at[a][v], w, REACH, w, &faces[b]).is_some() { continue; }
                    let Some(d) = meets(at[a][v], -w, REACH, w, &faces[b]).filter(|d| *d > 0.0002) else { continue };
                    let (m, q) = (s.shape.made[v] * 1e3, at[a][v] * 1e3);
                    println!("   {}>{} {v}: made {:.0} {:.0} {:.0}, at {:.0} {:.0} {:.0}, {:.1} mm out", s.layer, over.layer, m.x, m.y, m.z, q.x, q.y, q.z, d * 1e3);
                }
            }
            if std::env::var("WHERE").is_ok() {
                // By place as made (5 cm steps up, side, front or back) with how many were covered there.
                let mut m = std::collections::BTreeMap::<(i32, i32, bool), (usize, usize, f32)>::new();
                for v in (0..n.len()).filter(|&v| c[v]) {
                    let (p, w) = (s.shape.made[v], n[v].normalized());
                    let e = m.entry(((p.z * 20.0).floor() as i32, (p.x * 10.0).round() as i32, p.y > 0.0)).or_default();
                    e.1 += 1;
                    if meets(at[a][v], w, REACH, w, &faces[b]).is_none() && let Some(d) = meets(at[a][v], -w, REACH, w, &faces[b]).filter(|d| *d > 0.0002) { e.0 += 1; e.2 = e.2.max(d * 1e3) }
                }
                if std::env::var("SPOT").is_ok() {
                    let mut left = 7;
                    for v in (0..n.len()).filter(|&v| c[v]) {
                        let w = n[v].normalized();
                        if left == 0 || meets(at[a][v], w, REACH, w, &faces[b]).is_some() { continue; }
                        let Some(d) = meets(at[a][v], -w, REACH, w, &faces[b]).filter(|d| *d > 0.003) else { continue };
                        left -= 1;
                        let q = at[a][v];
                        let (f, o) = faces[b].iter().map(|f| (f, point_triangle(q, f.0[0], f.0[1], f.0[2]).0)).map(|(f, w)| (f, f.0[0] * w[0] + f.0[1] * w[1] + f.0[2] * w[2] - q)).min_by(|x, y| x.1.norm().total_cmp(&y.1.norm())).unwrap();
                        let any = |way: V3| meets(q, way, 0.15, way, &faces[b]).map_or(-1.0, |d| d * 1e3);
                        let mm = |p: V3| format!("{:.0} {:.0} {:.0}", p.x * 1e3, p.y * 1e3, p.z * 1e3);
                        let e = |i: usize| (f.0[i] - f.0[(i + 1) % 3]).norm() * 1e3;
                        println!("\n   skin {v} at {}, way {:.2} {:.2} {:.2}, sheet {:.0} mm inside; outside within 15 cm {:.0}; nearest cloth by {}, its way {:.2} {:.2} {:.2}, sides {:.0} {:.0} {:.0}", mm(q), w.x, w.y, w.z, d * 1e3, any(w), mm(o), f.1.x, f.1.y, f.1.z, e(0), e(1), e(2));
                    }
                }
                m.iter().filter(|m| m.1.0 > 0).for_each(|((z, x, y), (k, all, d))| print!(" [{}>{} z{:.2} x{:.1}{} {k}/{all} {d:.0}mm]", s.layer, over.layer, *z as f32 / 20.0, *x as f32 / 10.0, if *y { "+" } else { "-" }));
                println!();
            }
            let all = c.iter().filter(|c| **c).count();
            let key = (s.layer, over.layer);
            let i = out.iter().position(|o| o.0 == key).unwrap_or_else(|| { out.push((key, 0, 0, 0.0)); out.len() - 1 });
            out[i].1 += deep.len(); out[i].2 += all; out[i].3 = deep.iter().fold(out[i].3, |a, d| a.max(d * 1e3));
        }
    }
    out
}

/// The figure seen from 8 sides, one picture point for each square mm. Of every pair of sheets (lower, upper) how many
/// square cm of the lower one are seen in front of the upper one, though both look this way and lie within 6 cm: the lower
/// one comes through there. Also the largest spots, by place as made (4 cm steps). With SHOW=name, pictures of the clothes.
fn visible(at: &[Vec<V3>], seen: &[Seen], name: &str) -> String {
    use rayon::prelude::*;
    let (lo, hi) = seen.iter().zip(at).filter(|s| s.0.layer > 0).flat_map(|s| s.1).fold((v3(9.0, 9.0, 9.0), v3(-9.0, -9.0, -9.0)), |a, p| (a.0.min(*p), a.1.max(*p)));
    let mid = (lo + hi) * 0.5;
    let layers = seen.iter().map(|s| s.layer).max().unwrap() + 1;
    const W: usize = 1000;
    type Spot = (usize, usize, [i32; 3]);
    // The game draws a face from the side it is wound for, the same one for a whole mesh.
    let wound: Vec<f32> = seen.iter().map(|s| s.flip.iter().sum::<f32>().signum()).collect();
    let cloth = seen.iter().zip(&wound).find(|s| s.0.layer > 0).map_or(&1.0, |s| s.1);
    let wound: Vec<f32> = seen.iter().zip(&wound).map(|(s, w)| if s.layer == 0 { *cloth } else { *w }).collect();
    if std::env::var("QUIET").is_err() && name == "game" { seen.iter().for_each(|s| println!("   layer {}: {:.1}% of the faces wound outwards", s.layer, 50.0 + 50.0 * s.flip.iter().sum::<f32>() / s.flip.len() as f32)); }
    let sides: Vec<HashMap<Spot, usize>> = (0..8).into_par_iter().map(|k| {
        let a = k as f32 * std::f32::consts::FRAC_PI_4;
        let (right, look) = (v3(a.cos(), a.sin(), 0.0), v3(-a.sin(), a.cos(), 0.0));
        let mut near = vec![(f32::MAX, V3::ZERO, [0u32; 3], false, 0usize); W * W * layers];
        for (me, ((s, x), f)) in seen.iter().zip(at).zip(&wound).enumerate() {
            for (t, out) in s.shape.tris.iter().zip(&s.flip) {
                let c = t.map(|v| x[v as usize]);
                if (c[1] - c[0]).cross(c[2] - c[0]).dot(look) * f >= 0.0 { continue; }
                let q = c.map(|p| { let p = p - mid; (p.dot(right) * 1e3 + W as f32 / 2.0, W as f32 / 2.0 - p.z * 1e3, p.dot(look)) });
                let det = (q[1].0 - q[0].0) * (q[2].1 - q[0].1) - (q[2].0 - q[0].0) * (q[1].1 - q[0].1);
                if det.abs() < 1e-9 { continue; }
                let r = |f: &dyn Fn(&(f32, f32, f32)) -> f32| { let v = q.iter().map(f); (v.clone().fold(f32::MAX, f32::min).ceil().max(0.0) as usize, v.fold(f32::MIN, f32::max).floor().min(W as f32 - 1.0) as i32) };
                let ((x0, x1), (y0, y1)) = (r(&|q| q.0), r(&|q| q.1));
                for y in y0 as i32..=y1 { for x in x0 as i32..=x1 {
                    let (dx, dy) = (x as f32 - q[0].0, y as f32 - q[0].1);
                    let u = (dx * (q[2].1 - q[0].1) - (q[2].0 - q[0].0) * dy) / det;
                    let v = ((q[1].0 - q[0].0) * dy - dx * (q[1].1 - q[0].1)) / det;
                    if u < 0.0 || v < 0.0 || u + v > 1.0 { continue; }
                    let d = q[0].2 + (q[1].2 - q[0].2) * u + (q[2].2 - q[0].2) * v;
                    let e = &mut near[(y as usize * W + x as usize) * layers + s.layer];
                    if d < e.0 { let m = t.map(|v| s.shape.made[v as usize]); *e = (d, m[0] + (m[1] - m[0]) * u + (m[2] - m[0]) * v, *t, out == f || s.layer == 0, me) }
                } }
            }
        }
        let mut out = HashMap::<Spot, usize>::new();
        let mut faces = HashMap::<([u32; 3], [u32; 3]), usize>::new();
        let pair = std::env::var("PAIR").map_or((2, 3), |v| (v[..1].parse().unwrap(), v[1..].parse().unwrap()));
        let mut whose = std::collections::BTreeMap::<(usize, usize), Vec<f32>>::new();
        let mut picture = vec![0u8; if k % 2 == 1 { 0 } else { W * W * 3 }];
        for (i, n) in near.chunks_exact(layers).enumerate() {
            let Some(front) = (0..layers).filter(|l| n[*l].0 < f32::MAX).min_by(|a, b| n[*a].0.total_cmp(&n[*b].0)) else { continue };
            let through = (front + 1..layers).find(|&o| n[o].0 < f32::MAX && n[o].3 && n[front].3 && n[o].0 - n[front].0 < REACH && (n[o].1 - n[front].1).norm() < REACH);
            if let Some(o) = through && (front, o) == pair { *faces.entry((n[front].2, n[o].2)).or_default() += 1; }
            if let Some(o) = through { whose.entry((n[front].4, n[o].4)).or_default().push(n[o].0 - n[front].0); let m = n[front].1; *out.entry((front, o, [m.x, m.y, m.z].map(|v| (v * 25.0).round() as i32 * 40))).or_default() += 1; }
            if !picture.is_empty() && (front > 0 || through.is_some()) {
                let c = if through.is_some() { [255, 40, 40] } else { [[0; 3], [60, 60, 90], [235, 235, 235], [70, 110, 180]][front.min(3)] };
                picture[3 * i..3 * i + 3].copy_from_slice(&c);
            }
        }
        if std::env::var("WHOSE").is_ok_and(|w| w == name.trim()) {
            for ((a, b), mut d) in whose { d.sort_by(f32::total_cmp); println!("WHOSE side {k}: piece {} level {} before piece {} level {}: {} mm2, {:.1} mm half, {:.1} mm 90%", seen[a].piece, seen[a].level, seen[b].piece, seen[b].level, d.len(), d[d.len() / 2] * 1e3, d[d.len() * 9 / 10] * 1e3); }
        }
        if let Ok(want) = std::env::var("FACES") && name.trim() == want {
            let mut f: Vec<_> = faces.into_iter().collect();
            f.sort_by_key(|f| std::cmp::Reverse(f.1));
            let of = |l: usize| seen.iter().position(|s| s.layer == l).unwrap();
            for ((a, b), n) in f.iter().take(12) {
                println!("{n} mm2");
                for (l, t) in [(pair.0, a), (pair.1, b)] { for &v in t { let (m, x) = (seen[of(l)].shape.made[v as usize] * 1e3, at[of(l)][v as usize] * 1e3); println!("   {l}: {v} made {:.0} {:.0} {:.0} now {:.0} {:.0} {:.0}", m.x, m.y, m.z, x.x, x.y, x.z); } }
            }
        }
        if let Ok(to) = std::env::var("SHOW") && !picture.is_empty() {
            std::fs::write(format!("{to}-{}-{k}.ppm", name.trim()), [format!("P6 {W} {W} 255\n").as_bytes(), &picture].concat()).unwrap();
        }
        out
    }).collect();
    let (mut pairs, mut spots) = (std::collections::BTreeMap::<(usize, usize), usize>::new(), HashMap::<Spot, usize>::new());
    for (k, n) in sides.iter().flatten() { *pairs.entry((k.0, k.1)).or_default() += n; let e = spots.entry(*k).or_default(); *e = (*e).max(*n); }
    let mut spots: Vec<_> = spots.into_iter().collect();
    spots.sort_by_key(|s| std::cmp::Reverse(s.1));
    let mut say = String::from("\n       seen through, cm2 over 8 sides:");
    pairs.iter().for_each(|((a, b), n)| say += &format!("  {a} over {b}: {:.1}", *n as f32 / 100.0));
    if std::env::var("QUIET").is_err() { spots.iter().take(10).for_each(|((a, b, m), n)| say += &format!("\n         {a}>{b} at {m:?} {n} mm2")); }
    say
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut c = match a[1].as_str() { "run" => run(&a[2..]), "mark" => mark(&a[2..]), _ => fake(&a[2..]) };
    let t = Instant::now();
    let mine = records(c.data, None).unwrap();
    let mut rest = Rest(mine.iter().copied().collect::<HashMap<_, _>>());
    println!("the two descriptions of the skeleton differ by {:.6}", check(c.data, &mine, &rest).unwrap());
    // PHYSICS="line|line": more lines of physics.txt.
    if let Ok(more) = std::env::var("PHYSICS") { println!("{}", ogc_cloth::physics::take(&more.replace('|', "\n"))) }
    // SLIDE=1: the skirt is on its way down from the start.
    if std::env::var("SLIDE").is_ok() { ogc_cloth::slide::ON.store(true, std::sync::atomic::Ordering::Relaxed) }
    let found_all: Vec<Vec<ogc_cloth::garment::Model>> = c.found.iter().map(|f| f.models.clone()).collect();
    let mut worn = wear::read_worn(&c.found, &rest.0);
    if let Ok(only) = std::env::var("CLOTH") {
        let only: Vec<usize> = only.split(',').map(|v| v.parse().unwrap()).collect();
        let mut i = 0;
        worn.cloth.retain(|_| { i += 1; only.contains(&(i - 1)) });
    }
    // As vi_body's jacket fix leaves a jacket over a top: no points the game moves by itself.
    if std::env::var("NOMARKS").is_ok() { worn.cloth.iter_mut().flat_map(|s| &mut s.parts).for_each(|p| p.loose.fill(false)); }
    worn.said.iter().for_each(|s| println!("{s}"));
    for (n, m) in &worn.bones { rest.0.entry(*n).or_insert(*m); }
    let donor: HashMap<u32, Trs> = std::env::var("DONOR").map_or(Default::default(), |f| std::fs::read_to_string(f).unwrap().lines().map(|l| { let mut w = l.split(' '); let n = w.next().unwrap().parse().unwrap(); let v: Vec<f32> = w.map(|v| v.parse().unwrap()).collect(); (n, Trs { q: [v[0], v[1], v[2], v[3]], t: v3(v[4], v[5], v[6]), s: v3(v[7], v[8], v[9]) }) }).collect());
    let known: HashSet<u32> = c.names.iter().copied().collect();
    if let Some(k) = c.names.iter().position(|n| *n == 0xfa0cc6e4) {
        for (n, t) in donor.iter().filter(|d| !known.contains(d.0) && rest.below(*d.0, &[0xfa0cc6e4])) {
            c.names.push(*n);
            c.poses.iter_mut().for_each(|p| { let at = Trs::of(&p[k].matrix().after(&t.matrix())); p.push(at) });
        }
    }
    // BREAST=1.087: the breasts that much bigger about their own bones (from the clip-report thread), and the clothes' bones that go with them.
    let by = var("BREAST", 1.0);
    if by != 1.0 {
        let place: HashMap<u32, usize> = c.names.iter().enumerate().map(|(i, n)| (*n, i)).collect();
        let roots = ["SEC_L_Full_Breast", "SEC_R_Full_Breast"].map(ogc_cloth::bones::joaat);
        let body = worn.skin.iter().max_by_key(|s| s.made.len()).unwrap();
        let undo: HashMap<u32, Aff> = body.names.iter().filter_map(|n| Some((*n, rest.whole(*n)?.inverse()?))).collect();
        let skin = |v: usize, pose: &Pose| body.hang[v].iter().filter(|h| h.1 > 0.0).fold(V3::ZERO, |a, h| { let n = body.names[h.0 as usize]; a + pose[place[&n]].matrix().after(&undo[&n]).point(body.made[v]) * h.1 });
        let with: Vec<(usize, usize)> = c.names.iter().enumerate().filter_map(|(i, n)| {
            if body.names.contains(n) || !rest.below(*n, &[0xfa0cc6e4]) || rest.below(*n, &roots) { return None }
            let (made, m) = (rest.whole(*n)?.t, rest.0.get(n)?);
            if made.y > -0.03 || made.z < 0.1 || made.z > 0.42 || made.x.abs() > 0.19 { return None }
            // Only those that go with her breasts at all.
            let up = *place.get(&m.parent?)?;
            if (c.poses[0][up].matrix().after(&m.local.matrix()).t - c.poses[0][i].t).norm() < 0.005 { return None }
            let v = (0..body.made.len()).min_by(|a, b| (body.made[*a] - made).norm2().total_cmp(&(body.made[*b] - made).norm2()))?;
            ((body.made[v] - made).norm() < 0.08).then_some((i, v))
        }).collect();
        let mut n_ = 0;
        for pose in &mut c.poses {
            let before = pose.clone();
            for (t, n) in pose.iter_mut().zip(&c.names) {
                for r in roots.iter().filter(|r| *n == **r || rest.below(*n, &[**r])) { let o = before[place[r]].t; t.t = o + (t.t - o) * by; t.s = t.s * by; n_ += 1; }
            }
            let ways: Vec<V3> = with.iter().map(|w| skin(w.1, pose) - skin(w.1, &before)).collect();
            with.iter().zip(ways).for_each(|(w, d)| pose[w.0].t = pose[w.0].t + d);
        }
        println!("breasts x{by}: {n_} bones, {} of the clothes go with them", with.len());
    }
    for (i, s) in worn.cloth.iter().enumerate() {
        let lost: Vec<String> = s.names.iter().filter(|n| rest.whole(**n).is_none()).map(|n| format!("{n:08x}")).collect();
        let (lo, hi) = s.made.iter().fold((V3::ZERO + s.made[0], s.made[0]), |a, p| (a.0.min(*p), a.1.max(*p)));
        println!("cloth {i}: {} points, from {:.2} to {:.2} up, {:.2} wide; bones not known here: {lost:?}", s.made.len(), lo.z, hi.z, hi.x - lo.x);
    }
    let read = t.elapsed();
    // PRESS=mm: skin pressed in along a line over the chest at the height LINE, and bulging over it, as vi_body would say it. PRESSED=1: already
    // when the outfit is taken on.
    let (pressed, line) = (var("PRESS", 0.0) / 1e3, var("LINE", 0.25));
    // WAYS_OF=file: the press comes from there instead, lines of f32 x y z dx dy dz; each point takes that of the nearest three.
    let list: Vec<(V3, V3)> = std::env::var("WAYS_OF").map_or(Vec::new(), |f| std::fs::read(f).unwrap().chunks_exact(24).map(|b| { let v = |k: usize| f32::from_le_bytes(b[4 * k..4 * k + 4].try_into().unwrap()); (v3(v(0), v(1), v(2)), v3(v(3), v(4), v(5))) }).collect());
    // WAYS_TO=file: and goes from there to this one and back, WAYS_HZ times a second; her skin is drawn PLAG frames after the clothes were told.
    let list: Vec<(V3, V3, V3)> = { let to: Vec<V3> = std::env::var("WAYS_TO").map_or(Vec::new(), |f| std::fs::read(f).unwrap().chunks_exact(24).map(|b| { let v = |k: usize| f32::from_le_bytes(b[4 * k..4 * k + 4].try_into().unwrap()); v3(v(3), v(4), v(5)) }).collect()); list.iter().enumerate().map(|(i, l)| (l.0, l.1, to.get(i).map_or(V3::ZERO, |t| *t - l.1))).collect() };
    let turns = std::env::var("WAYS_TO").is_ok();
    let mut cells: HashMap<[i32; 3], Vec<usize>> = HashMap::new();
    let cell = |m: V3| [m.x, m.y, m.z].map(|v| (v / 0.012).floor() as i32);
    list.iter().enumerate().for_each(|(i, l)| cells.entry(cell(l.0)).or_default().push(i));
    let from_list = !list.is_empty();
    let way = move |m: V3, by: f32| -> V3 { if from_list { let c = cell(m); let mut near: Vec<(f32, usize)> = (0..27).flat_map(|k| cells.get(&[c[0] + k % 3 - 1, c[1] + k / 3 % 3 - 1, c[2] + k / 9 - 1]).into_iter().flatten()).map(|i| ((list[*i].0 - m).norm2(), *i)).collect(); near.sort_by(|a, b| a.0.total_cmp(&b.0)); let (mut sum, mut all) = (V3::ZERO, 0.0f32); for (d, i) in near.iter().take(3) { let w = 1.0 / (d + 1e-8); sum = sum + (list[*i].1 + list[*i].2 * by) * w; all += w } return if all > 0.0 { sum * (1.0 / all) } else { V3::ZERO }; } let soft = |v: f32| v.clamp(0.0, 1.0) * v.clamp(0.0, 1.0) * (3.0 - 2.0 * v.clamp(0.0, 1.0)); let edge = soft((-0.03 - m.y) / 0.04) * soft((0.17 - m.x.abs()) / 0.04); let u = |z: f32, w: f32| (-((m.z - z) / w).powi(2)).exp(); v3(0.0, edge * pressed * (u(line, 0.008) * 0.5 - u(line + 0.025, 0.018)), 0.0) * by };
    let mesh = worn.skin.iter().flat_map(|k| k.parts.first().map(|p| (p.at.points, k.made[..p.own.len()].to_vec()))).max_by_key(|p| p.1.iter().filter(|m| m.y < -0.04 && m.x.abs() < 0.15 && (0.2..0.3).contains(&m.z)).count()).unwrap();
    let press = |share: f32| ogc_cloth::press::Press::new(mesh.0, mesh.1.iter().enumerate().map(|(i, m)| (i as u32, way(*m, share))).filter(|b| b.1.norm() > 1e-5).collect());
    if pressed > 0.0 {
        println!("press: {} points of the skin", press(1.0).by.len());
        if std::env::var("PRESSED").is_ok() {
            let clean = scene::Scene::new(&worn, &rest, &Default::default()).unwrap();
            let k = worn.skin.iter_mut().find(|k| k.parts[0].at.points == mesh.0).unwrap();
            k.made.iter_mut().take(mesh.1.len()).for_each(|m| *m = *m + way(*m, 1.0));
            if let Some(near) = &mut k.near { near.made.iter_mut().for_each(|m| *m = *m + way(*m, 1.0)); }
            let off = |p: &ogc_cloth::press::Press| { let s = scene::Scene::new(&worn, &rest, p).unwrap(); let mut d: Vec<f32> = s.rig.skin_made.iter().zip(&clean.rig.skin_made).map(|(a, b)| (*a - *b).norm() * 1e3).filter(|d| *d > 0.0).collect(); d.sort_by(f32::total_cmp); let n = d.len(); format!("{n} points: half {:.2} 90% {:.2} 99% {:.2} most {:.2} mm", d[n / 2], d[n * 9 / 10], d[n * 99 / 100], d[n - 1]) };
            println!("skin as made against the skin without a press: {}; if the press is not told: {}", off(&press(1.0)), off(&Default::default()));
            return;
        }
    }
    // vi-NN.bin beside the outfit: the press and the sizes as vi_body said them at the mark. NOVI=1: as if it were not there.
    let args: Vec<String> = std::env::args().collect();
    let vi = args.get(3).filter(|_| args[1] == "mark" && std::env::var("NOVI").is_err()).and_then(|f| std::fs::read(f.replace("outfit-", "vi-")).ok()).and_then(|b| ogc_cloth::mark::Vi::read(&b));
    let mut sizes = ogc_cloth::size::all(&worn);
    if let Some(vi) = &vi {
        if std::env::var("SIZE").is_err() {
            for (s, size) in worn.skin.iter().chain(&worn.cloth).zip(&mut sizes).filter(|p| !p.0.trunk) {
                *size = s.drawables.iter().filter_map(|d| vi.sizes.iter().find(|v| v.0 == *d as u64 && (v.1 - 1.0).abs() > ogc_cloth::size::SAME)).next().map_or(1.0, |v| v.1.clamp(0.5, 1.3));
            }
        }
        println!("vi_body at the mark: {} points of the skin pressed, sizes {sizes:?}", vi.press.by.len());
    }
    let said = vi.map(|v| v.press).filter(|_| pressed == 0.0);
    // OSIZE=1.3: the size of what lies over another garment.
    if let Ok(o) = std::env::var("OSIZE") {
        let of = ogc_cloth::over::order(&worn.skin.iter().chain(&worn.cloth).collect::<Vec<_>>());
        println!("layers {of:?}");
        of.iter().filter(|l| l.1).for_each(|l| sizes[l.0] = o.parse().unwrap());
    }
    let worn = ogc_cloth::size::sized(&worn, &sizes);
    let at_mark = said.clone().unwrap_or_default();
    let mut s = match scene::Scene::new(&worn, &rest, &at_mark) { Ok(s) => s, Err(e) => { println!("NOTHING to do: {e}"); return } };
    s.said.iter().for_each(|s| println!("{s}"));
    println!("read {:.0} ms, set up {:.0} ms", read.as_secs_f32() * 1e3, (t.elapsed() - read).as_secs_f32() * 1e3);
    // A bone the person lacks stays as made on the one it hangs on.
    let find = |n: u32| c.names.iter().position(|m| *m == n);
    let slot = |n: u32| match find(n) {
        Some(i) => (i, None),
        None => {
            // Up to the first bone the person has.
            let Some(m) = rest.0.get(&n) else { return (0, None) };
            let (mut up, mut local) = (m.parent, m.local);
            loop {
                let Some(u) = up else { return (0, None) };
                if let Some(i) = find(u) { return (i, Some(local)) }
                let Some(m) = rest.0.get(&u) else { return (0, None) };
                (up, local) = (m.parent, Trs::of(&m.local.matrix().after(&local.matrix())));
            }
        }
    };
    // Better, as clothes' bones on her chest go with it: each goes with the skin next to it. ASMADE=1: not so.
    const BIG: usize = 1 << 20;
    let body = worn.skin.iter().max_by_key(|s| s.made.len()).unwrap();
    let with = |n: u32| -> Option<(Vec<(usize, f32, Aff)>, Aff)> {
        let made = rest.whole(n)?;
        let v = (0..body.made.len()).min_by(|a, b| (body.made[*a] - made.t).norm2().total_cmp(&(body.made[*b] - made.t).norm2()))?;
        if (body.made[v] - made.t).norm() > 0.08 { return None }
        let on = body.hang[v].iter().filter(|h| h.1 > 0.0).map(|h| { let n = body.names[h.0 as usize]; Some((find(n)?, h.1, rest.whole(n)?.inverse()?)) }).collect::<Option<Vec<_>>>()?;
        Some((on, made))
    };
    let goes = |g: &(Vec<(usize, f32, Aff)>, Aff), pose: &Pose| { let mut m = Aff::ZERO; g.0.iter().for_each(|(i, w, undo)| m.add(&pose[*i].matrix().after(undo), *w)); Trs::of(&m.after(&g.1)) };
    // DONOR=file: where bones that this person lacks were on her chest in another outfit's report; GIVE=file writes such a file.
    let chest = find(0xfa0cc6e4);
    if let (Ok(f), Some(k)) = (std::env::var("GIVE"), chest) {
        let back = c.poses[0][k].matrix().inverse().unwrap();
        std::fs::write(f, c.names.iter().zip(&c.poses[0]).map(|(n, t)| { let l = back.after(&t.matrix()); let t = Trs::of(&l); format!("{n} {} {} {} {} {} {} {} {} {} {}\n", t.q[0], t.q[1], t.q[2], t.q[3], t.t.x, t.t.y, t.t.z, t.s.x, t.s.y, t.s.z) }).collect::<String>()).unwrap();
        return;
    }
    let guess: std::cell::RefCell<Vec<(Vec<(usize, f32, Aff)>, Aff)>> = Default::default();
    let slot = |n: u32| { let old = slot(n); if old.1.is_none() || std::env::var("ASMADE").is_ok() { return old } match with(n) { Some(g) => { let mut all = guess.borrow_mut(); all.push(g); (BIG + all.len() - 1, old.1) } None => old } };
    if std::env::var("LOST").is_ok() {
        // How well that tells where the bones are that the person does have.
        for n in worn.cloth.iter().flat_map(|c| &c.names).chain(c.names.iter()).collect::<HashSet<_>>() {
            let (Some(i), Some(g), Some(m)) = (find(*n), with(*n), rest.0.get(n)) else { continue };
            let Some(up) = m.parent.and_then(find) else { continue };
            if g.1.t.y > -0.03 || g.1.t.z < 0.1 || g.1.t.z > 0.4 || g.1.t.x.abs() > 0.17 { continue }
            let (is, new, old) = (c.poses[0][i].t, goes(&g, &c.poses[0]).t, c.poses[0][up].matrix().after(&m.local.matrix()).t);
            println!("LOST {n:08x} at {:.2?}: off by {:.0} mm with the skin, {:.0} as made", g.1.t, (new - is).norm() * 1e3, (old - is).norm() * 1e3);
        }
    }
    let slots: Vec<_> = s.names.iter().map(|n| slot(*n)).collect();
    println!("{} of {} bones guessed from the skin", slots.iter().filter(|s| s.0 >= BIG).count(), slots.len());
    println!("{} of {} bones stay as made", slots.iter().filter(|s| s.1.is_some()).count(), slots.len());
    let bones = |slots: &[(usize, Option<Trs>)], pose: &Pose| -> Pose { slots.iter().map(|&(i, local)| if i >= BIG { goes(&guess.borrow()[i - BIG], pose) } else { local.map_or(pose[i], |l| Trs::of(&pose[i].matrix().after(&l.matrix()))) }).collect() };

    // What is looked at: of each piece the drawable with most detail.
    let mut seen: Vec<Seen> = Vec::new();
    let main = worn.skin.iter().max_by_key(|s| s.made.len()).unwrap();
    let skin = ogc::contact::Body::new(main.made.len(), &main.tris, &main.made);
    let all_levels = std::env::var("LEVELS").is_ok() || std::env::var("SHADE").is_ok();
    let groups: Vec<&[Found]> = c.found.chunk_by(|a, b| a.piece == b.piece && (!all_levels || a.word == b.word)).collect();
    for g in groups {
        let mid = std::env::var("MID").is_ok();
        let Some(mut best) = g.iter().filter(|f| !mid || f.word == 3 || g.len() < 3).filter_map(|f| Shape::read(&f.models)).max_by_key(|s| s.made.len()) else { continue };
        let (piece, level) = (g[0].piece, g[0].word);
        let (Some(at), layer) = (best.parts.first().map(|p| p.at.points), 0) else { continue };
        if let Some(k) = worn.skin.iter().find(|k| k.parts.iter().any(|p| p.at.points == at)) { (best.across, best.cups, best.trunk) = (k.across, k.cups, k.trunk); }
        let is_skin = worn.skin.iter().any(|s| s.parts.iter().any(|p| p.at.points == at));
        let layer = if is_skin { layer } else if let Some(l) = s.layer_of(at).filter(|l| *l != scene::SUIT) { l + 1 } else { continue };
        let flip = best.tris.iter().map(|t| {
            let [a, b, c] = t.map(|v| best.made[v as usize]);
            let n = skin.nearest((a + b + c) / 3.0, 0.5).map_or(V3::ZERO, |n| n.1);
            if layer > 0 && (b - a).cross(c - a).dot(n) < 0.0 { -1.0 } else { 1.0 }
        }).collect();
        println!("  looked at: layer {layer}, {} points", best.made.len());
        seen.push(Seen { piece, level, bones: best.names.iter().map(|n| slot(*n)).collect(), shape: best, layer, flip });
    }
    if std::env::var("CAPS").is_ok() {
        // Sheets of each garment by themselves, with how deep they were made under the skin.
        for v in seen.iter().filter(|v| v.layer > 0) {
            let key = |i: usize| { let p = v.shape.made[i]; [p.x, p.y, p.z].map(|c| (c / 2e-5).round() as i32) };
            let mut of: HashMap<[i32; 3], usize> = HashMap::new();
            let id: Vec<usize> = (0..v.shape.made.len()).map(|i| *of.entry(key(i)).or_insert(i)).collect();
            let mut up: Vec<usize> = (0..id.len()).collect();
            fn root(up: &mut [usize], mut i: usize) -> usize { while up[i] != i { up[i] = up[up[i]]; i = up[i] } i }
            for t in &v.shape.tris { for k in 1..3 { let (a, b) = (root(&mut up, id[t[0] as usize]), root(&mut up, id[t[k] as usize])); up[a] = b; } }
            let mut parts: HashMap<usize, Vec<usize>> = HashMap::new();
            for i in 0..id.len() { if id[i] == i { let r = root(&mut up, i); parts.entry(r).or_default().push(i); } }
            let mut parts: Vec<_> = parts.into_values().filter(|p| p.len() > 3).collect();
            parts.sort_by_key(|p| std::cmp::Reverse(p.len()));
            println!("layer {}: {} sheets", v.layer, parts.len());
            for p in parts.iter() {
                let mut h: Vec<f32> = p.iter().map(|&i| skin.height(v.shape.made[i], 0.15).map_or(99.0, |h| h * 1e3)).collect();
                h.sort_by(f32::total_cmp);
                if h[0] < -8.0 { let c = p.iter().fold(V3::ZERO, |a, &i| a + v.shape.made[i]) * (1e3 / p.len() as f32); println!("   {} points about [{:.0} {:.0} {:.0}]: deepest {:.0}, 10% {:.0}, half {:.0}, 90% {:.0}, highest {:.0} mm", p.len(), c.x, c.y, c.z, h[0], h[h.len() / 10], h[h.len() / 2], h[h.len() * 9 / 10], h[h.len() - 1]); }
            }
        }
        return;
    }
    if std::env::var("BONES").is_ok() {
        // How the bones that carry the front go from one mark to the next, against the one that carries most of the back.
        let main = |v: &Seen, f: &dyn Fn(V3) -> bool| -> Vec<(usize, f32)> {
            let mut w = HashMap::<usize, f32>::new();
            for (h, m) in v.shape.hang.iter().zip(&v.shape.made) { if f(*m) { h.iter().for_each(|h| *w.entry(h.0 as usize).or_default() += h.1); } }
            let mut w: Vec<_> = w.into_iter().collect(); w.sort_by(|a, b| b.1.total_cmp(&a.1)); w
        };
        let skin = seen.iter().filter(|s| s.layer == 0).max_by_key(|s| s.shape.made.len()).unwrap();
        let back = main(skin, &|m| m.y > 0.05 && (0.2..0.35).contains(&m.z))[0].0;
        for v in seen.iter() {
            let front = main(v, &|m| m.y < -0.08 && (m.x.abs() - 0.1).abs() < 0.06 && (0.18..0.32).contains(&m.z));
            if front.is_empty() { continue; }
            println!("layer {}", v.layer);
            for (b, w) in front.iter().take(7) {
                let of = |p: &Pose| { let (r, a) = (bones(&skin.bones, p)[back].matrix(), bones(&v.bones, p)[*b].matrix()); let l = r.inverse().unwrap().after(&a); (l.t * 1e3, l.m[0]) };
                let all: Vec<_> = c.poses.iter().step_by(var("WAYS", 10.0) as usize).map(of).collect();
                println!("   {:08x} weight {w:.0}: {}", v.shape.names[*b], all.iter().map(|a| { let (d, r) = (a.0 - all[0].0, (a.1 - all[0].1).norm() * 57.3); format!("{:.1} {:.1} {:.1} mm {r:.1} deg", d.x, d.y, d.z) }).collect::<Vec<_>>().join(" | "));
            }
        }
        return;
    }
    let mut cover = Vec::new();
    through(&seen.iter().map(|s| s.shape.made.clone()).collect::<Vec<_>>(), &seen, &mut cover);

    let mut p = scene::params(var("IT", 3.0) as u32, var("PARTS", 4.0) as u32);
    if let Ok(mm) = std::env::var("BETWEEN") { let v = mm.parse::<f32>().unwrap() * 1e-3; (p.radii.rq, p.radii.between) = (v, v); }
    ogc_cloth::sway::on(std::env::var("NOSWING").is_err());
    if std::env::var("CLOCK").is_ok() {
        // As in the running game: frames, updates that take their time, answers that are seen late. The body swings from the
        // first mark to the last one and back `HZ` times a second.
        let (dt, took, rest_share, hz) = (1.0 / var("FPS", 30.0), var("TOOK", 0.026), var("REST", 1.0), var("HZ", 2.5));
        let (a, b) = (&c.poses[0], c.poses.last().unwrap());
        // WALK=n: through all poses instead, n of them a second.
        let walk = var("WALK", 0.0);
        let tape = moved();
        let at_the_mark = said.clone().unwrap_or_default();
        let real = |t: f32| -> Pose { if let Some(m) = &tape { let (i, k, u) = moment(m, t); return c.poses[i].iter().zip(&c.poses[k]).map(|(a, b)| a.toward(b, u)).collect(); } if walk > 0.0 { let k = (t * walk).max(0.0); let n = c.poses.len(); let (i, u) = (k as usize, k.fract()); return c.poses[i % n].iter().zip(&c.poses[(i + 1) % n]).map(|(a, b)| a.toward(b, u)).collect(); } let u = (1.0 - (t * hz * std::f32::consts::TAU).cos()) / 2.0 * var("SIZE", 1.0); a.iter().zip(b).map(|(a, b)| a.toward(b, u)).collect() };
        // SWING=mm: her breasts swing up and down by that much each way, `RUN_HZ` steps a second, and to the sides once in two of
        // them, as in a run; the clothes' bones take the share vi_body gives them.
        let swing = var("SWING", 0.0) * 1e-3;
        let along: Vec<[f32; 2]> = { let roots = ["SEC_L_Full_Breast", "SEC_R_Full_Breast"].map(ogc_cloth::bones::joaat); c.names.iter().map(|n| { let on = |k: usize| *n == roots[k] || rest.below(*n, &[roots[k]]); if on(0) { return [1.0, 0.0] } if on(1) { return [0.0, 1.0] } match FOLLOW.iter().find(|f| ogc_cloth::bones::joaat(f.0) == *n) { Some((_, 0, w)) => [*w, 0.0], Some((_, 1, w)) => [0.0, *w], Some((_, _, w)) => [w / 2.0, w / 2.0], None => [0.0; 2] } }).collect() };
        if swing > 0.0 { println!("SWING: {} bones of the breasts, {} of the clothes", along.iter().filter(|a| a[0] + a[1] == 1.0).count(), along.iter().filter(|a| a[0] + a[1] > 0.0 && a[0] + a[1] < 0.99).count()) }
        let ribs = c.names.iter().position(|n| *n == ogc_cloth::bones::joaat("SKEL_Spine3")).unwrap();
        let ribs_made = rest.whole(c.names[ribs]).and_then(|m| m.inverse()).unwrap();
        let real = |t: f32| -> Pose {
            let mut p = real(t);
            // PUSH="in up" (mm): so far a small top pushes the breasts to the middle, back and up, all the time.
            if let Ok(v) = std::env::var("PUSH") {
                let v: Vec<f32> = v.split(' ').map(|v| v.parse::<f32>().unwrap() * 1e-3).collect();
                let m = p[ribs].matrix().after(&ribs_made);
                for k in 0..2 { let by = m.point(v3(if k == 0 { -v[0] } else { v[0] }, v[1], v[2])) - m.point(V3::ZERO); p.iter_mut().zip(&along).filter(|x| x.1[k] > 0.0).for_each(|(t, a)| t.t = t.t + by * if a[k] > var("PUSH_ALL", 9.0) { 1.0 } else { a[k] }); }
            }
            if t == 0.0 && std::env::var("FACES").is_ok() { let m = p[ribs].matrix().after(&ribs_made); eprintln!("FACES {:?}", m.point(v3(0.0, -1.0, 0.0)) - m.point(V3::ZERO)); }
            // GAIT=n: she walks at n steps a second, up and down, from side to side and turning, until STOP seconds; LEAN=deg: bent forward.
            let (gait, stop) = (var("GAIT", 0.0), var("STOP", 1e9));
            if gait > 0.0 || var("LEAN", 0.0) != 0.0 {
                let w = t.min(stop) * gait * std::f32::consts::TAU;
                let k = if t > stop { (1.0 - (t - stop) / 0.2).max(0.0) } else { 1.0 };
                let (up, side, turn) = (0.018 * w.sin() * k, 0.02 * (w / 2.0).sin() * k, 0.12 * (w / 2.0 + 0.5).sin() * k);
                let (s, c) = turn.sin_cos();
                let (ls, lc) = (var("LEAN", 0.0).to_radians() * (t / 0.6).clamp(0.0, 1.0)).sin_cos();
                let yaw = ogc_cloth::bones::Aff { m: [v3(c, s, 0.0), v3(-s, c, 0.0), v3(0.0, 0.0, 1.0)], t: v3(side, 0.0, up) };
                let lean = ogc_cloth::bones::Aff { m: [v3(1.0, 0.0, 0.0), v3(0.0, lc, ls), v3(0.0, -ls, lc)], t: V3::ZERO };
                let m = yaw.after(&lean);
                p.iter_mut().for_each(|b| *b = Trs::of(&m.after(&b.matrix())));
            }
            if swing > 0.0 {
                let w = t * var("RUN_HZ", 2.7) * std::f32::consts::TAU;
                let m = p[ribs].matrix().after(&ribs_made);
                let axis = |v: V3| m.point(v) - m.point(V3::ZERO);
                for (k, d) in [(0usize, 0.0f32), (1, 0.5)] {
                    // Falls slower than it is caught, and one breast is a little behind the other.
                    let by = v3(0.35 * (w / 2.0).sin(), -0.25 * (w - d + 0.8).sin(), (w - d).sin() + 0.25 * (2.0 * (w - d)).sin()) * swing;
                    let by = axis(by);
                    p.iter_mut().zip(&along).filter(|x| x.1[k] > 0.0).for_each(|(t, a)| t.t = t.t + by * a[k]);
                }
            }
            p
        };
        let (mut free, mut used, mut waits, mut shown) = (0.0f32, -1i32, Vec::<(f32, std::sync::Arc<ogc_cloth::ride::Held>)>::new(), None::<std::sync::Arc<ogc_cloth::ride::Held>>);
        let mut rider = ogc_cloth::ride::Rider::default();
        // FALL=m: from 6 frames after the first one shown she falls so far and stands again. HOP=m/s: she jumps up instead.
        let mut falls = ogc_cloth::lift::Falls::default();
        let mut moves = ogc_cloth::world::Moves::default();
        let high = |t: f32| { let t = (t - (var("FROM", 60.0) + 6.0) * dt).max(0.0); let hop = var("HOP", 0.0); if hop > 0.0 { (hop * t - 4.905 * t * t).max(0.0) } else { -(4.905 * t * t).min(var("FALL", 0.0)) } };
        // The press comes and goes with the swing. IGNORE=1: the clothes are not told.
        let share = |t: f32| if turns { (1.0 - (t * var("WAYS_HZ", 1.8) * std::f32::consts::TAU).cos()) / 2.0 } else if from_list { 1.0 } else if pressed > 0.0 { 0.6 + 0.4 * (t * hz * std::f32::consts::TAU).cos() } else { 0.0 };
        let moved_told = moved();
        let told = |t: f32| if std::env::var("IGNORE").is_ok() { Default::default() } else if let Some(m) = moved_told.as_ref() { (*m[moment(m, t).0].press).clone() } else if pressed > 0.0 { press(share(t)) } else { said.clone().unwrap_or_default() };
        let mut before: Vec<V3> = Vec::new();
        let mut past: Vec<Vec<V3>> = Vec::new();
        let mut film: Vec<(Vec<Vec<V3>>, Vec<Vec<V3>>)> = Vec::new();
        let mut every_pair = std::collections::BTreeMap::<String, (f32, f32)>::new();
        let (ride, mut rode, mut work) = (std::env::var("RIDE").is_ok(), 0.0f32, 0.0f32);
        let (from, frames) = (var("FROM", 60.0) as i32, var("FRAMES", 20.0) as i32);
        let (mut sum, mut most, mut all, mut others) = (0.0, 0.0f32, Vec::new(), [0.0f32; 3]);
        // UNEVEN=u: frames that come up to that share of a frame early or late.
        let when = |k: i32| (k as f32 + (k as f32 * 2.4).sin() * var("UNEVEN", 0.0)) * dt;
        for f in 0..from + frames {
            let t = when(f);
            // Everything the solver did up to now.
            while free <= t && used < f {
                let k = ((free / dt).floor() as i32).max(used + 1);
                if k > f { break; }
                let start = free.max(k as f32 * dt);
                used = k;
                let known: Vec<_> = (0..3).filter(|i| k - i >= 0).map(|i| (std::time::Duration::from_secs_f32(i as f32 * dt), bones(&slots, &real((k - i) as f32 * dt)))).collect();
                let by = if std::env::var("FORESEE").is_ok() { (start - k as f32 * dt) + took + took * (1.0 + rest_share) / 2.0 + dt * var("PLUS", 1.0) } else { 0.0 };
                let c0 = Instant::now();
                s.step(&ogc_cloth::foresee::foresee(&known, std::time::Duration::from_secs_f32(by)), &told(k as f32 * dt), &p);
                if f >= from { eprintln!("STEP {:.1}", c0.elapsed().as_secs_f32() * 1e3); }
                let c = Instant::now();
                let held = std::sync::Arc::new(s.held());
                work = work.max(c.elapsed().as_secs_f32() * 1e3);
                waits.push((start + took, held));
                free = start + took * (1.0 + rest_share);
            }
            while waits.first().is_some_and(|w| w.0 <= t) { shown = Some(waits.remove(0).1); }
            // SLIDEAT=s: a mod takes the shorts down from that second on, along Immersive Undress's skirt curve at RATE.
            if let Ok(t0) = std::env::var("SLIDEAT").map(|v| v.parse::<f32>().unwrap()) {
                let x = (t - t0) * var("RATE", 0.7);
                let c = [(0.5, 0.0), (0.7, 0.12), (0.83, 0.23), (0.96, 0.35), (1.1, 0.6), (1.2, 0.85), (1.34f32, 1.0f32)];
                let u = match c.iter().position(|p| x < p.0) { Some(0) => 0.0, Some(i) => c[i - 1].1 + (c[i].1 - c[i - 1].1) * (x - c[i - 1].0) / (c[i].0 - c[i - 1].0), None => 1.0 };
                ogc_cloth::slide::ogc_cloth_slide(u);
            }
            if f < from { continue; }
            // The bones are drawn `LATE` frames after the ones a script can read.
            let pose = real(when(f + var("LATE", 0.0) as i32));
            let held = shown.as_ref().unwrap();
            let c = Instant::now();
            let moved = if ride {
                let back = var("BACK", 1.0);
                let k = f - back as i32;
                let known: Vec<_> = (0..3).map(|i| (std::time::Duration::from_secs_f32(when(k) - when(k - i)), bones(&slots, &real(when(k - i))))).collect();
                // RUNS=m/s: from 6 to 36 frames after the first one shown she goes forward; SPIN=rad/s: and turns.
                { let at = |t: f32| { let t = (t - (var("FROM", 60.0) + 6.0) * dt).clamp(0.0, 30.0 * dt); let (v, w) = (var("RUNS", 0.0), var("SPIN", 0.0)); ogc_cloth::world::Place { x: 0.0, y: f64::from(v * t), turn: w * t } };
                  rider.goes = moves.next(Some(at(when(k))), when(k) - when(k - 1)); }
                rider.fall = falls.next(Some(high(when(k))), when(k) - when(k - 1));
                rider.ride(&s.rig, held, &ogc_cloth::foresee::foresee(&known, known[1].0.mul_f32(var("RPLUS", 2.0))), &told(when(k)), known[1].0.as_secs_f32())
            } else { let mut m = held.moved.clone(); m.resize(m.len() + s.rig.skin_made.len(), V3::ZERO); m };
            // HELDUP=n: once in n frames the meshes of the outer garment go a frame late, as when time runs out.
            let was = std::mem::replace(&mut before, moved.clone());
            let late = var("HELDUP", 0.0) as i32;
            let stale = late > 0 && f % late == 0 && !was.is_empty();
            rode = rode.max(c.elapsed().as_secs_f32() * 1e3); if f > from { eprintln!("RODE {:.2}", c.elapsed().as_secs_f32() * 1e3); }
            let shapes: Vec<Vec<V3>> = seen.iter().map(|v| {
                let mut made = v.shape.made.clone();
                let mut from = 0;
                if v.layer > 0 || v.shape.moves() { for part in v.shape.parts.iter().take(v.shape.main) {
                    let t = s.targets.iter().find(|t| t.part.at.points == part.at.points).unwrap();
                    for (o, q) in made[from..].iter_mut().zip(&t.pack(|v| if stale && v < s.rig.made.len() && v >= s.rig.from[s.rig.from.len() - 2] { was[v] } else { moved[v] }).0[garment::BOX_WORDS..]) { let u = t.part.packing.unpack(*q); *o = v3(u[0] as f32, u[1] as f32, u[2] as f32); }
                    from += part.own.len();
                } }
                made
            }).collect();
            let at: Vec<Vec<V3>> = seen.iter().zip(&shapes).map(|(v, made)| {
                let m: Vec<Aff> = bones(&v.bones, &pose).iter().zip(&v.shape.names).map(|(t, n)| t.matrix().after(&rest.whole(*n).and_then(|a| a.inverse()).unwrap_or(Aff::ZERO))).collect();
                // A tight top counts as layer 0 too, but the press is about her skin only.
                if pressed > 0.0 && v.layer == 0 && !v.shape.moves() {
                    let by = share(when(f + if turns { var("PLAG", 1.0) as i32 - var("BACK", 1.0) as i32 } else { var("LATE", 0.0) as i32 }));
                    let made: Vec<V3> = made.iter().map(|m| *m + way(*m, by)).collect();
                    return points(&v.shape, &made, &m);
                }
                if let Some(t) = &tape {
                    // Her skin is drawn `LATE` frames on, like the bones.
                    let now = &t[moment(t, when(f + var("LATE", 0.0) as i32)).0].press;
                    return points(&v.shape, &as_then(&v.shape, made.clone(), &at_the_mark, now), &m);
                }
                points(&v.shape, made, &m)
            }).collect();
            // FARS=n: the meshes for a distance of what swings, as fresh as can be and n frames old: how far their points are from the
            // middle one's where both are, and the longest face, mm.
            if let Ok(old) = std::env::var("FARS").map(|n| n.parse::<usize>().unwrap()) {
                past.push(moved.clone());
                let worst = |x: &[V3], y: &[V3], tris: &[[u32; 3]]| { let mut d: Vec<f32> = x.iter().map(|p| y.iter().map(|q| (*p - *q).norm2()).fold(f32::MAX, f32::min).sqrt() * 1e3).collect(); d.sort_by(f32::total_cmp); let e = tris.iter().flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]).map(|(a, b)| (x[a as usize] - x[b as usize]).norm()).fold(0.0, f32::max) * 1e3; format!("{:.0}/{:.0} longest {e:.0}", d[d.len() * 9 / 10], d[d.len() - 1]) };
                for (i, v) in seen.iter().enumerate().filter(|(_, v)| ogc_cloth::sway::kind(&v.shape).is_some()) {
                    let Some(file) = found_all.iter().find(|f| f.iter().flat_map(|m| &m.geometries).any(|g| g.points == v.shape.parts[0].at.points)) else { continue };
                    for level in 1..8 {
                        let m: Vec<_> = file.iter().filter(|m| m.level == level).map(|m| { let mut m = m.clone(); m.level = 0; m }).collect();
                        let Some(far) = Shape::read(&m).filter(|s| !s.made.is_empty()) else { continue };
                        let theirs: Vec<Aff> = bones(&far.names.iter().map(|n| slot(*n)).collect::<Vec<_>>(), &pose).iter().zip(&far.names).map(|(t, n)| t.matrix().after(&rest.whole(*n).and_then(|a| a.inverse()).unwrap_or(Aff::ZERO))).collect();
                        let of = |by: &Vec<V3>, up: f32| { let mut made = far.made.clone(); let mut from = 0; for part in far.parts.iter() { let Some(t) = s.targets.iter().find(|t| t.part.at.points == part.at.points) else { println!("no target"); continue }; for (o, q) in made[from..].iter_mut().zip(&t.pack_turned(|v| by[v], &s.rig.made, s.rig.turned_over(t.on(), up), if std::env::var("NOAPART").is_ok() { (&[], &[]) } else { rider.stood() }).0[garment::BOX_WORDS..]) { let u = t.part.packing.unpack(*q); *o = v3(u[0] as f32, u[1] as f32, u[2] as f32) } from += part.own.len() } points(&far, &made, &theirs) };
                        if f == from {
                            let used = |s: &Shape| { let mut c = vec![0.0f32; s.names.len()]; s.hang.iter().flatten().for_each(|h| c[h.0 as usize] += h.1); let mut c: Vec<(u32, f32)> = s.names.iter().copied().zip(c).filter(|c| c.1 > 0.0).collect(); c.sort_by(|a, b| b.1.total_cmp(&a.1)); c };
                            let mine = used(&v.shape);
                            println!("FARS made {} | bones of the middle one {}, of this {}, not in the middle one {:?}, unknown {:?}", worst(&far.made, &v.shape.made, &far.tris), mine.len(), used(&far).len(), used(&far).iter().filter(|b| !mine.iter().any(|m| m.0 == b.0)).map(|b| (format!("{:08x}", b.0), b.1 as i32, slot(b.0).1.is_some())).collect::<Vec<_>>(), used(&far).iter().filter(|b| rest.whole(b.0).is_none()).count());
                        }
                        let up = rider.up().0;
                        println!("FARS frame {} level {level}, {} points: game {} | fresh {} | old {}", f - from, far.made.len(), worst(&points(&far, &far.made, &theirs), &points(&v.shape, &v.shape.made, &{ let m: Vec<Aff> = bones(&v.bones, &pose).iter().zip(&v.shape.names).map(|(t, n)| t.matrix().after(&rest.whole(*n).and_then(|a| a.inverse()).unwrap_or(Aff::ZERO))).collect(); m }), &far.tris), worst(&of(&moved, up), &at[i], &far.tris), worst(&of(&past[past.len().saturating_sub(old + 1)], up), &at[i], &far.tris));
                    }
                }
            }
            {
                let m: Vec<Vec<V3>> = seen.iter().map(|v| { let m: Vec<Aff> = bones(&v.bones, &pose).iter().zip(&v.shape.names).map(|(t, n)| t.matrix().after(&rest.whole(*n).and_then(|a| a.inverse()).unwrap_or(Aff::ZERO))).collect(); match &tape { Some(t) => points(&v.shape, &as_then(&v.shape, v.shape.made.clone(), &at_the_mark, &t[moment(t, when(f + var("LATE", 0.0) as i32)).0].press), &m), None => points(&v.shape, &v.shape.made, &m) } }).collect();
                film.push((at.clone(), m));
            }
            // OUT=dir: what is worn and the skin as they are at last, and as the game has them: numbers of points and faces, points, points of the
            // game, faces.
            let every = var("EVERY", 0.0) as i32;
            if let Ok(to) = std::env::var("OUT").map(|o| if every > 0 { let o = format!("{o}/{}", f - from); let _ = std::fs::create_dir_all(&o); o } else { o }) && (f + 1 == from + frames || every > 0 && (f - from) % every == 0) { let (now, game) = film.last().unwrap(); for (i, v) in seen.iter().enumerate() {
                let mut b: Vec<u8> = [now[i].len() as u32, v.shape.tris.len() as u32].iter().flat_map(|n| n.to_le_bytes()).collect();
                b.extend([&now[i], &game[i], &v.shape.made, &shapes[i]].iter().flat_map(|p| p.iter()).flat_map(|p| [p.x, p.y, p.z]).flat_map(f32::to_le_bytes));
                let lid = worn.skin.iter().find(|s| s.trunk).and_then(|k| { let s = Shape { across: if v.layer == 0 { None } else { ogc_cloth::tent::across(&v.shape.made, &v.shape.tris) }, ..v.shape.clone() }; ogc_cloth::lid::of(&s, k) }).map(|l| l(&v.shape.made, &v.shape.tris));
                if let Some(l) = &lid { println!("LID piece {} level {}: {} faces", v.piece, v.level, l.iter().filter(|l| **l).count()); }
                b.extend(v.shape.tris.iter().enumerate().flat_map(|(i, t)| if lid.as_ref().is_some_and(|l| l[i]) { [t[0]; 3] } else { *t }).flat_map(|n| n.to_le_bytes()));
                std::fs::write(format!("{to}/{i}-layer{}-piece{}-level{}", v.layer, v.piece, v.level), b).unwrap();
            } if f + 1 == from + frames { return; } continue; }
            if std::env::var("NOSEE").is_ok() { continue; }
            if std::env::var("DEEP").is_ok() && f + 1 == from + frames {
                let raw = &film.last().unwrap().1;
                for (b, top) in seen.iter().enumerate().filter(|s| s.1.layer == 0) {
                    for (o, j) in seen.iter().enumerate().filter(|s| s.1.layer > 0 && s.1.level == 0) {
                        let mut mixed = at.clone(); mixed[b] = raw[b].clone();
                        for (how, x) in [("sent", &at), ("game", raw), ("sent over game's top", &mixed)] {
                            let tris: Vec<[u32; 3]> = top.shape.tris.iter().zip(&top.flip).map(|(t, f)| if *f < 0.0 { [t[0], t[2], t[1]] } else { *t }).collect();
                            let body = ogc::contact::Body::new(x[b].len(), &tris, &x[b]);
                            let mut d: Vec<(f32, usize)> = (0..x[o].len()).filter(|&v| { let m = j.shape.made[v]; m.y < -0.08 && m.x.abs() < 0.17 && (0.12..0.32).contains(&m.z) }).filter_map(|v| body.nearest(x[o][v], 0.04).map(|(q, n, _)| ((x[o][v] - q).dot(n) * 1e3, v))).collect();
                            d.sort_by(|a, b| a.0.total_cmp(&b.0));
                            if d.is_empty() { continue; }
                            let mut whole = std::collections::BTreeMap::<[i32; 3], usize>::new();
                            d.iter().filter(|d| d.0 < -3.0).for_each(|d| { let m = j.shape.made[d.1]; *whole.entry([m.x, m.y, m.z].map(|v| (v * 25.0).round() as i32 * 40)).or_default() += 1; });
                            println!("   more than 3 mm under, by place as made: {whole:?}");
                            println!("DEEP {how}: jacket over piece {}: {} points, under it {}, lowest {:.1}, 5% {:.1}, 25% {:.1}, half {:.1}", top.piece, d.len(), d.iter().filter(|d| d.0 < 0.0).count(), d[0].0, d[d.len() / 20].0, d[d.len() / 4].0, d[d.len() / 2].0);
                        }
                    }
                }
            }
            let say = visible(&at, &seen, "clock");
            let of = |k: &str| say.split(k).nth(1).map_or(0.0, |v| v.split_whitespace().next().unwrap().parse::<f32>().unwrap());
            let v = of("2 over 3: ");
            for (o, k) in others.iter_mut().zip(["0 over 1: ", "0 over 2: ", "0 over 3: "]) { *o += of(k) / frames as f32; }
            for w in say.lines().filter(|l| l.contains("seen through")).flat_map(|l| l.split("  ").skip(1)) { if let Some((k, n)) = w.split_once(": ") && let Ok(n) = n.trim().parse::<f32>() { let e = every_pair.entry(k.trim().to_owned()).or_insert((0.0f32, 0.0f32)); *e = (e.0 + n / frames as f32, e.1.max(n)); } }
            all.push(format!("{v:.0}")); sum += v; most = most.max(v);
            if f + 1 == from + frames { println!("last frame: {}", say.trim()); }
        }
        // SPLIT=1: how far from the middle the inner edges of each half of a jacket are, by row (last frame).
        if std::env::var("SPLIT").is_ok() && let Some((now, game)) = film.last() {
            let ribs = s.names.iter().position(|n| *n == ogc_cloth::bones::joaat("SKEL_Spine3")).unwrap();
            let last = bones(&slots, &real(when(from + frames - 1 + var("LATE", 0.0) as i32)));
            let back = last[ribs].matrix().after(&s.rig.bones[ribs].undo).inverse().unwrap();
            for (i, v) in seen.iter().enumerate().filter(|v| v.1.layer > 0 && v.1.layer < 9) {
                // Skin points right behind the jacket's front, and how many of those came out through it.
                for (b, low) in seen.iter().enumerate().filter(|b| b.1.layer < v.layer && b.1.shape.made.len() != 106 && b.1.level == 0 || b.1.layer == 0 && b.1.level == 0) { if b == i { continue }
                    for (name, x) in [("game", game), ("now", now)] {
                        let front = |m: &V3| m.y < -0.05 && m.x.abs() < 0.16 && (0.08..0.33).contains(&m.z);
                        let tris: Vec<[u32; 3]> = low.shape.tris.iter().zip(&low.flip).filter(|t| front(&low.shape.made[t.0[0] as usize])).map(|(t, f)| if *f < 0.0 { [t[0], t[2], t[1]] } else { *t }).collect();
                        let body = ogc::contact::Body::new(x[b].len(), &tris, &x[b]);
                        let (mut all, mut under, mut deep) = (0.0, 0.0, 0.0f32);
                        for t in v.shape.tris.iter().filter(|t| t.iter().all(|k| front(&v.shape.made[*k as usize]))) {
                            let [a, bb, c] = t.map(|k| x[i][k as usize]);
                            let area = (bb - a).cross(c - a).norm() * 0.5e4;
                            if let Some((q, n, _)) = body.nearest((a + bb + c) / 3.0, 0.05) { let h = ((a + bb + c) / 3.0 - q).dot(n); all += area; if h < 0.0 { under += area; deep = deep.min(h) } if h < -0.0015 && name == "now" && std::env::var("DEEPER").is_ok() { let m = v.shape.made[t[0] as usize]; let w = x[i][t[0] as usize]; println!("DEEPER [{:.0} {:.0} {:.0}] h {:.0} at {:.2} {:.2} {:.2}", m.x * 1e3, m.z * 1e3, -m.y * 1e3, h * 1e3, w.x, w.y, w.z) } }
                        }
                        println!("UNDER piece {} over {}/layer{} {name}: {under:.0} of {all:.0} cm2 under, deepest {:.0} mm", v.piece, low.piece, low.layer, deep * 1e3);
                    }
                }
                for (name, x) in [("made", None), ("game", Some(&game[i])), ("now", Some(&now[i]))] {
                    let p: Vec<V3> = (0..v.shape.made.len()).map(|k| x.map_or(v.shape.made[k], |x| back.point(x[k]))).collect();
                    let row = |z: f32, side: f32| (0..p.len()).filter(|k| (p[*k].z - z).abs() < 0.012 && p[*k].y < -0.05 && v.shape.made[*k].x * side > 0.0 && p[*k].x.abs() < 0.17).map(|k| (p[k].x * side * 1e3, -p[k].y * 1e3, v.shape.made[k])).min_by(|a, b| a.0.total_cmp(&b.0));
                    println!("SPLIT piece {} level {} {name:4} {}", v.piece, v.level, [0.08, 0.11, 0.14, 0.17, 0.2, 0.23, 0.26, 0.29, 0.32].map(|z| [1.0, -1.0].map(|s| row(z, s).map_or("--".into(), |r| format!("{:.0}^{:.0}[{:.0},{:.0},{:.0}]", r.0, r.1, r.2.x * 1e3, r.2.z * 1e3, -r.2.y * 1e3))).join("/")).join("  "));
                }
            }
        }
        // DIP=1: how far forward the cloth is at 7 places across, row by row, as the game has it and as sent (last frame).
        if std::env::var("DIP").is_ok() && let Some((now, game)) = film.last() {
            let ribs = s.names.iter().position(|n| *n == ogc_cloth::bones::joaat("SKEL_Spine3")).unwrap();
            let pose = bones(&slots, &real(when(from + frames - 1 + var("LATE", 0.0) as i32)));
            let pose_last = real(when(from + frames - 1 + var("LATE", 0.0) as i32));
            let back = pose[ribs].matrix().after(&s.rig.bones[ribs].undo).inverse().unwrap();
            // SHADE=1: how the cloth is lit. How well the game's way to pose a normal fits its own surface, and how much of the
            // front (seen from outside) looks into a lamp while its faces turn away from it: that lies in its own shadow.
            if std::env::var("SHADE").is_ok() { for (i, v) in seen.iter().enumerate().filter(|v| v.1.level != 0 && (v.1.layer > 0 || v.1.shape.moves()) && v.1.shape.made.len() != 106) {
                let m: Vec<Aff> = bones(&v.bones, &pose_last).iter().zip(&v.shape.names).map(|(t, n)| t.matrix().after(&rest.whole(*n).and_then(|a| a.inverse()).unwrap_or(Aff::ZERO))).collect();
                let hang = scene::bend(&m, &v.shape.hang);
                let (mut own, mut ours, mut slopes, mut lit) = (Vec::new(), Vec::new(), Vec::new(), 0);
                for part in v.shape.parts.iter().take(v.shape.main) {
                    let Some(l) = &part.look else { own.extend(vec![0; part.own.len()]); ours.extend(vec![0; part.own.len()]); slopes.extend(vec![ogc_cloth::shade::Slopes::default(); part.own.len()]); continue };
                    own.extend(&l.words);
                    match &l.slopes { Some((_, b)) => slopes.extend(b.chunks_exact(b.len() / l.words.len()).map(ogc_cloth::shade::slopes)), None => slopes.extend(vec![ogc_cloth::shade::Slopes::default(); l.words.len()]) }
                    let t = s.targets.iter().find(|t| t.part.at.points == part.at.points).unwrap();
                    if t.looks() { lit += 1; ours.extend(t.look(rider.turned())) } else { ours.extend(&l.words) }
                }
                let look = |words: &[u32], flat: bool, k: usize| -> V3 { ogc_cloth::shade::posed(&m, &hang[k], &v.shape.hang[k], if flat { &[[0.0; 2]; 7] } else { &slopes[k] }, v.shape.made[k], words[k])[0] };
                let outer: Vec<&[u32; 3]> = v.shape.tris.iter().filter(|t| { let [a, b, c] = t.map(|k| v.shape.made[k as usize]); let p = (a + b + c) / 3.0; p.y < -0.05 && p.x.abs() < 0.18 && (0.08..0.42).contains(&p.z) && t.iter().all(|k| own[*k as usize] >> 31 == 1) && skin.nearest(p, 0.1).is_some_and(|s| s.1.dot(ogc_cloth::shade::normal(own[t[0] as usize])) > 0.3) }).collect();
                let flat = lit == v.shape.main;
                for (name, x, words, flat) in [("game", &game[i], &own, false), ("old", &now[i], &own, false), ("now", &now[i], &ours, flat)] {
                    // FRONT=1: how many degrees off the light is, by where the cloth is, 5 mm by 1 cm.
                    if std::env::var("FRONT").is_ok() { for row in (18..34).rev() {
                        let cells: String = (-12..=12).map(|c| {
                            let at = back.inverse().unwrap().point(v3(c as f32 * 0.005 + 0.0013, -0.6, row as f32 * 0.01 + 0.005));
                            let way = back.inverse().unwrap().way(v3(0.0, 1.0, 0.0)).normalized();
                            v.shape.tris.iter().filter_map(|t| { let [p, q, r] = t.map(|k| x[k as usize]); hit(at, way, p, q, r).map(|d| (d, t)) }).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|h| h.0 < 0.62).map_or("  ..".into(), |(d, t)| {
                                let [p, q, r] = t.map(|k| x[k as usize]);
                                let n = (q - p).cross(r - p).normalized();
                                let n = if n.dot(way) > 0.0 { n * -1.0 } else { n };
                                let (e, f, g) = (q - p, r - p, at + way * d - p);
                                let (ee, ef, ff, ge, gf) = (e.dot(e), e.dot(f), f.dot(f), g.dot(e), g.dot(f));
                                let det = ee * ff - ef * ef;
                                let (u, w) = ((ge * ff - gf * ef) / det, (gf * ee - ge * ef) / det);
                                let l = (look(words, flat, t[0] as usize) * (1.0 - u - w) + look(words, flat, t[1] as usize) * u + look(words, flat, t[2] as usize) * w).normalized();
                                format!("{:4.0}", n.dot(l).clamp(-1.0, 1.0).acos().to_degrees())
                            })
                        }).collect();
                        println!("  LIT {name} {row:3} {cells}");
                    } }
                    let (mut area, mut dark, mut off) = (0.0f32, 0.0f32, Vec::new());
                    for t in &outer {
                        let [a, b, c] = t.map(|k| x[k as usize]);
                        let made = { let [a, b, c] = t.map(|k| v.shape.made[k as usize]); (b - a).cross(c - a).dot(ogc_cloth::shade::normal(own[t[0] as usize])) };
                        let n = (b - a).cross(c - a) * made.signum() * 0.5e4;
                        let l = t.iter().fold(V3::ZERO, |s, k| s + look(words, flat, *k as usize)).normalized();
                        area += n.norm();
                        let n1 = n.normalized();
                        off.push(n1.dot(l).clamp(-1.0, 1.0).acos().to_degrees());
                        for lamp in [v3(0.0, -0.6, 0.8), v3(0.5, -0.6, 0.6), v3(-0.5, -0.6, 0.6), v3(0.8, -0.5, 0.3), v3(-0.8, -0.5, 0.3)] { let q = lamp.normalized(); if n1.dot(q) < 0.0 { dark += n.norm() * (l.dot(q).max(0.0) / 0.3).min(1.0) / 5.0 } }
                    }
                    off.sort_by(f32::total_cmp);
                    if !off.is_empty() { println!("SHADE L{} {name}: {dark:.1} of {area:.0} cm2 in its own shadow, off by {:.0} in half, {:.0} in the worst tenth; {lit} of {} meshes ours", v.level, off[off.len() / 2], off[off.len() * 9 / 10], v.shape.main); }
                }
            } }
            // FRONT=1: how far behind the foremost place of its row the mesh seen from close by lies, in mm, 5 mm by 1 cm, seen from the
            // front of the ribs; two dots where there is none. In all: steps of over 8 mm from one place to the next.
            if std::env::var("SHADE").is_ok() { for (i, v) in seen.iter().enumerate().filter(|v| v.1.level == 6 && (v.1.layer > 0 || v.1.shape.moves()) && v.1.shape.made.len() != 106) {
                for (name, all) in [("game", &game), ("now", &now)] {
                    let x: Vec<V3> = all[i].iter().map(|p| back.point(*p)).collect();
                    let across = 12i32;
                    // COVER: seen from the front, how much of her breasts is behind cloth, and where the cloth ends above and below their middles.
                    let (mut area, mut ends) = (0, [Vec::new(), Vec::new()]);
                    for c in (-36i32..=36).filter(|c| c.abs() > 5) {
                        let hits: Vec<i32> = (24..76).filter(|r| { let at = v3(c as f32 * 0.005 + 0.0013, -0.6, *r as f32 * 0.005 + 0.0021);
                            v.shape.tris.iter().any(|t| { let [p, q, r] = t.map(|k| x[k as usize]); hit(at, v3(0.0, 1.0, 0.0), p, q, r).is_some_and(|d| d < 0.62) }) }).collect();
                        area += hits.len();
                        if (14..24).contains(&c.abs()) && !hits.is_empty() { ends[0].push(*hits.last().unwrap() as f32 * 5.0); ends[1].push(hits[0] as f32 * 5.0); }
                    }
                    let mean = |v: &Vec<f32>| v.iter().sum::<f32>() / v.len().max(1) as f32;
                    println!("COVER {name}: {:.0} cm2, over the middles from {:.0} to {:.0} mm up", area as f32 * 0.25, mean(&ends[1]), mean(&ends[0]));
                    let (mut steps, mut deep) = (0, 0.0f32);
                    for row in (18..36).rev() {
                        let z = row as f32 * 0.01 + 0.005;
                        let d: Vec<Option<f32>> = (-across..=across).map(|c| {
                            let at = v3(c as f32 * 0.005 + 0.0013, -0.6, z);
                            v.shape.tris.iter().filter_map(|t| { let [p, q, r] = t.map(|k| x[k as usize]); hit(at, v3(0.0, 1.0, 0.0), p, q, r) }).fold(None, |a: Option<f32>, d| Some(a.map_or(d, |a| a.min(d)))).filter(|d| *d < 0.62)
                        }).collect();
                        let Some(first) = d.iter().flatten().copied().reduce(f32::min) else { continue };
                        steps += d.windows(2).filter(|w| match (w[0], w[1]) { (Some(a), Some(b)) => (a - b).abs() > 0.008, _ => false }).count();
                        // Against the straight line between the foremost places left and right.
                        let side = |r: std::ops::Range<usize>| r.filter_map(|k| d[k].map(|d| (k, d))).min_by(|a, b| a.1.total_cmp(&b.1));
                        if let (Some(l), Some(r)) = (side(0..12), side(13..25)) { for k in l.0..=r.0 { if let Some(d) = d[k] { deep = deep.max(d - (l.1 + (r.1 - l.1) * (k - l.0) as f32 / (r.0 - l.0).max(1) as f32)); } } }
                        if std::env::var("FRONT").is_ok() { println!("  FRONT {name} {row:3} {}", d.iter().map(|d| d.map_or("  ..".into(), |d| format!("{:4.0}", (d - first) * 1e3))).collect::<String>()); }
                    }
                    println!("FRONTS {name}: {steps} steps, {:.0} mm behind the straight line at most", deep * 1e3);
                }
            } }
            // ARM: how far cloth beside the hips and the waist went from where the game has it.
            if std::env::var("ARM").is_ok() { for (i, v) in seen.iter().enumerate().filter(|v| v.1.level == 6 && (v.1.layer > 0 || v.1.shape.moves()) && v.1.shape.made.len() != 106) {
                for (side, s) in [("arm", -1.0), ("other", 1.0)] {
                    let mut d: Vec<f32> = (0..v.shape.made.len()).filter(|&k| { let m = v.shape.made[k]; m.x * s > 0.08 && m.z < 0.12 && m.z > -0.4 }).map(|k| (now[i][k] - game[i][k]).norm() * 1e3).collect();
                    d.sort_by(f32::total_cmp);
                    if !d.is_empty() { println!("ARM {side} side, {} points: half {:.1}, worst tenth {:.1}, most {:.1} mm; {} over 10 mm", d.len(), d[d.len() / 2], d[d.len() * 9 / 10], d[d.len() - 1], d.iter().filter(|d| **d > 10.0).count()); }
                }
            } }
            // LEVELS=1: where another level of detail of a garment lies in front of the one seen from close by: it shades it.
            if std::env::var("LEVELS").is_ok() {
                for (i, v) in seen.iter().enumerate().filter(|v| v.1.level == 6 && v.1.shape.made.len() != 106) {
                    for (k, o) in seen.iter().enumerate().filter(|o| o.1.piece == v.piece && o.1.level != 6 && o.1.layer == v.layer && o.1.shape.names.iter().any(|n| v.shape.names.contains(n))) {
                        for (name, all) in [("game", &game), ("now", &now)] {
                            let (mut front, mut patch, mut most) = (0.0f32, 0.0f32, 0.0f32);
                            let mut map = vec![0.0f32; 20 * 20];
                            for t in &v.shape.tris {
                                let m = t.iter().fold(V3::ZERO, |a, k| a + v.shape.made[*k as usize]) / 3.0;
                                if m.y > -0.03 || m.x.abs() > 0.2 || !(0.08..0.48).contains(&m.z) { continue; }
                                let [a, b, c] = t.map(|k| all[i][k as usize]);
                                let (n, at) = ((b - a).cross(c - a), (a + b + c) / 3.0);
                                let made = { let [a, b, c] = t.map(|k| v.shape.made[k as usize]); (b - a).cross(c - a) };
                                if !skin.nearest(m, 0.1).is_some_and(|s| s.1.dot(made) > 0.0) { continue; }
                                let own = n.norm() * 0.5e4;
                                front += own;
                                let n = n.normalized();
                                // Straight out of the cloth: is there more of it?
                                let out = o.shape.tris.iter().filter_map(|f| { let [p, q, r] = f.map(|j| all[k][j as usize]); hit(at, n, p, q, r) }).filter(|d| *d > 0.0015 && *d < 0.04).fold(0.0, f32::max);
                                if out > 0.0 { patch += own; most = most.max(out); let (x, z) = (((m.x + 0.2) * 50.0) as usize, ((m.z - 0.08) * 50.0) as usize); let e = &mut map[z.min(19) * 20 + x.min(19)]; *e = e.max(out * 1e3); }
                            }
                            println!("LEVELS {name} level {} over the near one: {patch:.0} of {front:.0} cm2, most {:.1} mm", o.level, most * 1e3);
                            if std::env::var("LEVELS").is_ok_and(|l| l == "2") { for z in (0..20).rev() { println!("  LEVELAT {:3} {}", 8 + z * 2, (0..20).map(|x| if map[z * 20 + x] > 0.0 { format!("{:3.0}", map[z * 20 + x]) } else { "  .".into() }).collect::<String>()); } }
                        }
                    }
                }
            }
            for (i, v) in seen.iter().enumerate().filter(|v| v.1.layer > 0 || v.1.shape.moves() || std::env::var("SKIN").is_ok()) {
                let say = |x: &[V3], up: f32| (-3..=3).map(|k| {
                    let at = k as f32 * 0.03;
                    let z = v.shape.tris.iter().flat_map(|t| { let [a, b, c] = t.map(|v| back.point(x[v as usize])); (0..=6).flat_map(move |i| (0..=6 - i).map(move |j| (a * (6 - i - j) as f32 + b * i as f32 + c * j as f32) / 6.0)) })
                        .filter(|p| (p.x - at).abs() < 0.006 && (p.z - up).abs() < 0.006).map(|p| -p.y).fold(-0.001, f32::max);
                    format!("{:4.0}", z * 1e3)
                }).collect::<Vec<_>>().join("");
                // TEAR=1: faces that were stretched or turned over against where the game has them, as sent then and now.
                if std::env::var("TEAR").is_ok() && v.layer > 0 || v.shape.moves() && std::env::var("TEAR").is_ok() {
                    let sent = (!c.sent.is_empty()).then(|| { let made: Vec<V3> = v.shape.parts.iter().take(v.shape.main).flat_map(|p| c.sent[&p.at.points].iter().copied()).collect(); let m: Vec<Aff> = bones(&v.bones, &c.poses[0]).iter().zip(&v.shape.names).map(|(t, n)| t.matrix().after(&rest.whole(*n).and_then(|a| a.inverse()).unwrap_or(Aff::ZERO))).collect(); points(&v.shape, &made, &m) });
                    let before = { let m: Vec<Aff> = bones(&v.bones, &c.poses[0]).iter().zip(&v.shape.names).map(|(t, n)| t.matrix().after(&rest.whole(*n).and_then(|a| a.inverse()).unwrap_or(Aff::ZERO))).collect(); points(&v.shape, &v.shape.made, &m) };
                    let mut at_edge: HashMap<[[i32; 3]; 2], Vec<usize>> = HashMap::new();
                    for (n, t) in v.shape.tris.iter().enumerate() { let q = t.map(|k| { let p = v.shape.made[k as usize]; [p.x, p.y, p.z].map(|c| (c * 2e4).round() as i32) }); for k in 0..3 { let (a, b) = (q[k], q[(k + 1) % 3]); at_edge.entry([a.min(b), a.max(b)]).or_default().push(n); } }
                    let pairs: Vec<[usize; 2]> = at_edge.into_values().filter(|f| f.len() == 2).map(|f| [f[0], f[1]]).collect();
                    let bare = seen.iter().enumerate().filter(|s| s.1.layer == 0 && !s.1.shape.moves()).max_by_key(|s| s.1.shape.made.len()).map(|(k, s)| ogc::contact::Body::new(s.shape.made.len(), &s.shape.tris, &now[k]));
                    // How far the open edges of the top stand off the skin, lower hems left out.
                    if let Some(bare) = &bare {
                        let w = ogc_cloth::scene::weld(&v.shape.made, &v.shape.tris);
                        let mut mid = Vec::new();
                        for e in ogc_cloth::edge::open(&w.first.iter().map(|k| v.shape.made[*k]).collect::<Vec<_>>(), &w.tris, &skin) {
                            let [a, b] = e.map(|k| w.first[k as usize]); let (p, q) = (v.shape.made[a], v.shape.made[b]); let m = (p + q) / 2.0;
                            if m.x.abs() > 0.19 || m.y > -0.02 || !(0.12..0.42).contains(&m.z) || skin.nearest(m, 0.018).is_none() { continue; }
                            let near: Vec<V3> = v.shape.made.iter().filter(|o| (**o - m).norm() < 0.03).copied().collect();
                            let way = (m - near.iter().fold(V3::ZERO, |a, o| a + *o) / near.len() as f32).normalized();
                            if way.z > -0.6 { mid.push((a, b, (p - q).norm(), m)); }
                        }
                        for (name, x) in [("game", &game[i]), ("now", &now[i])] {
                            let mut all: Vec<(f32, f32, V3)> = mid.iter().map(|(a, b, l, m)| { let c = (x[*a] + x[*b]) / 2.0; (bare.nearest(c, 0.1).map_or(0.1, |(q, n, d)| if (c - q).dot(n) < 0.0 { -d } else { d }) * 1e3, *l, *m) }).collect();
                            all.sort_by(|a, b| a.0.total_cmp(&b.0));
                            let whole = all.iter().map(|a| a.1).sum::<f32>();
                            let at = |s: f32| { let mut sum = 0.0; all.iter().find(|a| { sum += a.1; sum >= s * whole }).map_or(0.0, |a| a.0) };
                            let over = |h: f32, mid: bool| all.iter().filter(|a| a.0 > h && (a.2.x.abs() < 0.04) == mid).map(|a| a.1).sum::<f32>() * 100.0;
                            if whole > 0.05 { println!("EDGE {name} layer {}: {:.0} cm long, half {:.1} 90% {:.1} most {:.1} mm off; over 8 mm: {:.0} cm at the sides, {:.0} cm in the middle", v.layer, whole * 100.0, at(0.5), at(0.9), at(1.0), over(8.0, false), over(8.0, true)); }
                            if std::env::var("EDGES").is_ok() { all.iter().for_each(|a| println!("  EDGEAT {name} {:.0} {:.0} {:.0}: {:.1}", a.2.x * 1e3, a.2.y * 1e3, a.2.z * 1e3, a.0)); }
                        }
                    }
                    for (name, x, g) in [("game", Some(&game[i]), &game[i]), ("sent", sent.as_ref(), &before), ("now", Some(&now[i]), &game[i])] {
                        let Some(x) = x else { continue };
                        let (mut under, mut torn, mut turned, mut worst, mut far) = (0.0, 0.0, 0.0, (0.0f32, V3::ZERO), 0.0f32);
                        let mut low2 = std::collections::BTreeMap::<(i32, i32), f32>::new();
                        let mut low = std::collections::BTreeMap::<(i32, i32), (f32, f32, f32)>::new();
                        let mut map = std::collections::BTreeMap::<(i32, i32), [f32; 3]>::new();
                        let mut shown = 0.0;
                        for t in &v.shape.tris {
                            let (a, b, m) = (t.map(|v| x[v as usize]), t.map(|v| g[v as usize]), t.map(|k| v.shape.made[k as usize]));
                            let area = |p: [V3; 3]| (p[1] - p[0]).cross(p[2] - p[0]);
                            let own = area(a).norm() * 0.5e4;
                            let s = (0..3).map(|k| { let l = |p: &[V3; 3]| (p[k] - p[(k + 1) % 3]).norm(); (l(&a) + 0.002) / (l(&b).max(l(&m)) + 0.002) }).fold(0.0, f32::max);
                            let c = (m[0] + m[1] + m[2]) / 3.0;
                            let up = skin.height(c, 0.15).unwrap_or(0.0) * 1e3;
                            // Outside as made, under the skin of the chest now.
                            if up > 0.0 && c.z > 0.0 && c.z < 0.5 && c.x.abs() < 0.2 && c.y < -0.03 && bare.as_ref().and_then(|b| b.height((a[0] + a[1] + a[2]) / 3.0, 0.08)).is_some_and(|h| h < -0.001) { under += own; let mid = (a[0] + a[1] + a[2]) / 3.0; if bare.as_ref().unwrap().nearest(mid, 0.08).is_some_and(|n| area(a).dot(n.1) > 0.0) { shown += own } let deep = -bare.as_ref().unwrap().height((a[0] + a[1] + a[2]) / 3.0, 0.08).unwrap() * 1e3; let e = low.entry(((c.z * 20.0).floor() as i32 * 5, if c.y > 0.0 { 9 } else { (c.x.abs() * 25.0).floor() as i32 * 4 })).or_default(); *e = (e.0 + own, e.1.max(deep), e.2 + own * deep); }
                            if s > 2.0 { torn += own; let e = map.entry(((c.z * 20.0).floor() as i32 * 5, if c.y > 0.0 { 9 } else { (c.x.abs() * 25.0).floor() as i32 * 4 })).or_default(); e[if up < -4.0 { 0 } else if up < 2.0 { 1 } else { 2 }] += own; }
                            if s > 2.0 && std::env::var("WORST").is_ok() { println!("WORST {name} {}", (0..3).map(|k| { let d = a[k] - b[k]; format!("[{:.0} {:.0} {:.0}] went {:.0} {:.0} {:.0}", m[k].x * 1e3, m[k].y * 1e3, m[k].z * 1e3, d.x * 1e3, d.y * 1e3, d.z * 1e3) }).collect::<Vec<_>>().join("  ")); }
                            if s > worst.0 { worst = (s, m[0]) }
                            (0..3).for_each(|k| far = far.max((a[k] - b[k]).norm()));
                        }
                        if name == "now" { low.iter().filter(|e| e.1.0 > 5.0).for_each(|(k, e)| println!("LOW L{} up {} side {}: {:.0} cm2, mean {:.1} most {:.1} mm deep", v.level, k.0, k.1, e.0, e.2 / e.0, e.1)); }
                        // Folded over: two faces side by side that look away from each other now and did not in the game.
                        let n = |p: &[V3], t: usize| { let [a, b, c] = v.shape.tris[t].map(|k| p[k as usize]); (b - a).cross(c - a) };
                        for [a, b] in &pairs { let d = |p: &[V3]| n(p, *a).normalized().dot(n(p, *b).normalized()); if d(x) < -0.3 && d(g) > 0.2 && d(&v.shape.made) > 0.2 { let c = v.shape.made[v.shape.tris[*a][0] as usize]; if name == "now" { *low2.entry(((c.z * 20.0).floor() as i32 * 5, if c.y > 0.0 { 9 } else { (c.x.abs() * 25.0).floor() as i32 * 4 })).or_insert(0.0) += n(x, *a).norm().min(n(x, *b).norm()) * 0.5e4; } turned += n(x, *a).norm().min(n(x, *b).norm()) * 0.5e4 } }
                        // CREASE=1: sharp lines on the front that are not in it as made: how long, by place as made. Between, below, on the breasts.
                        if std::env::var("CREASE").is_ok() && v.level != 0 {
                            let (mut sum, mut where_) = ([0.0f32; 3], std::collections::BTreeMap::<(i32, i32), f32>::new());
                            for [a, b] in &pairs {
                                let turn = |p: &[V3]| n(p, *a).normalized().dot(n(p, *b).normalized()).clamp(-1.0, 1.0).acos().to_degrees();
                                let (ta, tb) = (v.shape.tris[*a], v.shape.tris[*b]);
                                let key = |k: u32| { let p = v.shape.made[k as usize]; [p.x, p.y, p.z].map(|c| (c * 2e4).round() as i32) };
                                let both: Vec<u32> = ta.iter().copied().filter(|k| tb.iter().any(|o| key(*o) == key(*k))).collect();
                                if both.len() < 2 || ta.iter().chain(&tb).any(|k| skin.height(v.shape.made[*k as usize], 0.06).is_none_or(|h| h < -0.012)) { continue }
                                let (m, l) = ((v.shape.made[both[0] as usize] + v.shape.made[both[1] as usize]) / 2.0, (x[both[0] as usize] - x[both[1] as usize]).norm() * 100.0);
                                if m.y > -0.05 || m.x.abs() > 0.16 || !(0.05..0.36).contains(&m.z) || n(&v.shape.made, *a).dot(skin.nearest(m, 0.1).map_or(V3::ZERO, |n| n.1)) < 0.0 { continue }
                                let (is, was) = (turn(x), turn(&v.shape.made));
                                if was > 25.0 { continue }
                                for (k, d) in [30.0, 45.0, 60.0].into_iter().enumerate() { if is > d { sum[k] += l } }
                                if is > 45.0 && v.level == 6 && name == "now" && std::env::var("CREASE").is_ok_and(|c| c == "2") && m.x.abs() < 0.04 && m.z > 0.2 && m.z < 0.26 {
                                    let f = |k: u32| { let (m, p, g) = (v.shape.made[k as usize] * 1e3, x[k as usize] * 1e3, g[k as usize] * 1e3); format!("[{:.0} {:.0} {:.0}] game {:.0} {:.0} {:.0} now {:.0} {:.0} {:.0}", m.x, m.y, m.z, g.x, g.y, g.z, p.x, p.y, p.z) };
                                    println!("LINE {is:.0} (made {was:.0}, game {:.0}) {} | {} || {} | {}", turn(g), f(both[0]), f(both[1]), f(*ta.iter().find(|k| !both.contains(k)).unwrap_or(&0)), f(*tb.iter().find(|k| !both.iter().any(|b| key(*b) == key(**k))).unwrap_or(&0)));
                                }
                                if is > 45.0 { *where_.entry(((m.z * 50.0).floor() as i32 * 2, (m.x * 50.0).floor() as i32 * 2)).or_default() += l }
                            }
                            println!("CREASE L{} {name}: {:.0} cm over 30, {:.0} over 45, {:.0} over 60 degrees", v.level, sum[0], sum[1], sum[2]);
                            if name == "now" { let mut w: Vec<_> = where_.into_iter().collect(); w.sort_by(|a, b| b.1.total_cmp(&a.1)); println!("  CREASEAT L{} {}", v.level, w.iter().take(12).map(|(k, l)| format!("up {} side {}: {l:.0}", k.0, k.1)).collect::<Vec<_>>().join("; ")); }
                        }
                        low2.iter().filter(|e| *e.1 > 2.0).for_each(|(k, e)| println!("FOLD up {} side {}: {e:.0} cm2", k.0, k.1));
                        if std::env::var("TEAR").is_ok_and(|t| t == "2") { map.iter().for_each(|(k, e)| println!("   up {} side {}: under the skin as made {:.0}, at it {:.0}, over it {:.0}", k.0, k.1, e[0], e[1], e[2])); }
                        println!("TEAR L{} {name} layer {} ({} points): stretched to over twice {torn:.1} cm2, folded over {turned:.1} cm2, in the skin {under:.1} cm2, of the outside {shown:.1}, most {:.1} times at {:.0} {:.0} {:.0}, farthest move {:.0} mm", v.level, v.layer, v.shape.made.len(), worst.0, worst.1.x * 1e3, worst.1.y * 1e3, worst.1.z * 1e3, far * 1e3);
                    }
                }
                // FINE=1: the foremost cloth at every cm, before and after; two numbers off by much side by side are an edge or a hole.
                if std::env::var("FINE").is_ok() {
                    let map = |x: &[V3]| {
                        let mut z = vec![-1.0f32; 33 * 33];
                        for t in &v.shape.tris {
                            let [a, b, c] = t.map(|v| back.point(x[v as usize]));
                            for i in 0..=8 { for j in 0..=8 - i {
                                let p = (a * (8 - i - j) as f32 + b * i as f32 + c * j as f32) / 8.0;
                                let (k, r) = ((p.x * 100.0).round() + 16.0, (p.z * 100.0).round() - 8.0);
                                if (0.0..33.0).contains(&k) && (0.0..33.0).contains(&r) { let e = &mut z[r as usize * 33 + k as usize]; *e = e.max(-p.y * 1e3); }
                            } }
                        }
                        z
                    };
                    for (name, x) in [("game", &game[i]), ("now", &now[i])] {
                        println!("FINE {name} layer {} ({} points)", v.layer, v.shape.made.len());
                        for (r, row) in map(x).chunks(33).enumerate().rev() { println!("{:3} {}", r + 8, row[4..29].iter().map(|z| if *z < 0.0 { "   .".into() } else { format!("{z:4.0}") }).collect::<String>()); }
                    }
                }
                println!("DIP layer {}: {} points", v.layer, v.shape.made.len());
                // Of a tight top: how much of its front is in the skin of the trunk, and how long its edges got at most.
                if v.shape.cups {
                    let (k, trunk) = seen.iter().enumerate().find(|s| s.1.shape.trunk).unwrap();
                    let as_made = ogc::contact::Body::new(trunk.shape.made.len(), &trunk.shape.tris, &trunk.shape.made);
                    let outer = |t: &[u32; 3]| { let [a, b, c] = t.map(|p| v.shape.made[p as usize]); as_made.nearest((a + b + c) / 3.0, 0.1).is_some_and(|(q, n, _)| ((a + b + c) / 3.0 - q).dot(n) > 0.0 && (b - a).cross(c - a).normalized().dot(n) > 0.3) };
                    let on: Vec<&[u32; 3]> = v.shape.tris.iter().filter(|t| outer(t) && t.iter().all(|p| { let p = v.shape.made[*p as usize]; p.y < -0.03 && p.x.abs() < 0.17 && p.z > 0.1 })).collect();
                    let say = |x: &[Vec<V3>]| {
                        let skin = ogc::contact::Body::new(trunk.shape.made.len(), &trunk.shape.tris, &x[k]);
                        let (mut all, mut under, mut deep) = (0.0f32, 0.0f32, 0.0f32);
                        let mut long: Vec<f32> = Vec::new();
                        for t in &on {
                            let [a, b, c] = t.map(|p| x[i][p as usize]);
                            let area = (b - a).cross(c - a).norm() * 0.5;
                            all += area;
                            if let Some((q, n, _)) = skin.nearest((a + b + c) / 3.0, 0.1) { let h = ((a + b + c) / 3.0 - q).dot(n); if h < -0.0005 { under += area; deep = deep.min(h); if std::env::var("WHERE").is_ok() { let m = t.map(|p| v.shape.made[p as usize]); let m = (m[0] + m[1] + m[2]) * (1e3 / 3.0); print!(" [{:.0} {:.0}: {:.1}cm2 {:.0}mm out {:.1}]", m.x, m.z, area * 1e4, h * 1e3, n.z); } } }
                            let [p, q, r] = t.map(|p| v.shape.made[p as usize]);
                            long.extend([((b - a), (q - p)), ((c - b), (r - q)), ((a - c), (p - r))].iter().map(|(n, m)| n.norm() / m.norm().max(1e-3)));
                        }
                        long.sort_by(f32::total_cmp);
                        format!("{:3.0} of {:4.0} cm2 in the skin, deepest {:3.0} mm, edges 99% x{:.1} most x{:.1}", under * 1e4, all * 1e4, deep * 1e3, long.get(long.len() * 99 / 100).unwrap_or(&0.0), long.last().unwrap_or(&0.0))
                    };
                    if std::env::var("MADE").is_ok() {
                        let skin = ogc::contact::Body::new(trunk.shape.made.len(), &trunk.shape.tris, &trunk.shape.made);
                        let mut n = std::collections::BTreeMap::<i32, (usize, f32)>::new();
                        for t in &on {
                            let [a, b, c] = t.map(|p| v.shape.made[p as usize]);
                            let Some((q, out, _)) = skin.nearest((a + b + c) / 3.0, 0.1) else { continue };
                            let e = n.entry((((a + b + c) / 3.0 - q).dot(out) * 250.0).floor() as i32 * 4).or_default();
                            *e = (e.0 + 1, e.1 + (b - a).cross(c - a).normalized().dot(out));
                        }
                        println!("made: {}", n.iter().map(|(h, n)| format!("{h}mm:{}({:.1})", n.0, n.1 / n.0 as f32)).collect::<Vec<_>>().join(" "));
                    }
                    // By height as made: points, how many the game moves by itself, how many are in the skin before and after.
                    if std::env::var("ROWS").is_ok() {
                        let loose: Vec<bool> = v.shape.parts.iter().take(v.shape.main).flat_map(|p| p.loose.iter().copied()).collect();
                        let skin = |x: &[Vec<V3>]| ogc::contact::Body::new(trunk.shape.made.len(), &trunk.shape.tris, &x[k]);
                        let (was, is) = (skin(&film.last().unwrap().1), skin(&film.last().unwrap().0));
                        let mut rows = std::collections::BTreeMap::<i32, [usize; 7]>::new();
                        for (p, m) in v.shape.made.iter().enumerate() {
                            let r = rows.entry((m.z * 25.0).floor() as i32 * 4).or_default();
                            let made = as_made.height(*m, 0.1).unwrap_or(1.0);
                            r[0] += 1; r[1] += usize::from(loose[p]); r[2] += usize::from(m.y < 0.0);
                            if made > 0.0 { r[3] += 1; r[4] += usize::from(was.height(film.last().unwrap().1[i][p], 0.1).is_some_and(|h| h < 0.0)); r[5] += usize::from(is.height(film.last().unwrap().0[i][p], 0.1).is_some_and(|h| h < 0.0)); r[6] += usize::from(made > 0.018); }
                        }
                        if std::env::var("LIST").is_ok() { for (p, m) in v.shape.made.iter().enumerate() { let h = is.height(film.last().unwrap().0[i][p], 0.1).unwrap_or(1.0); let made = as_made.height(*m, 0.1).unwrap_or(1.0); if made > 0.0 && h < 0.0 { println!("LOW {:.0} {:.0} {:.0} made {:.1} now {:.1} before {:.1}{}", m.x * 1e3, m.y * 1e3, m.z * 1e3, made * 1e3, h * 1e3, was.height(film.last().unwrap().1[i][p], 0.1).unwrap_or(1.0) * 1e3, if loose[p] { " loose" } else { "" }); } } }
                        for (h, r) in rows { println!("ROW {h} cm up: {} points, {} loose, {} in front, {} made over the skin ({} further than 18 mm), in it before {}, now {}", r[0], r[1], r[2], r[3], r[6], r[4], r[5]); }
                    }
                    println!("CUPS game {}  ->  now {}", say(&film.last().unwrap().1), say(&film.last().unwrap().0));
                }
                if !c.sent.is_empty() {
                    let made: Vec<V3> = v.shape.parts.iter().take(v.shape.main).flat_map(|p| c.sent[&p.at.points].iter().copied()).collect();
                    let m: Vec<Aff> = bones(&v.bones, &c.poses[0]).iter().zip(&v.shape.names).map(|(t, n)| t.matrix().after(&rest.whole(*n).and_then(|a| a.inverse()).unwrap_or(Aff::ZERO))).collect();
                    let x = points(&v.shape, &made, &m);
                    for r in (4..12).rev() { let up = r as f32 * 0.02; println!("  sent {up:.2}: {}", say(&x, up)); }
                    let skin: Vec<&Seen> = seen.iter().filter(|s| s.layer == 0).collect();
                    let (k, big) = skin.iter().enumerate().max_by_key(|s| s.1.shape.made.len()).unwrap();
                    let _ = k;
                    // Of the front of the cloth by side, low (up to 20 cm up) and high: how many points are in the skin and how deep.
                    let posed = |v: &Seen, made: &[V3], pose: &Pose| { let m: Vec<Aff> = bones(&v.bones, pose).iter().zip(&v.shape.names).map(|(t, n)| t.matrix().after(&rest.whole(*n).and_then(|a| a.inverse()).unwrap_or(Aff::ZERO))).collect(); points(&v.shape, made, &m) };
                    let last = real(when(from + frames - 1 + var("LATE", 0.0) as i32));
                    let deep = |name: &str, x: &[V3], pose: &Pose| {
                        let skin = ogc::contact::Body::new(big.shape.made.len(), &big.shape.tris, &posed(big, &big.shape.made, pose));
                        for (k, side) in [("right", -1.0f32), ("left ", 1.0)] {
                            let of: Vec<(f32, f32)> = v.shape.made.iter().zip(x).filter(|(m, _)| m.x * side > 0.02 && m.x.abs() < 0.17 && m.y < -0.03 && m.z < 0.26).filter_map(|(_, p)| { let (q, n, _) = skin.nearest(*p, 0.1)?; Some(((*p - q).dot(n) * 1e3, back.point(*p).z)) }).collect();
                            let inside: Vec<f32> = of.iter().map(|o| o.0).filter(|h| *h < -1.0).collect();
                            println!("  DEEP {name} {k}: {} of {} points in the skin, mean {:.0} mm, deepest {:.0}, lowest cloth {:.0} mm up", inside.len(), of.len(), inside.iter().sum::<f32>() / inside.len().max(1) as f32, inside.iter().copied().fold(0.0, f32::min), of.iter().map(|o| o.1).fold(9.0, f32::min) * 1e3);
                        }
                    };
                    deep("game", &posed(v, &v.shape.made, &c.poses[0]), &c.poses[0]);
                    deep("sent", &x, &c.poses[0]);
                    deep("now ", &now[i], &last);
                }
                for r in (4..23).rev() { let up = r as f32 * 0.02; println!("  up {up:.2}: {}  ->  {}", say(&game[i], up), say(&now[i], up)); }
            }
        }
        // Jitter: how far a point is, in each frame, from the smooth way through the two frames before and after it.
        for (i, v) in seen.iter().enumerate() {
            let front: Vec<usize> = (0..v.shape.made.len()).filter(|&k| { let m = v.shape.made[k]; m.y < -0.06 && m.x.abs() < 0.2 && (0.12..0.36).contains(&m.z) }).collect();
            if front.is_empty() { continue; }
            let of = |all: &dyn Fn(usize) -> &'static [V3]| -> Vec<f32> { let mut d: Vec<f32> = (2..film.len() - 2).flat_map(|f| { let x = [-2i32, -1, 0, 1, 2].map(|o| all((f as i32 + o) as usize)); front.iter().map(move |&k| (x[2][k] - ((x[1][k] + x[3][k]) * 4.0 - x[0][k] - x[4][k]) * (1.0 / 6.0)).norm() * 1e3).collect::<Vec<_>>() }).collect(); d.sort_by(f32::total_cmp); d };
            // The film outlives the closures; it is only borrowed as static to keep them simple.
            let long = |x: &Vec<V3>| -> &'static [V3] { unsafe { std::slice::from_raw_parts(x.as_ptr(), x.len()) } };
            let (now, game) = (of(&|f| long(&film[f].0[i])), of(&|f| long(&film[f].1[i])));
            let q = |d: &[f32]| if d.is_empty() { String::new() } else { format!("half {:.2} 90% {:.2} 99% {:.2} most {:.1}", d[d.len() / 2], d[d.len() * 9 / 10], d[d.len() * 99 / 100], d[d.len() - 1]) };
            println!("JITTER layer {} mm: {}   (bones alone: {})", v.layer, q(&now), q(&game));
        }
        println!("PAIRS {}", every_pair.iter().map(|(k, v)| format!("{k}: {:.0}/{:.0}", v.0, v.1)).collect::<Vec<_>>().join("  "));
        println!("top through jacket, cm2 over 8 sides, frame by frame: {}\nCLOCK mean {:.0} most {most:.0}; skin through 1, 2, 3: {others:.0?}; holds {work:.1} ms, ride {rode:.1} ms at most", all.join(" "), sum / frames as f32);
        return;
    }
    let mut times = Vec::new();
    let rounds = var("N", c.poses.len() as f32) as usize;
    let every = var("LOOK", 15.0) as usize;
    let mut last = Vec::new();
    let mut sum: HashMap<(usize, usize, usize), (f32, f32, usize)> = HashMap::new();
    for k in 0..rounds {
        let pose = &c.poses[k % c.poses.len()];
        let mine = bones(&slots, pose);
        let t = Instant::now();
        let before = s.moved.clone();
        let st = s.step(&mine, &Default::default(), &p);
        if std::env::var("CALM").is_ok() && k > 20 && k % 10 < 3 {
            let mut d: Vec<(f32, usize)> = s.moved.iter().zip(&before).enumerate().map(|(i, (a, b))| ((*a - *b).norm() * 1e3, i)).collect();
            d.sort_by(|a, b| a.0.total_cmp(&b.0));
            let n = d.len();
            println!("step {k}: points went half {:.3}, 90% {:.2}, 99% {:.2}, most {:.1} mm; {} over 1 mm; the worst made {:?}", d[n / 2].0, d[n * 9 / 10].0, d[n * 99 / 100].0, d[n - 1].0, d.iter().filter(|d| d.0 > 1.0).count(), d.iter().rev().take(3).map(|d| { let m = s.made(d.1) * 1e3; [m.x as i32, m.y as i32, m.z as i32] }).collect::<Vec<_>>());
        }
        times.push(t.elapsed().as_secs_f32() * 1e3);
        if k % every != 0 && k + 1 != rounds { continue; }
        let mut say = format!("pose {k:3}");
        // LAG=n: the answer for this pose, on the bones as they are n poses later.
        let pose = &c.poses[(k + var("LAG", 0.0) as usize) % c.poses.len()];
        for kind in (0..3).filter(|k| *k != 1 || !c.sent.is_empty()) {
            let at: Vec<Vec<V3>> = seen.iter().map(|v| {
                let m: Vec<Aff> = bones(&v.bones, pose).iter().zip(&v.shape.names).map(|(t, n)| t.matrix().after(&rest.whole(*n).and_then(|a| a.inverse()).unwrap_or(Aff::ZERO))).collect();
                let mut made = v.shape.made.clone();
                if kind == 1 && v.layer > 0 {
                    made = v.shape.parts.iter().take(v.shape.main).flat_map(|p| c.sent[&p.at.points].iter().copied()).collect();
                }
                if kind == 2 && v.layer > 0 {
                    let mut from = 0;
                    for part in v.shape.parts.iter().take(v.shape.main) {
                        let t = s.targets.iter().find(|t| t.part.at.points == part.at.points).unwrap();
                        for (o, q) in made[from..].iter_mut().zip(&s.pack(t).0[garment::BOX_WORDS..]) { let u = part.packing.unpack(*q); *o = v3(u[0] as f32, u[1] as f32, u[2] as f32); }
                        from += part.own.len();
                    }
                }
                if let Ok(to) = std::env::var("SAVE") && v.layer > 0 { std::fs::write(format!("{to}-{kind}-{}", v.layer), made.iter().flat_map(|p| [p.x, p.y, p.z]).flat_map(f32::to_le_bytes).collect::<Vec<_>>()).unwrap(); }
                points(&v.shape, &made, &m)
            }).collect();
            say += ["\n     game", "\n     sent", "\n     ogc "][kind];
            last = through(&at, &seen, &mut cover);
            if std::env::var("TEAR").is_ok() && kind > 0 {
                // Sides of faces that are much longer than in the game's own shape.
                for (v, x) in seen.iter().zip(&at).filter(|v| v.0.layer > 1) {
                    let m: Vec<Aff> = bones(&v.bones, pose).iter().zip(&v.shape.names).map(|(t, n)| t.matrix().after(&rest.whole(*n).and_then(|a| a.inverse()).unwrap_or(Aff::ZERO))).collect();
                    let g = points(&v.shape, &v.shape.made, &m);
                    let mut e: Vec<_> = v.shape.tris.iter().flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]).map(|(a, b)| { let (a, b) = (a as usize, b as usize); let long = |p: &[V3]| (p[a] - p[b]).norm() * 1e3; (long(x) - long(&g), long(&g), a, b) }).collect();
                    e.sort_by(|a, b| b.0.total_cmp(&a.0));
                    say += &format!("\n     layer {}: {} sides over 5 mm longer, {} over 10", v.layer, e.iter().filter(|e| e.0 > 5.0).count(), e.iter().filter(|e| e.0 > 10.0).count());
                    let front = |i: usize| { let m = v.shape.made[i]; m.y < -0.05 && m.x.abs() < 0.2 };
                    for (d, l, a, b) in e.iter().filter(|e| front(e.2)).take(12) { let mm = |i: usize| { let (p, by) = (v.shape.made[i] * 1e3, (x[i] - g[i]) * 1e3); format!("{i} [{:.0} {:.0} {:.0}] went {:.0} {:.0} {:.0}", p.x, p.y, p.z, by.x, by.y, by.z) }; say += &format!("\n       {l:.0} mm + {d:.0}: {} / {}", mm(*a), mm(*b)); }
                }
            }
            if std::env::var("DIFF").is_ok() && kind > 0 {
                // How far the front of each layer was moved, in the space of the shape as made.
                for (v, x) in seen.iter().zip(&at).filter(|v| v.0.layer > 0) {
                    let m: Vec<Aff> = bones(&v.bones, pose).iter().zip(&v.shape.names).map(|(t, n)| t.matrix().after(&rest.whole(*n).and_then(|a| a.inverse()).unwrap_or(Aff::ZERO))).collect();
                    let g = points(&v.shape, &v.shape.made, &m);
                    let l: Vec<usize> = (0..x.len()).filter(|&i| { let m = v.shape.made[i]; m.y < -0.08 && (m.x.abs() - 0.1).abs() < 0.06 && (0.18..0.32).contains(&m.z) }).collect();
                    if l.is_empty() { continue; }
                    let mut d: Vec<f32> = l.iter().map(|&i| (x[i] - g[i]).norm() * 1e3).collect();
                    let mid = l.iter().fold(V3::ZERO, |a, &i| a + (x[i] - g[i])) * (1e3 / l.len() as f32);
                    d.sort_by(f32::total_cmp);
                    say += &format!("\n     layer {} front, {} points: went half {:.1}, 90% {:.1}, most {:.1} mm, together {:.1} {:.1} {:.1}", v.layer, l.len(), d[d.len() / 2], d[d.len() * 9 / 10], d[d.len() - 1], mid.x, mid.y, mid.z);
                }
            }
            if std::env::var("NECK").is_ok() && kind > 0 {
                let (_, body, _) = s.shapes();
                for (v, x) in seen.iter().zip(&at).filter(|v| v.0.layer == 2) {
                    let m: Vec<Aff> = bones(&v.bones, pose).iter().zip(&v.shape.names).map(|(t, n)| t.matrix().after(&rest.whole(*n).and_then(|a| a.inverse()).unwrap_or(Aff::ZERO))).collect();
                    let g = points(&v.shape, &v.shape.made, &m);
                    let h = |p: V3| body.height(p, 0.08).map_or(99.0, |h| h * 1e3);
                    let mut l: Vec<usize> = (0..x.len()).filter(|&i| { let m = v.shape.made[i]; m.y < -0.03 && m.x.abs() < 0.06 && m.z > 0.37 }).collect();
                    l.sort_by(|a, b| v.shape.made[*a].x.total_cmp(&v.shape.made[*b].x));
                    for i in l { let (p, by) = (v.shape.made[i] * 1e3, (x[i] - g[i]) * 1e3); say += &format!("\n   {i} [{:.0} {:.0} {:.0}] went {:.0} {:.0} {:.0}; over skin {:.1}, was {:.1}", p.x, p.y, p.z, by.x, by.y, by.z, h(x[i]), h(g[i])); }
                }
            }
            if std::env::var("SEE").is_ok() { say += &visible(&at, &seen, ["game", "sent", "ogc"][kind]); }
            for &((a, b), n, all, deep) in &last {
                let share = 100.0 * n as f32 / all.max(1) as f32;
                say += &format!("  {a} over {b}: {share:5.2}% {deep:4.1} mm");
                let e = sum.entry((a, b, kind)).or_default();
                e.0 += share; e.1 = e.1.max(deep); e.2 += 1;
            }
        }
        if let Ok(to) = std::env::var("MESH") {
            for (i, v) in seen.iter().enumerate() {
                let top = ogc_cloth::drop::is_top(&v.shape.made, &v.shape.tris);
                let mut made = v.shape.made.clone();
                let mut from = 0;
                let mut moved_parts = 0;
                for part in v.shape.parts.iter().take(v.shape.main) {
                    if let Some(t) = s.targets.iter().find(|t| t.part.at.points == part.at.points) {
                        for (o, q) in made[from..].iter_mut().zip(&s.pack(t).0[garment::BOX_WORDS..]) { let u = part.packing.unpack(*q); *o = v3(u[0] as f32, u[1] as f32, u[2] as f32); }
                        moved_parts += 1;
                    }
                    from += part.own.len();
                }
                let mut out = format!("{} {} {} {}\n", top as u8, v.layer, made.len(), v.shape.tris.len());
                for (a, b) in v.shape.made.iter().zip(&made) { out += &format!("{} {} {} {} {} {}\n", a.x, a.y, a.z, b.x, b.y, b.z) }
                for t in &v.shape.tris { out += &format!("{} {} {}\n", t[0], t[1], t[2]) }
                if top { eprintln!("TOP piece {} layer {} points {} parts moved {}", v.piece, v.layer, made.len(), moved_parts) }
                std::fs::write(format!("{to}-{i}"), out).unwrap();
            }
        }
        // How far points went from where the game has them; and of the ones over 10 mm, how many the skin was nowhere near.
        let (x, body, cloth) = s.shapes();
        for l in 0..=*cloth.layer.iter().max().unwrap() {
            let v: Vec<usize> = (0..x.len()).filter(|&v| cloth.layer[v] == l).collect();
            let mut d: Vec<f32> = v.iter().map(|&v| (x[v] - s.target()[v]).norm() * 1e3).collect();
            let idle = v.iter().zip(&d).filter(|(v, d)| **d > 10.0 && body.height(s.target()[**v], 0.05).is_none_or(|h| h > 0.004)).count();
            if std::env::var("IDLE").is_ok() {
                for (&v, d) in v.iter().zip(&d).filter(|(v, d)| **d > 10.0 && body.height(s.target()[**v], 0.05).is_none_or(|h| h > 0.004)).take(14) {
                    let (m, g) = (s.made(v), s.target()[v]);
                    let h = |p: V3| body.height(p, 0.08).map_or(99.0, |h| h * 1e3);
                    let ring = cloth.mesh.v_nbr.get(v);
                    let far = |f: &dyn Fn(usize) -> f32| ring.iter().map(|&w| format!("{:.0}", f(w as usize))).collect::<Vec<_>>().join(" ");
                    say += &format!("\n       {v} made {:.2} {:.2} {:.2} ({:.0} over skin), game {:.0}, now {:.0} over skin, moved {d:.0}, skin between {}; around it moved {}, game over skin {}", m.x, m.y, m.z, cloth.body_r[v] * 1e3 / 0.8, h(g), h(x[v]), body.between(g, x[v]), far(&|w| (x[w] - s.target()[w]).norm() * 1e3), far(&|w| h(s.target()[w])));
                }
            }
            if std::env::var("UNDER").is_ok() {
                // Points of the solver's own cloth under the solver's own skin, in the game and now.
                let h = |p: V3| body.height(p, 0.08).map_or(99.0, |h| h * 1e3);
                let count = |f: &dyn Fn(usize) -> V3| v.iter().filter(|&&v| h(f(v)) < -0.2).count();
                say += &format!("\n     under the skin: game {}, now {} of {}", count(&|v| s.target()[v]), count(&|v| x[v]), v.len());
                for &v in v.iter().filter(|&&v| h(x[v]) < -0.2).take(14) {
                    let m = s.made(v);
                    say += &format!("\n       {v} made {:.2} {:.2} {:.2}, kept off {:.1}, game {:.0}, now {:.1}, moved {:.0}, loose rim {}", m.x, m.y, m.z, cloth.body_r[v] * 1e3, h(s.target()[v]), h(x[v]), (x[v] - s.target()[v]).norm() * 1e3, cloth.crossed[v]);
                }
            }
            if std::env::var("FRONT").is_ok() {
                let mut d: Vec<f32> = v.iter().zip(&d).filter(|(v, _)| { let q = s.target()[**v]; q.x.abs() < 0.17 && q.y < -0.02 && (0.02..0.36).contains(&q.z) }).map(|v| *v.1).collect();
                d.sort_by(f32::total_cmp);
                if !d.is_empty() { say += &format!("\n     layer {} at the chest's front moved: half {:.1}, 95% {:.1}, most {:.1} mm, {} points", l + 1, d[d.len() / 2], d[d.len() * 95 / 100], d[d.len() - 1], d.len()); }
            }
            d.sort_by(f32::total_cmp);
            say += &format!("\n     layer {} moved: half {:.1}, 95% {:.1}, most {:.1} mm; {idle} of {} over 10 mm without skin at them", l + 1, d[d.len() / 2], d[d.len() * 95 / 100], d[d.len() - 1], d.len());
        }
        if std::env::var("QUIET").is_err() { println!("{say}\n     {st:?}"); }
    }
    let mut v: Vec<_> = sum.into_iter().collect();
    v.sort_by_key(|v| v.0);
    let covered: HashMap<(usize, usize), usize> = last.iter().map(|l| (l.0, l.2)).collect();
    v.retain(|v| v.0.2 != 1);
    v.chunks_exact(2).for_each(|c| println!("TOTAL {} over {}: game {:.2}% (deepest {:.0} mm), ogc {:.2}% ({:.0} mm), of {} covered points", c[0].0.0, c[0].0.1, c[0].1.0 / c[0].1.2 as f32, c[0].1.1, c[1].1.0 / c[1].1.2 as f32, c[1].1.1, covered[&(c[0].0.0, c[0].0.1)]));
    let first = times.remove(0);
    let mean = times.iter().sum::<f32>() / times.len().max(1) as f32;
    times.sort_by(f32::total_cmp);
    if !times.is_empty() { println!("first {first:.0} ms, then mean {mean:.1}, 95% {:.1}, most {:.1} ms", times[times.len() * 95 / 100], times[times.len() - 1]); }
    let (mut cut, mut changed, mut len) = (0, 0, 0);
    for t in s.targets.iter() {
        let (q, c) = s.pack(t);
        cut += c; len += q.len() - garment::BOX_WORDS;
        changed += q.iter().zip(&scene::Scene::unmoved(t)).filter(|(a, b)| a != b).count();
    }
    println!("{} points let go", s.let_go);
    println!("{} meshes, {len} points, {changed} moved, {cut} at the edge of their box", s.targets.len());
    let _ = (&c.more, mem::valid(0));
}
