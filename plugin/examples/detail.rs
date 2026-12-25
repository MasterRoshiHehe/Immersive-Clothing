//! How far the near mesh of each piece is from the middle one, as made. args as for dump.
use ogc::contact::Body;
use ogc_cloth::wear::Shape;
#[path = "dump.rs"]
mod dump;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (found, _) = dump::first(&a[2], &a[1]);
    for g in found.chunk_by(|a, b| a.piece == b.piece).filter(|g| g.len() == 3) {
        let s: Vec<Shape> = g.iter().filter_map(|f| Shape::read(&f.models)).collect();
        if s.len() < 3 || s[1].made.len() < 500 { continue }
        for (what, from, to) in [("near over middle", 2, 1), ("middle over near", 1, 2)] {
            let b = Body::new(s[to].made.len(), &s[to].tris, &s[to].made);
            let mut h: Vec<f32> = s[from].made.iter().filter_map(|p| b.height(*p, 0.05)).map(|h| h * 1e3).collect();
            h.sort_by(f32::total_cmp);
            let q = |f: f32| h[((h.len() - 1) as f32 * f) as usize];
            println!("piece {} {what}: {} points, 1% {:.2}, 5% {:.2}, 25% {:.2}, half {:.2}, 75% {:.2}, 95% {:.2}, 99% {:.2} mm", g[0].piece, h.len(), q(0.01), q(0.05), q(0.25), q(0.5), q(0.75), q(0.95), q(0.99));
        }
    }
}
