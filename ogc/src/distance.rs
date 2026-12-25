//! Closest points between primitives, with the feature (vertex, edge, interior) they lie on.

use crate::math::V3;

/// Feature of a triangle: local vertex 0..3, local edge (0:01, 1:12, 2:20), or the open interior.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriFeat {
    V(u8),
    E(u8),
    F,
}

/// Feature of a segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegFeat {
    V(u8),
    I,
}

/// Closest point of `p` on triangle abc: barycentric weights and the feature it lies on.
pub fn point_triangle(p: V3, a: V3, b: V3, c: V3) -> ([f32; 3], TriFeat) {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return ([1.0, 0.0, 0.0], TriFeat::V(0));
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return ([0.0, 1.0, 0.0], TriFeat::V(1));
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let den = d1 - d3;
        let v = if den > 0.0 { d1 / den } else { 0.0 };
        return ([1.0 - v, v, 0.0], if v <= 0.0 { TriFeat::V(0) } else if v >= 1.0 { TriFeat::V(1) } else { TriFeat::E(0) });
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return ([0.0, 0.0, 1.0], TriFeat::V(2));
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let den = d2 - d6;
        let w = if den > 0.0 { d2 / den } else { 0.0 };
        return ([1.0 - w, 0.0, w], if w <= 0.0 { TriFeat::V(0) } else if w >= 1.0 { TriFeat::V(2) } else { TriFeat::E(2) });
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let den = (d4 - d3) + (d5 - d6);
        let w = if den > 0.0 { (d4 - d3) / den } else { 0.0 };
        return ([0.0, 1.0 - w, w], if w <= 0.0 { TriFeat::V(1) } else if w >= 1.0 { TriFeat::V(2) } else { TriFeat::E(1) });
    }
    let sum = va + vb + vc;
    if sum.abs() < 1e-30 {
        // Degenerate triangle: fall back to the closest vertex.
        let d = [ap.norm2(), bp.norm2(), cp.norm2()];
        let i = if d[0] <= d[1] && d[0] <= d[2] { 0 } else if d[1] <= d[2] { 1 } else { 2 };
        let mut w = [0.0; 3];
        w[i] = 1.0;
        return (w, TriFeat::V(i as u8));
    }
    let den = 1.0 / sum;
    let v = vb * den;
    let w = vc * den;
    ([1.0 - v - w, v, w], TriFeat::F)
}

/// Closest points of segments p0p1 and q0q1: parameters s (on p), t (on q) and the features.
pub fn segment_segment(p0: V3, p1: V3, q0: V3, q1: V3) -> (f32, f32, SegFeat, SegFeat) {
    let d1 = p1 - p0;
    let d2 = q1 - q0;
    let r = p0 - q0;
    let a = d1.dot(d1);
    let e = d2.dot(d2);
    let f = d2.dot(r);
    let (mut s, mut t);
    const EPS: f32 = 1e-20;
    if a <= EPS && e <= EPS {
        s = 0.0;
        t = 0.0;
    } else if a <= EPS {
        s = 0.0;
        t = (f / e).clamp(0.0, 1.0);
    } else {
        let c = d1.dot(r);
        if e <= EPS {
            t = 0.0;
            s = (-c / a).clamp(0.0, 1.0);
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            s = if denom > 1e-12 * a * e { ((b * f - c * e) / denom).clamp(0.0, 1.0) } else { 0.0 };
            t = (b * s + f) / e;
            if t < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            }
        }
    }
    // Refine once: closest on p to the found q point, then back (guards against clamping order).
    let q = q0 + d2 * t;
    if a > EPS {
        s = ((q - p0).dot(d1) / a).clamp(0.0, 1.0);
    }
    let p = p0 + d1 * s;
    if e > EPS {
        t = ((p - q0).dot(d2) / e).clamp(0.0, 1.0);
    }
    let fs = if s <= 0.0 { SegFeat::V(0) } else if s >= 1.0 { SegFeat::V(1) } else { SegFeat::I };
    let ft = if t <= 0.0 { SegFeat::V(0) } else if t >= 1.0 { SegFeat::V(1) } else { SegFeat::I };
    (s, t, fs, ft)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v3;
    use crate::rng::Rng;

    fn brute_tri(p: V3, a: V3, b: V3, c: V3) -> f32 {
        let n = 200;
        let mut best = f32::MAX;
        for i in 0..=n {
            for j in 0..=(n - i) {
                let u = i as f32 / n as f32;
                let v = j as f32 / n as f32;
                let q = a * (1.0 - u - v) + b * u + c * v;
                best = best.min((q - p).norm());
            }
        }
        best
    }

    #[test]
    fn point_triangle_matches_brute_force() {
        let mut r = Rng::new(7);
        for _ in 0..300 {
            let (a, b, c, p) = (r.v3(1.0), r.v3(1.0), r.v3(1.0), r.v3(1.5));
            let (w, f) = point_triangle(p, a, b, c);
            let q = a * w[0] + b * w[1] + c * w[2];
            let d = (q - p).norm();
            let bd = brute_tri(p, a, b, c);
            assert!((w[0] + w[1] + w[2] - 1.0).abs() < 1e-4);
            assert!(d <= bd + 1e-4 && d >= bd - 0.03, "{d} vs {bd}");
            match f {
                TriFeat::V(i) => assert!(w[i as usize] == 1.0),
                TriFeat::E(e) => assert!(w[((e + 2) % 3) as usize] == 0.0),
                TriFeat::F => assert!(w.iter().all(|x| *x > 0.0)),
            }
        }
    }

    #[test]
    fn segment_segment_matches_brute_force() {
        let mut r = Rng::new(11);
        for k in 0..400 {
            let (p0, p1, q0) = (r.v3(1.0), r.v3(1.0), r.v3(1.0));
            let q1 = if k % 4 == 0 { q0 + (p1 - p0) * r.f(-1.0, 1.0) } else { r.v3(1.0) };
            let (s, t, _, _) = segment_segment(p0, p1, q0, q1);
            let d = ((p0 + (p1 - p0) * s) - (q0 + (q1 - q0) * t)).norm();
            let mut best = f32::MAX;
            for i in 0..=100 {
                for j in 0..=100 {
                    let a = p0 + (p1 - p0) * (i as f32 / 100.0);
                    let b = q0 + (q1 - q0) * (j as f32 / 100.0);
                    best = best.min((a - b).norm());
                }
            }
            assert!(d <= best + 1e-4, "{d} vs {best}");
        }
        let (_, _, fs, ft) = segment_segment(v3(0., 0., 0.), v3(1., 0., 0.), v3(0.5, 1., 0.), v3(0.5, 2., 0.));
        assert_eq!((fs, ft), (SegFeat::I, SegFeat::V(0)));
    }
}
