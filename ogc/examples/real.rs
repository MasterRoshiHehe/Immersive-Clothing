//! Runs a case written by path.py: skin and garments from the made pose to the real one. args: file [settle steps] [iterations]
use ogc::{contact::*, math::*, mesh::Mesh, solver::*};
use std::time::Instant;
#[path = "look.rs"]
mod look;

struct In(Vec<u8>, usize);
impl In {
    fn u(&mut self) -> u32 { self.1 += 4; u32::from_le_bytes(self.0[self.1 - 4..self.1].try_into().unwrap()) }
    fn f(&mut self) -> f32 { f32::from_bits(self.u()) }
    fn pts(&mut self, n: usize) -> Vec<V3> { (0..n).map(|_| v3(self.f(), self.f(), self.f())).collect() }
    fn tris(&mut self, n: usize) -> Vec<[u32; 3]> { (0..n).map(|_| [self.u(), self.u(), self.u()]).collect() }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let num = |i: usize, d: usize| a.get(i).map_or(d, |s| s.parse().unwrap());
    let mut f = In(std::fs::read(&a[1]).unwrap(), 0);
    let (n, m, g, ways) = (f.u() as usize, f.u() as usize, f.u(), f.u() as usize);
    let skin0 = f.pts(n);
    let st = f.tris(m);
    let skins: Vec<Vec<V3>> = (0..ways).map(|_| f.pts(n)).collect();
    let skin = skins[ways - 1].clone();
    let mut body = Body::new(n, &st, &skin);
    let mut way: Vec<Vec<V3>> = vec![vec![]; ways];
    let made = Body::new(n, &st, &skin0);
    let (mut rest, mut x, mut tris, mut layer, mut flip) = (vec![], vec![], vec![], vec![], vec![]);
    for l in 0..g {
        let (n, m) = (f.u() as usize, f.u() as usize);
        let at = x.len() as u32;
        rest.extend(f.pts(n));
        tris.extend(f.tris(m).iter().map(|t| t.map(|v| v + at)));
        flip.extend((0..m).map(|_| f.f()));
        way.iter_mut().for_each(|w| w.extend(f.pts(n)));
        x.resize(rest.len(), V3::ZERO);
        layer.extend(vec![l as u8; n]);
    }
    let x = way[ways - 1].clone();
    let flip0 = flip.clone();
    let first = std::cell::RefCell::new(Vec::<Vec<u32>>::new());
    let see = |what: &str, skin: &[V3], x: &[V3]| {
        let mut t: Vec<([V3; 3], u8)> = st.iter().map(|t| (t.map(|v| skin[v as usize]), 0)).collect();
        t.extend(tris.iter().zip(&flip0).map(|(t, f)| (t.map(|v| x[v as usize]), layer[t[0] as usize] * 2 + if *f < 0.0 { 1 } else { 2 })));
        let way: Vec<V3> = t.iter().enumerate().map(|(i, (p, _))| (p[1] - p[0]).cross(p[2] - p[0]).normalized() * if i < st.len() { 1.0 } else { flip0[i - st.len()] }).collect();
        let (o, per, real) = look::through(&t, &way, 2 * g as usize + 1);
        let mut first = first.borrow_mut();
        if first.is_empty() { *first = per.clone(); }
        let all: usize = (0..=2 * g as usize).map(|k| o[k][k].0).sum();
        let part = |a: usize, b: usize| format!("{:.2}% ({:.1} mm)", 100.0 * o[a][b].0 as f32 / all as f32, o[a][b].1 / (o[a][b].0.max(1)) as f32);
        // faces that already showed there as made (an open front, a hem) are no fault
        let new = |a: u8, b: usize| 100.0 * per.iter().zip(first.iter()).zip(&t).filter(|((_, f), t)| t.1 == a && f[b] == 0).map(|((p, _), _)| p[b]).sum::<u32>() as f32 / all as f32;
        let q = |a: usize, b: usize| 100.0 * real[a][b] as f32 / all as f32;
        println!("TRUE {what}: skin/top {:.3} skin/jacket {:.3} top/jacket {:.3} lining/top {:.3} lining/jacket {:.3}", q(0, 2), q(0, 4), q(2, 4), q(1, 2), q(3, 4));
        print!("NEW skin/top {:.2} skin/jacket {:.2} top/jacket {:.2} lining/top {:.2} lining/jacket {:.2} | ", new(0, 2), new(0, 4), new(2, 4), new(1, 2), new(3, 4));
        println!("seen {what}: skin through top {}, skin through jacket {}, top through jacket {}, linings through: top {}, jacket {}", part(0, 2), part(0, 4), part(2, 4), part(1, 2), part(3, 4));
    };
    see("as made", &skin0, &rest);
    see("in game", &skin, &x);
    {
        let l = |v: usize| layer[v] as usize;
        let mut c = vec![[0usize; 5]; g as usize];
        for (v, p) in rest.iter().enumerate() { let h = made.height(*p, 0.05).unwrap_or(1.0); let k = &mut c[l(v)]; k[0] += 1; k[1] += (h < 0.0) as usize; k[2] += (h < -0.003) as usize; k[3] += (h < 0.002) as usize; k[4] += (h > 0.02) as usize; }
        println!("as made, per layer: points, under skin, > 3 mm under, < 2 mm over, > 20 mm over {c:?}");
        let m = Mesh::new(x.len(), &tris);
        let (cr, cp) = (crossings(&m, &rest), crossings(&m, &x));
        let own = |c: &Vec<(u32, u32)>, q: usize| c.iter().filter(|c| l(m.edges[c.0 as usize][0] as usize) == q && l(m.tris[c.1 as usize][0] as usize) == q).count();
        println!("own crossings as made {} {}, in game {} {}, all {} {}", own(&cr, 0), own(&cr, 1), own(&cp, 0), own(&cp, 1), cr.len(), cp.len());
    }
    let mesh = Mesh::new(x.len(), &tris);
    assert_eq!(mesh.tris.len(), flip.len());
    let mut cloth = Cloth::new(mesh, rest.clone(), layer.clone(), flip);
    cloth.learn(&made, &Radii { stitch: std::env::var("ST").map_or(0.004, |v| v.parse().unwrap()), ..Default::default() });
    if std::env::var("SK").is_err() { cloth.skip.fill(0); }
    println!("left stitches {}", cloth.stitches.len());
    println!("left alone: {} points in crossings as made, {} on or under the skin, {} on the wrong side of a layer",
        cloth.crossed.iter().filter(|c| **c).count(), cloth.body_r.iter().filter(|r| **r < 1e-4).count(), cloth.skip.iter().filter(|s| **s != 0).count());
    let mut s = Sim::new(cloth, &rest);
    let show = |s: &mut Sim, body: &Body, what: &str| {
        let d = s.detect(Some(body), &Radii::default());
        let c = crossings(&s.cloth.mesh, &s.x);
        let l = |v: u32| s.cloth.layer[v as usize];
        let between = c.iter().filter(|c| l(s.cloth.mesh.edges[c.0 as usize][0]) != l(s.cloth.mesh.tris[c.1 as usize][0])).count();
        let h: Vec<f32> = s.x.iter().filter_map(|p| body.height(*p, 0.04)).collect();
        let mut wrong: Vec<f32> = d.contacts.iter().filter(|c| c.kind == Kind::Plane && c.n == 4).map(|c| -c.eval(&s.x).d * 1e3).collect();
        wrong.sort_by(f32::total_cmp);
        let tips = d.contacts.iter().filter(|c| c.kind == Kind::Plane && c.n < 4).filter(|c| c.eval(&s.x).d < 0.0);
        let deep = tips.clone().map(|c| c.eval(&s.x).d).fold(0.0, f32::min);
        println!("{what}: layers: {between} crossings, {} points on the wrong side, worst {:.1} mm | own crossings {} | cloth points in skin {} (worst {:.1} mm), all skin contacts through {} (worst {:.1} mm)",
            wrong.len(), wrong.last().unwrap_or(&0.0), c.len() - between, h.iter().filter(|h| **h < 0.0).count(), h.iter().fold(0.0f32, |a, b| a.min(*b)) * 1e3, tips.count(), deep * 1e3);
    };
    show(&mut s, &made, "made ");
    let var = |n: &str, d: f32| std::env::var(n).map_or(d, |v| v.parse().unwrap());
    let mut p = Params { iterations: num(3, 10) as u32, ..Default::default() };
    p.radii.own = var("OWN", 1.0) > 0.0;
    p.k_contact = var("KC", p.k_contact);
    p.mu = var("MU", p.mu);
    p.lambda = var("MU", p.lambda);
    p.k_attach = var("KA", p.k_attach);
    p.k_bend = var("KB", p.k_bend);
    p.friction = var("FR", p.friction);
    p.radii.body_depth = var("BD", p.radii.body_depth);
    p.radii.stitch = var("ST", p.radii.stitch);
    p.radii.apart = var("AP", 0.025);
    p.radii.parts = var("PARTS", 1.0) as u32;
    p.radii.worn = var("WORN", 1.0) > 0.0;
    p.radii.r = var("R", p.radii.r);
    p.radii.body = var("RB", p.radii.body);
    p.far = var("FAR", p.far);
    p.k_stitch = var("KS", p.k_stitch);
    p.gamma_e = var("GE", 0.1);
    let every = var("EVERY", 1.0) as usize;
    let ways = ways / every;
    let mut times = vec![];
    for k in 0..ways + num(2, 20) {
        let w = (k.min(ways - 1) + 1) * every - 1;
        let t = Instant::now();
        body.set(&skins[w]);
        s.follow(&way[w]);
        s.vel.fill(V3::ZERO);
        let st = s.step(Some(&body), &p);
        times.push(t.elapsed().as_secs_f32() * 1e3);
        if k >= ways && (k - ways) % 8 == 7 { see(&format!("+{}", k - ways + 1), &skin, &s.x); }
        if k + 1 == ways || k + 1 == ways + num(2, 20) { show(&mut s, &body, &format!("{:3} {} det {} con residual {:.3}", k + 1, st.detections, st.contacts, st.residual)); }
    }
    see("after  ", &skin, &s.x);
    let mut by: Vec<f32> = s.x.iter().zip(&x).map(|(a, b)| (*a - *b).norm() * 1e3).collect();
    by.sort_by(f32::total_cmp);
    let mut far: Vec<usize> = (0..x.len()).collect();
    far.sort_by(|a, b| (s.x[*b] - x[*b]).norm().total_cmp(&(s.x[*a] - x[*a]).norm()));
    for &v in &far[..num(4, 0)] {
        println!("  {v} layer {} by {:.1} mm, target {:?} height {:?}, now {:?} height {:?}, made height {:?} body_r {} crossed {} skip {}", layer[v], (s.x[v] - x[v]).norm() * 1e3,
            x[v], body.height(x[v], 0.05), s.x[v], body.height(s.x[v], 0.05), made.height(rest[v], 0.05), s.cloth.body_r[v], s.cloth.crossed[v], s.cloth.skip[v]);
    }
    let d = s.detect(Some(&body), &p.radii);
    let mut bad: Vec<&Contact> = d.contacts.iter().filter(|c| c.kind == Kind::Plane && c.n == 4).collect();
    bad.sort_by(|a, b| a.eval(&s.x).d.total_cmp(&b.eval(&s.x).d));
    for c in bad.iter().take(num(4, 0)) {
        let v = c.v[0] as usize;
        let f = (0..tris.len()).find(|t| { let t = tris[*t]; c.v[1..].iter().all(|v| t.contains(v)) }).map_or(0.0, |t| flip0[t]);
        println!("  wrong side {:.1} mm: point {v} layer {} at {:?} skin {:?} bound {:.2} mm, face sheet {f}; target skin {:?}", c.eval(&s.x).d * 1e3, layer[v], s.x[v], body.height(s.x[v], 0.05), d.bound[v] * 1e3, body.height(x[v], 0.05));
    }
    for c in bad.iter().take(num(4, 0)) {
        let v = c.v[0] as usize;
        let Some((_, out, _)) = body.nearest(s.x[v], 0.06) else { continue };
        println!("forces on {v} layer {} (outward N): pull {:.3}", layer[v], (x[v] - s.x[v]).dot(out) * p.k_attach * 2e-4);
        for c in d.contacts.iter().filter(|c| c.v[..c.n as usize].contains(&(v as u32))) {
            let i = c.v[..c.n as usize].iter().position(|w| *w as usize == v).unwrap();
            let h = c.eval(&s.x);
            let g = match c.kind { Kind::Stitch => p.k_stitch * (h.d - c.r), Kind::Plane => -p.k_contact * (c.r - h.d).max(0.0), _ => ogc::energy::activation(h.d, c.r, p.k_contact).1 * c.fade };
            let f = -g * h.w[i] * h.n.dot(out);
            if f.abs() > 0.05 { println!("   {:?} n{} role {i} with layers {:?} d {:.2} mm r {:.2} w {:.2} dir.out {:.2} -> {f:.2}", c.kind, c.n, c.v[..c.n as usize].iter().map(|v| layer[*v as usize]).collect::<Vec<_>>(), h.d * 1e3, c.r * 1e3, h.w[i], h.n.dot(out)); }
        }
    }
    {
        let q = Instant::now(); for _ in 0..10 { s.detect(None, &p.radii); }
        let a = q.elapsed().as_secs_f32() * 100.0;
        let q = Instant::now(); for _ in 0..10 { s.detect(Some(&body), &p.radii); }
        let b = q.elapsed().as_secs_f32() * 100.0;
        let q = Instant::now(); for _ in 0..10 { body.set(&skin); s.follow(&x); }
        let c = q.elapsed().as_secs_f32() * 100.0;
        let q = Instant::now(); for _ in 0..5 { s.vel.fill(V3::ZERO); s.step(Some(&body), &Params { iterations: 11, gamma_e: 9.0, ..p }); }
        let e = q.elapsed().as_secs_f32() * 200.0;
        println!("TIME detect without body {a:.1}, with {b:.1}, new pose {c:.1}, one iteration {:.2} ms ({} contacts)", (e - b) / 12.0, d.contacts.len());
    }
    println!("moved > 30 mm: {}", far.iter().filter(|&&v| (s.x[v] - x[v]).norm() > 0.03).count());
    times.sort_by(f32::total_cmp);
    println!("{} points, moved: half under {:.2} mm, 90% under {:.1}, most {:.1} | step {:.0} ms, worst {:.0}", by.len(), by[by.len() / 2], by[by.len() * 9 / 10], by.last().unwrap(), times[times.len() / 2], times.last().unwrap());
}
