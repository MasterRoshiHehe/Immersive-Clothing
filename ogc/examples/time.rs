use ogc::{contact::*, math::*, mesh::Mesh, solver::*};
use std::time::Instant;
fn main() {
    let n: usize = std::env::args().nth(1).map_or(100, |a| a.parse().unwrap());
    let x: Vec<V3> = (0..n * n * 2).map(|i| { let k = i % (n * n); v3((k % n) as f32 * 0.006, if i >= n * n { 0.0025 } else { 0.0 } + 0.004 * ((k % n) as f32 * 0.3).sin(), (k / n) as f32 * 0.006) }).collect();
    let mut t = vec![];
    for l in 0..2 { for i in 0..n - 1 { for j in 0..n - 1 { let a = (l * n * n + i * n + j) as u32; let (b, c, d) = (a + 1, a + n as u32, a + n as u32 + 1); t.extend([[a, c, b], [b, c, d]]); } } }
    let m = Mesh::new(x.len(), &t);
    let layer = (0..x.len()).map(|i| (i >= n * n) as u8).collect();
    let f = vec![1.0; m.tris.len()];
    let body = Body::new(n * n, &t[..t.len() / 2], &x[..n * n].iter().map(|p| *p - v3(0.0, 0.0015, 0.0)).collect::<Vec<_>>());
    let c = Cloth::new(m, x.clone(), layer, f);
    let mut s = Sim::new(c, &x);
    println!("{} points {} tris {} colours", x.len(), s.cloth.mesh.tris.len(), s.cloth.mesh.colors().len());
    for (what, b) in [("no body", None), ("body", Some(&body))] {
        let q = Instant::now();
        for _ in 0..5 { s.detect(b, &Radii::default()); }
        println!("detect {what}: {:?}", q.elapsed() / 5);
    }
    for it in [1, 11] {
        let q = Instant::now();
        let st = s.step(Some(&body), &Params { iterations: it, gamma_e: 2.0, ..Default::default() });
        println!("step {it}: {:?} {st:?}", q.elapsed());
    }
}
