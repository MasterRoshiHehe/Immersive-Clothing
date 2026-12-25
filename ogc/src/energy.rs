//! Energies per vertex: force and 3x3 Hessian block, as vertex block descent needs them.
use crate::math::{M3, V3};

/// Equation 18 with tau = r/2: value, first and second derivative by the distance.
///
/// k' is derived here from C1 continuity, k' = tau k (r - tau). The paper prints (tau - r)^2 in equation 19, which
/// does not have the unit of the other terms and is not continuous.
#[inline]
pub fn activation(d: f32, r: f32, k: f32) -> (f32, f32, f32) {
    if d >= r {
        return (0.0, 0.0, 0.0);
    }
    let tau = 0.5 * r;
    if d >= tau {
        let p = r - d;
        return (0.5 * k * p * p, -k * p, k);
    }
    let kl = tau * k * (r - tau);
    let d = d.max(1e-3 * r);
    let b = 0.5 * k * (r - tau) * (r - tau) + kl * tau.ln();
    (b - kl * d.ln(), -kl / d, kl / (d * d))
}

/// Friction of Li et al. 2020 in the form of Chen et al. 2024: f1(|u|) / |u|.
#[inline]
pub fn friction_scale(u: f32, eps: f32) -> f32 {
    if u >= eps { 1.0 / u } else { (2.0 - u / eps) / eps }
}

/// A triangle's rest state: inverse of the rest edge matrix, and area.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rest {
    b: [[f32; 2]; 2],
    pub area: f32,
}

impl Rest {
    pub fn new(p: [V3; 3]) -> Rest {
        let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
        let l = e1.norm();
        let area2 = e1.cross(e2).norm();
        if l < 1e-7 || area2 < 1e-10 {
            return Rest::default(); // a sliver has no stiffness
        }
        let (x2, y2) = (e2.dot(e1) / l, area2 / l);
        Rest { b: [[1.0 / l, -x2 / (l * y2)], [0.0, 1.0 / y2]], area: 0.5 * area2 }
    }

    fn weights(&self, i: usize) -> [f32; 2] {
        match i {
            0 => [-self.b[0][0] - self.b[1][0], -self.b[0][1] - self.b[1][1]],
            _ => self.b[i - 1],
        }
    }

    fn strain(&self, p: [V3; 3]) -> ([V3; 2], [f32; 3]) {
        let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
        let f = [e1 * self.b[0][0] + e2 * self.b[1][0], e1 * self.b[0][1] + e2 * self.b[1][1]];
        (f, [0.5 * (f[0].norm2() - 1.0), 0.5 * (f[1].norm2() - 1.0), 0.5 * f[0].dot(f[1])])
    }

    pub fn energy(&self, p: [V3; 3], mu: f32, la: f32) -> f32 {
        if self.area == 0.0 {
            return 0.0;
        }
        let (_, [a, b, c]) = self.strain(p);
        self.area * (mu * (a * a + b * b + 2.0 * c * c) + 0.5 * la * (a + b) * (a + b))
    }

    /// St. Venant-Kirchhoff force and Hessian on corner `i`, the Hessian made positive.
    pub fn force(&self, p: [V3; 3], i: usize, mu: f32, la: f32) -> (V3, M3) {
        if self.area == 0.0 {
            return (V3::ZERO, M3::ZERO);
        }
        let (f, [a, b, c]) = self.strain(p);
        let (s00, s11, s01) = (2.0 * mu * a + la * (a + b), 2.0 * mu * b + la * (a + b), 2.0 * mu * c);
        let w = self.weights(i);
        let force = (f[0] * (s00 * w[0] + s01 * w[1]) + f[1] * (s01 * w[0] + s11 * w[1])) * -self.area;
        // d2E/dx2 = A [ (w S w) I + mu (|w|^2 F F^T + Fw Fw^T) + la Fw Fw^T ]
        let ww = w[0] * w[0] + w[1] * w[1];
        let fw = f[0] * w[0] + f[1] * w[1];
        let geo = s00 * w[0] * w[0] + 2.0 * s01 * w[0] * w[1] + s11 * w[1] * w[1];
        // The other terms are positive; a compressed sheet makes `geo` negative, and it is left out then.
        let mut h = M3::identity(geo.max(0.0));
        h += M3::outer(f[0], f[0], mu * ww);
        h += M3::outer(f[1], f[1], mu * ww);
        h += M3::outer(fw, fw, mu + la);
        (force, h.scale(self.area))
    }
}

/// Fold angle over edge ab between triangles abc and bad, and its gradient by a, b, c, d.
pub fn fold(a: V3, b: V3, c: V3, d: V3) -> Option<(f32, [V3; 4])> {
    let e = b - a;
    let l = e.norm();
    let (n1, n2) = (e.cross(c - a), (d - a).cross(e));
    let (q1, q2) = (n1.norm2(), n2.norm2());
    if l < 1e-7 || q1 < 1e-20 || q2 < 1e-20 {
        return None;
    }
    let angle = n1.cross(n2).dot(e / l).atan2(n1.dot(n2));
    let (u1, u2) = (n1 / q1, n2 / q2);
    let gc = u1 * -l;
    let gd = u2 * -l;
    let ga = u1 * ((b - c).dot(e) / l) + u2 * ((b - d).dot(e) / l);
    let gb = u1 * ((c - a).dot(e) / l) + u2 * ((d - a).dot(e) / l);
    Some((angle, [ga, gb, gc, gd]))
}

pub fn wrap(a: f32) -> f32 {
    use std::f32::consts::PI;
    if a > PI { a - 2.0 * PI } else if a < -PI { a + 2.0 * PI } else { a }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v3;
    use crate::rng::Rng;

    #[test]
    fn activation_is_smooth_and_repels() {
        let (r, k) = (0.002f32, 1e4f32);
        for d in [0.5 * r, r] {
            let (a, b) = (activation(d * 0.99999, r, k), activation(d * 1.00001, r, k));
            assert!((a.0 - b.0).abs() < 1e-5 * k * r * r && (a.1 - b.1).abs() < 1e-3 * k * r, "at {d}");
        }
        let (a, b) = (activation(0.49999 * r, r, k), activation(0.50001 * r, r, k));
        assert!((a.2 - b.2).abs() < 1e-3 * k); // C2 at tau = r/2
        for i in 1..100 {
            let d = r * i as f32 / 100.0;
            let h = 1e-3 * r;
            let slope = (activation(d + h, r, k).0 - activation(d - h, r, k).0) / (2.0 * h);
            let g = activation(d, r, k).1;
            assert!(g < 0.0 && (slope - g).abs() < 0.02 * g.abs() + 1e-4 * k * r, "{d}: {slope} {g}");
        }
        assert!(activation(0.01 * r, r, k).1 < 20.0 * activation(0.5 * r, r, k).1);
    }

    #[test]
    fn membrane_force_and_hessian() {
        let mut rng = Rng::new(3);
        for _ in 0..200 {
            let q = [rng.v3(1.0), rng.v3(1.0), rng.v3(1.0)];
            let rest = Rest::new(q);
            if rest.area < 0.1 {
                continue;
            }
            assert!(rest.energy(q, 1.0, 1.0) < 1e-6);
            let p = q.map(|v| v * 1.3 + rng.v3(0.02)) /* stretched, so the Hessian is not clipped */;
            for i in 0..3 {
                let (f, h) = rest.force(p, i, 1.0, 0.7);
                for ax in 0..3 {
                    let mut dx = [0.0; 3];
                    dx[ax] = 5e-3;
                    let dx = V3::from_array(dx);
                    let (mut a, mut b) = (p, p);
                    a[i] += dx;
                    b[i] -= dx;
                    let slope = (rest.energy(a, 1.0, 0.7) - rest.energy(b, 1.0, 0.7)) / 1e-2;
                    assert!((slope + f.get(ax)).abs() < 0.01 * (1.0 + f.norm()), "{slope} {}", f.get(ax));
                    let df = (rest.force(b, i, 1.0, 0.7).0 - rest.force(a, i, 1.0, 0.7).0) / 1e-2;
                    let col = h.mul_v(dx / 5e-3);
                    assert!((df - col).norm() < 0.02 * (1.0 + col.norm()), "{df:?} {col:?}");
                }
            }
        }
    }

    #[test]
    fn fold_gradient() {
        let mut rng = Rng::new(5);
        for _ in 0..200 {
            let base = [v3(0., 0., 0.), v3(1., 0., 0.), v3(0.5, 1., 0.), v3(0.5, -1., 0.)];
            let p = base.map(|v| v + rng.v3(0.25));
            let (_, g) = fold(p[0], p[1], p[2], p[3]).unwrap();
            for i in 0..4 {
                for ax in 0..3 {
                    let mut dx = [0.0; 3];
                    dx[ax] = 2e-3;
                    let (mut a, mut b) = (p, p);
                    a[i] += V3::from_array(dx);
                    b[i] -= V3::from_array(dx);
                    let s = wrap(fold(a[0], a[1], a[2], a[3]).unwrap().0 - fold(b[0], b[1], b[2], b[3]).unwrap().0) / 4e-3;
                    assert!((s - g[i].get(ax)).abs() < 0.02, "{i} {ax}: {s} {}", g[i].get(ax));
                }
            }
        }
        let flat = fold(v3(0., 0., 0.), v3(1., 0., 0.), v3(0.5, 1., 0.), v3(0.5, -1., 0.)).unwrap();
        assert!(flat.0.abs() < 1e-6);
    }
}
