//! Small 3D vector and symmetric 3x3 helpers. f32 throughout, like the paper's GPU version.

use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

pub const fn v3(x: f32, y: f32, z: f32) -> V3 {
    V3 { x, y, z }
}

impl V3 {
    pub const ZERO: V3 = v3(0.0, 0.0, 0.0);
    #[inline]
    pub fn dot(self, o: V3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    #[inline]
    pub fn cross(self, o: V3) -> V3 {
        v3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }
    #[inline]
    pub fn norm2(self) -> f32 {
        self.dot(self)
    }
    #[inline]
    pub fn norm(self) -> f32 {
        self.norm2().sqrt()
    }
    #[inline]
    pub fn normalized(self) -> V3 {
        let n = self.norm();
        if n > 1e-20 { self / n } else { V3::ZERO }
    }
    #[inline]
    pub fn min(self, o: V3) -> V3 {
        v3(self.x.min(o.x), self.y.min(o.y), self.z.min(o.z))
    }
    #[inline]
    pub fn max(self, o: V3) -> V3 {
        v3(self.x.max(o.x), self.y.max(o.y), self.z.max(o.z))
    }
    #[inline]
    pub fn get(self, i: usize) -> f32 {
        match i {
            0 => self.x,
            1 => self.y,
            _ => self.z,
        }
    }
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }
    pub fn from_array(a: [f32; 3]) -> V3 {
        v3(a[0], a[1], a[2])
    }
    pub fn to_array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }
}

impl Add for V3 {
    type Output = V3;
    #[inline]
    fn add(self, o: V3) -> V3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl Sub for V3 {
    type Output = V3;
    #[inline]
    fn sub(self, o: V3) -> V3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Mul<f32> for V3 {
    type Output = V3;
    #[inline]
    fn mul(self, s: f32) -> V3 {
        v3(self.x * s, self.y * s, self.z * s)
    }
}
impl Mul<V3> for f32 {
    type Output = V3;
    #[inline]
    fn mul(self, v: V3) -> V3 {
        v * self
    }
}
impl Div<f32> for V3 {
    type Output = V3;
    #[inline]
    fn div(self, s: f32) -> V3 {
        v3(self.x / s, self.y / s, self.z / s)
    }
}
impl Neg for V3 {
    type Output = V3;
    #[inline]
    fn neg(self) -> V3 {
        v3(-self.x, -self.y, -self.z)
    }
}
impl AddAssign for V3 {
    #[inline]
    fn add_assign(&mut self, o: V3) {
        *self = *self + o;
    }
}
impl SubAssign for V3 {
    #[inline]
    fn sub_assign(&mut self, o: V3) {
        *self = *self - o;
    }
}

/// Symmetric 3x3 matrix stored in full (row major) for simplicity.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct M3(pub [[f32; 3]; 3]);

impl M3 {
    pub const ZERO: M3 = M3([[0.0; 3]; 3]);
    pub fn identity(s: f32) -> M3 {
        M3([[s, 0.0, 0.0], [0.0, s, 0.0], [0.0, 0.0, s]])
    }
    /// s * a b^T
    #[inline]
    pub fn outer(a: V3, b: V3, s: f32) -> M3 {
        let a = [a.x, a.y, a.z];
        let b = [b.x, b.y, b.z];
        let mut m = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] = s * a[i] * b[j];
            }
        }
        M3(m)
    }
    #[inline]
    pub fn mul_v(&self, v: V3) -> V3 {
        let m = &self.0;
        v3(
            m[0][0] * v.x + m[0][1] * v.y + m[0][2] * v.z,
            m[1][0] * v.x + m[1][1] * v.y + m[1][2] * v.z,
            m[2][0] * v.x + m[2][1] * v.y + m[2][2] * v.z,
        )
    }
    pub fn scale(&self, s: f32) -> M3 {
        let mut m = self.0;
        m.iter_mut().flatten().for_each(|v| *v *= s);
        M3(m)
    }
    pub fn det(&self) -> f32 {
        let m = &self.0;
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    }
    /// Solves self * x = b. None when nearly singular.
    pub fn solve(&self, b: V3) -> Option<V3> {
        let m = &self.0;
        let d = self.det();
        let scale = m.iter().flatten().fold(0.0f32, |a, v| a.max(v.abs()));
        if !d.is_finite() || d.abs() <= 1e-12 * scale * scale * scale.max(1e-30) {
            return None;
        }
        let inv = 1.0 / d;
        let c00 = m[1][1] * m[2][2] - m[1][2] * m[2][1];
        let c01 = m[0][2] * m[2][1] - m[0][1] * m[2][2];
        let c02 = m[0][1] * m[1][2] - m[0][2] * m[1][1];
        let c10 = m[1][2] * m[2][0] - m[1][0] * m[2][2];
        let c11 = m[0][0] * m[2][2] - m[0][2] * m[2][0];
        let c12 = m[0][2] * m[1][0] - m[0][0] * m[1][2];
        let c20 = m[1][0] * m[2][1] - m[1][1] * m[2][0];
        let c21 = m[0][1] * m[2][0] - m[0][0] * m[2][1];
        let c22 = m[0][0] * m[1][1] - m[0][1] * m[1][0];
        let x = v3(
            (c00 * b.x + c01 * b.y + c02 * b.z) * inv,
            (c10 * b.x + c11 * b.y + c12 * b.z) * inv,
            (c20 * b.x + c21 * b.y + c22 * b.z) * inv,
        );
        x.is_finite().then_some(x)
    }

    /// Projects a symmetric matrix onto the positive semi-definite cone (Jacobi eigen decomposition).
    pub fn psd(&self) -> M3 {
        let mut a = [[0.0f64; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                a[i][j] = 0.5 * (self.0[i][j] as f64 + self.0[j][i] as f64);
            }
        }
        let mut v = [[1.0f64, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        for _ in 0..12 {
            let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
            if off < 1e-14 * (a[0][0].abs() + a[1][1].abs() + a[2][2].abs() + 1e-30) {
                break;
            }
            for (p, q) in [(0usize, 1usize), (0, 2), (1, 2)] {
                if a[p][q].abs() < 1e-300 {
                    continue;
                }
                let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let t = if theta == 0.0 { 1.0 } else { t };
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for k in 0..3 {
                    let akp = a[k][p];
                    let akq = a[k][q];
                    a[k][p] = c * akp - s * akq;
                    a[k][q] = s * akp + c * akq;
                }
                for k in 0..3 {
                    let apk = a[p][k];
                    let aqk = a[q][k];
                    a[p][k] = c * apk - s * aqk;
                    a[q][k] = s * apk + c * aqk;
                }
                for k in 0..3 {
                    let vkp = v[k][p];
                    let vkq = v[k][q];
                    v[k][p] = c * vkp - s * vkq;
                    v[k][q] = s * vkp + c * vkq;
                }
            }
        }
        let mut out = [[0.0f32; 3]; 3];
        for e in 0..3 {
            let l = a[e][e].max(0.0);
            if l == 0.0 {
                continue;
            }
            for i in 0..3 {
                for j in 0..3 {
                    out[i][j] += (l * v[i][e] * v[j][e]) as f32;
                }
            }
        }
        M3(out)
    }
}

impl Add for M3 {
    type Output = M3;
    #[inline]
    fn add(self, o: M3) -> M3 {
        let mut m = self.0;
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += o.0[i][j];
            }
        }
        M3(m)
    }
}
impl AddAssign for M3 {
    #[inline]
    fn add_assign(&mut self, o: M3) {
        *self = *self + o;
    }
}

/// Unit vectors t1, t2 spanning the plane orthogonal to unit n.
pub fn tangent_basis(n: V3) -> (V3, V3) {
    let a = if n.x.abs() < 0.9 { v3(1.0, 0.0, 0.0) } else { v3(0.0, 1.0, 0.0) };
    let t1 = n.cross(a).normalized();
    let t2 = n.cross(t1);
    (t1, t2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solve_and_psd() {
        let m = M3([[4.0, 1.0, 0.5], [1.0, 3.0, 0.2], [0.5, 0.2, 2.0]]);
        let b = v3(1.0, 2.0, 3.0);
        let x = m.solve(b).unwrap();
        assert!((m.mul_v(x) - b).norm() < 1e-5);
        // already PSD: unchanged
        let p = m.psd();
        for i in 0..3 {
            for j in 0..3 {
                assert!((p.0[i][j] - m.0[i][j]).abs() < 1e-4);
            }
        }
        // indefinite: negative eigenvalue removed
        let n = M3([[1.0, 0.0, 0.0], [0.0, -2.0, 0.0], [0.0, 0.0, 3.0]]).psd();
        assert!((n.0[1][1]).abs() < 1e-6 && (n.0[0][0] - 1.0).abs() < 1e-6 && (n.0[2][2] - 3.0).abs() < 1e-6);
        let r = M3([[0.0, 2.0, 0.0], [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]]).psd(); // eigen 2, -2, 1
        assert!((r.0[0][0] - 1.0).abs() < 1e-5 && (r.0[0][1] - 1.0).abs() < 1e-5);
    }
}
