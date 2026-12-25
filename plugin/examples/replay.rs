//! Plays a person through the mod's own code, without a game, and measures what is seen of the skin and of each layer.
//! args: `fake` folder (file virtual-size drawable)...      a made-up person (tests/fake/person.py), real clothing files
//!       `run` ogc-probe.log body.json outfit-NN.bin...     what the test plugin 0.1.0 saved from the running game; the
//!       (file virtual-size drawable)...                    first outfit gives the meshes, all of them the poses; after
//!                                                          `with`, files whose clothing bones are as those worn
use std::collections::HashMap;
use std::time::Instant;

use ogc::distance::point_triangle;
use ogc::math::{V3, v3};
use ogc_cloth::bones::{Aff, Rest, Skeleton, Trs, check, records};
use ogc_cloth::wear::{Found, Is, Shape};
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

fn files(a: &[String]) -> Vec<garment::Piece> {
    a.chunks_exact(3).map(|c| {
        let mut words = [0; 10];
        words[0] = load(&c[0], c[1].parse().unwrap()) + c[2].parse::<usize>().unwrap();
        garment::Piece { words }
    }).collect()
}

fn var(n: &str, d: f32) -> f32 { std::env::var(n).map_or(d, |v| v.parse().unwrap()) }

type Pose = Vec<Trs>;

/// What is worn, the person's bones as made, the name of every slot, and all poses by slot.
struct Case { found: Vec<Found>, data: usize, names: Vec<u32>, poses: Vec<Pose>, more: Vec<Found> }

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
    Case { found, data: sk.data, names, poses, more: Vec::new() }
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
struct Seen { shape: Shape, layer: usize, bones: Vec<(usize, Option<Trs>)>, flip: Vec<f32> }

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

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = if a[1] == "run" { run(&a[2..]) } else { fake(&a[2..]) };
    let t = Instant::now();
    let mine = records(c.data, None).unwrap();
    let mut rest = Rest(mine.iter().copied().collect::<HashMap<_, _>>());
    println!("the two descriptions of the skeleton differ by {:.6}", check(c.data, &mine, &rest).unwrap());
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
    for (i, s) in worn.cloth.iter().enumerate() {
        let lost: Vec<String> = s.names.iter().filter(|n| rest.whole(**n).is_none()).map(|n| format!("{n:08x}")).collect();
        let (lo, hi) = s.made.iter().fold((V3::ZERO + s.made[0], s.made[0]), |a, p| (a.0.min(*p), a.1.max(*p)));
        println!("cloth {i}: {} points, from {:.2} to {:.2} up, {:.2} wide; bones not known here: {lost:?}", s.made.len(), lo.z, hi.z, hi.x - lo.x);
    }
    let read = t.elapsed();
    let mut s = scene::Scene::new(&worn, &rest).unwrap();
    s.said.iter().for_each(|s| println!("{s}"));
    println!("read {:.0} ms, set up {:.0} ms", read.as_secs_f32() * 1e3, (t.elapsed() - read).as_secs_f32() * 1e3);
    // A bone the person lacks stays as made on the one it hangs on.
    let find = |n: u32| c.names.iter().position(|m| *m == n);
    let slot = |n: u32| match find(n) {
        Some(i) => (i, None),
        None => { let Some(m) = rest.0.get(&n) else { return (0, None) }; (find(m.parent.unwrap()).unwrap(), Some(m.local)) }
    };
    let slots: Vec<_> = s.names.iter().map(|n| slot(*n)).collect();
    println!("{} of {} bones stay as made", slots.iter().filter(|s| s.1.is_some()).count(), slots.len());
    let bones = |slots: &[(usize, Option<Trs>)], pose: &Pose| -> Pose { slots.iter().map(|&(i, local)| local.map_or(pose[i], |l| Trs::of(&pose[i].matrix().after(&l.matrix())))).collect() };

    // What is looked at: of each piece the drawable with most detail.
    let mut seen: Vec<Seen> = Vec::new();
    let skin = ogc::contact::Body::new(worn.skin[0].made.len(), &worn.skin[0].tris, &worn.skin[0].made);
    for g in c.found.chunk_by(|a, b| a.piece == b.piece) {
        let mid = std::env::var("MID").is_ok();
        let Some(best) = g.iter().filter(|f| !mid || f.word == 3 || g.len() < 3).filter_map(|f| Shape::read(&f.models)).max_by_key(|s| s.made.len()) else { continue };
        let (Some(at), layer) = (best.parts.first().map(|p| p.at.points), 0) else { continue };
        let is_skin = worn.skin.iter().any(|s| s.parts.iter().any(|p| p.at.points == at));
        let layer = if is_skin { layer } else if let Some(l) = s.layer_of(at) { l + 1 } else { continue };
        let flip = best.tris.iter().map(|t| {
            let [a, b, c] = t.map(|v| best.made[v as usize]);
            let n = skin.nearest((a + b + c) / 3.0, 0.5).map_or(V3::ZERO, |n| n.1);
            if layer > 0 && (b - a).cross(c - a).dot(n) < 0.0 { -1.0 } else { 1.0 }
        }).collect();
        println!("  looked at: layer {layer}, {} points", best.made.len());
        seen.push(Seen { bones: best.names.iter().map(|n| slot(*n)).collect(), shape: best, layer, flip });
    }
    let _ = Is::Skin;
    let mut cover = Vec::new();
    through(&seen.iter().map(|s| s.shape.made.clone()).collect::<Vec<_>>(), &seen, &mut cover);

    let p = scene::params(var("IT", 3.0) as u32, var("PARTS", 4.0) as u32);
    let mut times = Vec::new();
    let rounds = var("N", c.poses.len() as f32) as usize;
    let every = var("LOOK", 15.0) as usize;
    let mut last = Vec::new();
    let mut sum: HashMap<(usize, usize, bool), (f32, f32, usize)> = HashMap::new();
    for k in 0..rounds {
        let pose = &c.poses[k % c.poses.len()];
        let mine = bones(&slots, pose);
        let t = Instant::now();
        let st = s.step(&mine, &p);
        times.push(t.elapsed().as_secs_f32() * 1e3);
        if k % every != 0 && k + 1 != rounds { continue; }
        let mut say = format!("pose {k:3}");
        for ogc in [false, true] {
            let at: Vec<Vec<V3>> = seen.iter().map(|v| {
                let m: Vec<Aff> = bones(&v.bones, pose).iter().zip(&v.shape.names).map(|(t, n)| t.matrix().after(&rest.whole(*n).and_then(|a| a.inverse()).unwrap_or(Aff::ZERO))).collect();
                let mut made = v.shape.made.clone();
                if ogc && v.layer > 0 {
                    let mut from = 0;
                    for part in v.shape.parts.iter().take(v.shape.main) {
                        let t = s.targets.iter().find(|t| t.part.at.points == part.at.points).unwrap();
                        for (o, q) in made[from..].iter_mut().zip(&s.pack(t).0[garment::BOX_WORDS..]) { let u = part.packing.unpack(*q); *o = v3(u[0] as f32, u[1] as f32, u[2] as f32); }
                        from += part.own.len();
                    }
                }
                points(&v.shape, &made, &m)
            }).collect();
            say += if ogc { "\n     ogc " } else { "\n     game" };
            last = through(&at, &seen, &mut cover);
            for &((a, b), n, all, deep) in &last {
                let share = 100.0 * n as f32 / all.max(1) as f32;
                say += &format!("  {a} over {b}: {share:5.2}% {deep:4.1} mm");
                let e = sum.entry((a, b, ogc)).or_default();
                e.0 += share; e.1 = e.1.max(deep); e.2 += 1;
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
    v.chunks_exact(2).for_each(|c| println!("TOTAL {} over {}: game {:.2}% (deepest {:.0} mm), ogc {:.2}% ({:.0} mm), of {} covered points", c[0].0.0, c[0].0.1, c[0].1.0 / c[0].1.2 as f32, c[0].1.1, c[1].1.0 / c[1].1.2 as f32, c[1].1.1, covered[&(c[0].0.0, c[0].0.1)]));
    let first = times.remove(0);
    let mean = times.iter().sum::<f32>() / times.len().max(1) as f32;
    times.sort_by(f32::total_cmp);
    if !times.is_empty() { println!("first {first:.0} ms, then mean {mean:.1}, 95% {:.1}, most {:.1} ms", times[times.len() * 95 / 100], times[times.len() - 1]); }
    let (mut cut, mut changed, mut len) = (0, 0, 0);
    for t in &s.targets {
        let (q, c) = s.pack(t);
        cut += c; len += q.len() - garment::BOX_WORDS;
        changed += q.iter().zip(&scene::Scene::unmoved(t)).filter(|(a, b)| a != b).count();
    }
    println!("{} points let go", s.let_go);
    println!("{} meshes, {len} points, {changed} moved, {cut} at the edge of their box", s.targets.len());
    let _ = (&c.more, mem::valid(0));
}
