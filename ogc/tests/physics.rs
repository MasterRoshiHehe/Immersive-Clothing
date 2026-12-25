use ogc::detect::Detector;
use ogc::contact::*;
use ogc::math::*;
use ogc::mesh::Mesh;
use ogc::rng::Rng;
use ogc::solver::*;

/// n x n points over `size`, facing +y.
fn sheet(n: usize, size: f32, y: f32) -> (Vec<V3>, Vec<[u32; 3]>) {
    let x = (0..n * n).map(|i| v3((i % n) as f32, 0.0, (i / n) as f32) * (size / (n - 1) as f32) - v3(size / 2., -y, size / 2.)).collect();
    let mut t = Vec::new();
    for i in 0..n - 1 {
        for j in 0..n - 1 {
            let a = (i * n + j) as u32;
            let (b, c, d) = (a + 1, a + n as u32, a + n as u32 + 1);
            if (i + j) % 2 == 0 { t.extend([[a, c, b], [b, c, d]]) } else { t.extend([[a, c, d], [a, d, b]]) }
        }
    }
    (x, t)
}

fn join(parts: &[(Vec<V3>, Vec<[u32; 3]>)]) -> (Vec<V3>, Vec<[u32; 3]>) {
    let (mut x, mut t) = (Vec::new(), Vec::new());
    for (px, pt) in parts {
        let at = x.len() as u32;
        x.extend(px);
        t.extend(pt.iter().map(|k| k.map(|v| v + at)));
    }
    (x, t)
}

fn sphere(r: f32, rings: usize) -> (Vec<V3>, Vec<[u32; 3]>) {
    let (n, seg) = (rings, rings * 2);
    let mut x = vec![v3(0., r, 0.)];
    for i in 1..n {
        for j in 0..seg {
            let (a, b) = (std::f32::consts::PI * i as f32 / n as f32, 2. * std::f32::consts::PI * j as f32 / seg as f32);
            x.push(v3(a.sin() * b.cos(), a.cos(), a.sin() * b.sin()) * r);
        }
    }
    x.push(v3(0., -r, 0.));
    let at = |i: usize, j: usize| (1 + (i - 1) * seg + j % seg) as u32;
    let mut t = Vec::new();
    for j in 0..seg {
        t.push([0, at(1, j + 1), at(1, j)]);
        t.push([x.len() as u32 - 1, at(n - 1, j), at(n - 1, j + 1)]);
        for i in 1..n - 1 {
            t.extend([[at(i, j), at(i, j + 1), at(i + 1, j)], [at(i, j + 1), at(i + 1, j + 1), at(i + 1, j)]]);
        }
    }
    (x, t)
}

fn sim(x: &[V3], t: &[[u32; 3]], layer: Vec<u8>) -> Sim {
    let m = Mesh::new(x.len(), t);
    let flip = vec![1.0; m.tris.len()];
    Sim::new(Cloth::new(m, x.to_vec(), layer, flip), x)
}

fn free(dt: f32, iterations: u32) -> Params {
    Params { dt, iterations, k_attach: 0.0, gravity: v3(0., -9.8, 0.), ..Default::default() }
}

fn hits(s: &Sim) -> usize {
    crossings(&s.cloth.mesh, &s.x).len()
}

#[test]
fn shapes_face_outward() {
    let (x, t) = sphere(0.2, 12);
    let b = Body::new(x.len(), &t, &x);
    assert!(x.iter().zip(&b.vert_n).all(|(p, n)| p.normalized().dot(*n) > 0.98));
    assert!(b.height(v3(0.0, 0.19, 0.0), 0.05).unwrap() < 0.0 && b.height(v3(0.0, 0.21, 0.0), 0.05).unwrap() > 0.0);
    let (x, t) = sheet(4, 1.0, 0.0);
    let m = Mesh::new(x.len(), &t);
    assert!(normals(&m, &x, None).0.iter().all(|n| n.y > 0.99));
}

/// Paper section 3.3: the blocks cover the offset volume, and blocks of nested faces do not overlap.
#[test]
fn blocks_cover_and_exclude() {
    let mut r = Rng::new(9);
    let (mut x, t) = sheet(9, 0.08, 0.0);
    x.iter_mut().for_each(|p| *p += r.v3(0.004));
    let n = x.len();
    // a loose far triangle carries the probe point
    let mut tris = t.clone();
    tris.push([n as u32, n as u32 + 1, n as u32 + 2]);
    let radii = Radii { r: 0.006, rq: 0.012, ..Default::default() };
    let mut near = 0;
    for _ in 0..3000 {
        let p = v3(r.f(-0.045, 0.045), r.f(-0.01, 0.01), r.f(-0.045, 0.045));
        let mut pts = x.clone();
        pts.extend([p, p + v3(1., 0., 0.), p + v3(0., 0., 1.)]);
        let m = Mesh::new(pts.len(), &tris);
        let layer = vec![0; pts.len()];
        let mut rest = pts.clone();
        for q in &mut rest[n..] {
            q.y += 5.0;
        }
        let flip = vec![1.0; m.tris.len()];
        let c = Cloth::new(m, rest, layer, flip);
        let d = Detector::new(&c, &pts).detect(&c, &pts, None, &radii);
        let truth = t.iter().map(|k| {
            let q = k.map(|v| x[v as usize]);
            let (w, _) = ogc::distance::point_triangle(p, q[0], q[1], q[2]);
            (q[0] * w[0] + q[1] * w[1] + q[2] * w[2] - p).norm()
        }).fold(f32::MAX, f32::min);
        let mine: Vec<_> = d.contacts.iter().filter(|c| c.kind == Kind::Vf && c.v[0] == n as u32).collect();
        assert_eq!(!mine.is_empty(), truth < radii.r, "covering at {p:?}: {truth}");
        if truth < radii.rq {
            near += 1;
            let closest = mine.iter().map(|c| c.eval(&pts).d).fold(f32::MAX, f32::min);
            assert!(mine.is_empty() || (closest - truth).abs() < 1e-6);
            assert!(d.bound[n] <= 0.45 * truth + 1e-7);
        }
        for a in &mine {
            for b in &mine {
                let f = |c: &Contact| c.v[1..c.n as usize].to_vec();
                let (fa, fb) = (f(a), f(b));
                assert!(fa.len() >= fb.len() || !fa.iter().all(|v| fb.contains(v)), "nested blocks overlap: {fa:?} {fb:?}");
            }
            // orthogonal: the contact line stands on the face
            let h = a.eval(&pts);
            for i in 2..a.n as usize {
                let e = (pts[a.v[i] as usize] - pts[a.v[1] as usize]).normalized();
                assert!(h.n.dot(e).abs() < 2e-3 * (1.0 + 1e-3 / h.d), "{}", h.n.dot(e));
            }
        }
    }
    assert!(near > 500);
}

/// The guarantee itself: any move inside the bounds leaves an untangled mesh untangled.
#[test]
fn random_moves_inside_the_bounds_never_cross() {
    let mut rounds = 0;
    for seed in 0..12 {
        let mut r = Rng::new(21 + seed);
        let (x, t) = join(&[sheet(12, 0.1, 0.0), sheet(11, 0.1, 0.0015), sheet(13, 0.1, 0.004)]);
        let mut s = sim(&x, &t, vec![0; x.len()]);
        s.cloth.rest.iter_mut().enumerate().for_each(|(i, p)| if i >= 144 { p.y += if i >= 265 { 2.0 } else { 1.0 } });
        loop {
            let d = s.detect(None, &Radii::default());
            // Nothing pushes back in this test, so in the end two points sit on each other to the last bit.
            if d.bound.iter().any(|b| *b < 1e-6) || rounds > 2000 {
                break;
            }
            for v in 0..s.x.len() {
                s.x[v] += r.v3(1.0).normalized() * d.bound[v];
            }
            rounds += 1;
            assert_eq!(hits(&s), 0, "seed {seed} round {rounds}");
        }
    }
    println!("{rounds} rounds");
    assert!(rounds > 200, "{rounds}");
}

#[test]
fn contact_forces_balance() {
    let (x, t) = join(&[sheet(8, 0.1, 0.0), sheet(7, 0.09, 0.0012)]);
    let mut s = sim(&x, &t, vec![0; x.len()]);
    s.cloth.rest[64..].iter_mut().for_each(|p| p.y += 1.0);
    let d = s.detect(None, &Radii::default());
    assert!(d.contacts.iter().any(|c| c.kind == Kind::Vf) && d.contacts.iter().any(|c| c.kind == Kind::Ee));
    for c in &d.contacts {
        let h = c.eval(&s.x);
        assert!(h.w[..c.n as usize].iter().sum::<f32>().abs() < 1e-5);
    }
}

#[test]
fn free_cloth_falls_like_a_stone() {
    let (x, t) = sheet(6, 0.1, 0.0);
    let mut s = sim(&x, &t, vec![0; x.len()]);
    let p = free(0.005, 10);
    // the bound limits a move to gamma * the distance to the next point, so give it room
    let p = Params { radii: Radii { rq: 0.2, ..p.radii }, ..p };
    for _ in 0..20 {
        s.step(None, &p);
    }
    let want = -9.8 * 0.005 * 0.005 * (20.0 * 21.0 / 2.0);
    let mean = s.x.iter().map(|p| p.y).sum::<f32>() / 36.0;
    assert!((mean - want).abs() < 0.02 * want.abs(), "{mean} {want}");
}

#[test]
fn untouched_cloth_stays_exactly_at_its_target() {
    let mut r = Rng::new(2);
    let (mut x, t) = sheet(20, 0.4, 0.0);
    x.iter_mut().for_each(|p| *p += r.v3(0.004));
    let mut s = sim(&x, &t, vec![0; x.len()]);
    for _ in 0..30 {
        s.step(None, &Params::default());
    }
    let worst = s.x.iter().zip(&x).map(|(a, b)| (*a - *b).norm()).fold(0.0, f32::max);
    assert!(worst < 1e-5, "{worst}");
}

/// Three sheets dropped on a ball (figure 17), with an exact crossing test after every step.
#[test]
fn three_sheets_on_a_ball() {
    ball(17, 20, 140);
}

#[test]
#[ignore = "minutes"]
fn three_fine_sheets_on_a_ball() {
    ball(26, 30, 160);
}

fn ball(n: usize, iterations: u32, steps: usize) {
    let (bx, bt) = sphere(0.1, 24);
    let body = Body::new(bx.len(), &bt, &bx);
    let (x, t) = join(&[sheet(n, 0.36, 0.104), sheet(n - 1, 0.35, 0.109), sheet(n - 2, 0.34, 0.114)]);
    let mut s = sim(&x, &t, vec![0; x.len()]);
    s.cloth.rest.iter_mut().enumerate().for_each(|(i, p)| p.y += if i >= n * n + (n - 1) * (n - 1) { 2.0 } else if i >= n * n { 1.0 } else { 0.0 });
    let p = Params { friction: 0.5, ..free(1.0 / 200.0, iterations) };
    let mut deepest = 1.0f32;
    let (clock, mut detections) = (std::time::Instant::now(), 0);
    for k in 0..steps {
        let st = s.step(Some(&body), &p);
        assert!(st.worst_use <= 1.0001, "{st:?}");
        detections += st.detections; if k % 10 == 0 { println!("{k} {st:?} {:?}", clock.elapsed()); }
        assert_eq!(hits(&s), 0, "step {k} {st:?}");
        if let Some((v, h)) = (0..s.x.len()).filter_map(|v| body.height(s.x[v], 0.03).map(|h| (v, h))).filter(|h| h.1 < 0.0).min_by(|a, b| a.1.total_cmp(&b.1)) {
            if deepest > 0.0 { println!("{k}: {v} {:?} height {h} vel {:?} {st:?}", s.x[v], s.vel[v]); }
        }
        deepest = s.x.iter().filter_map(|q| body.height(*q, 0.03)).fold(deepest, f32::min);
    }
    println!("deepest {deepest}, {detections} detections, {:?}", clock.elapsed());
    let low = s.x.iter().map(|p| p.y).fold(f32::MAX, f32::min);
    assert!(low < 0.0, "did not drape: {low}");
    assert!(deepest > 0.0, "in the ball by {deepest}");
}

/// Two opposite edges turned against each other (figure 12, smaller). Four turns on a sheet this wide would stretch its
/// edge about 12 times, so the ends jam before they get there; what counts is that nothing ever crosses.
#[test]
fn twisted_sheet() {
    twist(24, 500, 1.0, 2.0);
}

/// A slim sheet with two turns has room for them, so its ends must arrive.
#[test]
fn twisted_strip_arrives() {
    assert!(twist(20, 300, 0.3, 1.0) < 0.002);
}

#[test]
#[ignore = "minutes"]
fn twisted_fine_sheet() {
    twist(40, 900, 1.0, 2.0);
}

fn twist(n: usize, steps: usize, width: f32, turns: f32) -> f32 {
    let (mut x, t) = sheet(n, 0.4, 0.0);
    x.iter_mut().for_each(|p| p.z *= width);
    let mut s = sim(&x, &t, vec![0; x.len()]);
    let ends: Vec<usize> = (0..n * n).filter(|v| v % n == 0 || v % n == n - 1).collect();
    ends.iter().for_each(|&v| s.pinned[v] = true);
    let p = Params { gravity: V3::ZERO, ..free(1.0 / 300.0, 15) };
    for k in 0..steps {
        let a = 2.0 * std::f32::consts::PI * turns * k as f32 / steps as f32;
        // the pinned ends move too, so they keep to their bounds like everything else
        for _ in 0..4 {
        let d = s.detect(None, &p.radii);
        for &v in &ends {
            let q = x[v];
            let a = if q.x > 0.0 { a } else { -a };
            let to = v3(q.x * (1.0 - 0.25 * k as f32 / steps as f32), q.z * a.sin(), q.z * a.cos());
            let by = to - s.x[v];
            let l = by.norm();
            s.x[v] += by * (d.bound[v] / l.max(1e-9)).min(1.0);
        }
        }
        let st = s.step(None, &p);
        if k % 50 == 0 { println!("{k} {st:?}"); }
        assert!(st.worst_use <= 1.0001);
        assert_eq!(hits(&s), 0, "step {k} {st:?}");
    }
    let far = ends.iter().map(|&v| { let q = x[v]; (s.x[v] - v3(q.x * 0.75, 0.0, q.z)).norm() }).fold(0.0, f32::max);
    println!("ends behind their path by {far}");
    far
}

/// What the game gives us: cloth that starts inside the body, and an upper layer under a lower one.
#[test]
fn pushes_out_of_the_body_and_untangles_layers() {
    let (bx, bt) = sphere(0.12, 30);
    let body = Body::new(bx.len(), &bt, &bx);
    let dome = |r: f32, dent: f32| {
        let (x, t) = sphere(1.0, 22);
        let keep: Vec<_> = t.into_iter().filter(|k| k.iter().all(|&v| x[v as usize].y > -0.3)).collect();
        let x: Vec<V3> = x.iter().map(|p| *p * (r - dent * (1.0 - ((*p - v3(0.7, 0.7, 0.0)).norm() / 0.6).min(1.0)))).collect();
        (x, keep)
    };
    let (x, t) = join(&[dome(0.123, 0.02), dome(0.127, 0.025)]);
    let half = x.len() / 2;
    let layer = (0..x.len()).map(|i| (i >= half) as u8).collect();
    let mut s = sim(&x, &t, layer);
    let used: Vec<bool> = (0..x.len()).map(|v| !s.cloth.mesh.v_tris.get(v).is_empty()).collect();
    let deep = |s: &Sim| (0..x.len()).filter(|&v| used[v]).filter_map(|v| body.height(s.x[v], 0.05)).fold(1.0f32, f32::min);
    assert!(deep(&s) < -0.01 && hits(&s) > 0, "the start must be bad: {} {}", deep(&s), hits(&s));
    let mut last = Stats::default();
    for _ in 0..60 {
        last = s.step(Some(&body), &Params::default()); println!("{} {last:?}", deep(&s));
    }
    println!("{last:?} deepest {} crossings {}", deep(&s), hits(&s));
    assert!(deep(&s) > 0.0005, "{}", deep(&s));
    assert_eq!((hits(&s), last.tangled), (0, 0));
    // and nothing flew off
    let far = s.x.iter().zip(&x).map(|(a, b)| (*a - *b).norm()).fold(0.0, f32::max);
    assert!(far < 0.035, "{far}");
}
