//! Paper algorithms 3 and 4: backward Euler by vertex block descent, with every point kept inside its bound.
//!
//! The cloth is pulled to a target shape, the one the game's skinning gives. Strain and folds are measured against that
//! target, so cloth that touches nothing keeps exactly the shape the game gave it.
use rayon::prelude::*;

use crate::contact::{Body, Cloth, Contact, Kind, Radii};
use crate::detect::{Detected, Detector};
use crate::energy::{Rest, activation, fold, friction_scale, wrap};
use crate::math::{M3, V3};
use crate::mesh::Csr;

#[derive(Clone, Copy, Debug)]
pub struct Params {
    pub dt: f32,
    pub iterations: u32,
    /// Contact stiffness, N/m.
    pub k_contact: f32,
    pub friction: f32,
    /// Speed under which friction fades, m/s.
    pub eps_v: f32,
    /// kg/m2
    pub density: f32,
    /// Pull to the target shape, N/m per m2 of cloth. 0: free cloth.
    pub k_attach: f32,
    /// Distance from the target at which that pull has doubled, m. Keeps a sleeve from sliding up an arm.
    pub far: f32,
    /// Lame parameters of the sheet, N/m.
    pub mu: f32,
    pub lambda: f32,
    /// Hold between stitched sheets, N/m.
    pub k_stitch: f32,
    /// Fold stiffness, N m.
    pub k_bend: f32,
    /// Stiffness damping, s.
    pub damping: f32,
    pub gravity: V3,
    /// Share of points held back by their bound that asks for a new detection.
    pub gamma_e: f32,
    pub radii: Radii,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            dt: 1.0 / 60.0, iterations: 10, k_contact: 2e4, friction: 0.2, eps_v: 1e-2, density: 0.2, k_attach: 5e5, far: 0.025,
            mu: 500.0, lambda: 500.0, k_stitch: 500.0, k_bend: 1e-4, damping: 0.0, gravity: V3::ZERO, gamma_e: 0.01, radii: Radii::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub detections: u32,
    pub contacts: usize,
    pub tangled: usize,
    pub held_back: usize,
    /// Greatest move of a point from where its bound was taken, over the bound. Never above 1.
    pub worst_use: f32,
    /// Mean force left on a point after the last iteration, N.
    pub residual: f32,
}

#[derive(Clone, Copy, Default)]
struct Hinge {
    v: [u32; 4],
    angle: f32,
    k: f32,
}

pub struct Sim {
    pub cloth: Cloth,
    pub x: Vec<V3>,
    pub vel: Vec<V3>,
    /// Points that do not move by themselves.
    pub pinned: Vec<bool>,
    detector: Detector,
    colors: Vec<Vec<u32>>,
    target: Vec<V3>,
    rest: Vec<Rest>,
    area: Vec<f32>,
    hinges: Vec<Hinge>,
    v_hinges: Csr<(u32, u8)>,
}

impl Sim {
    pub fn new(cloth: Cloth, target: &[V3]) -> Sim {
        let m = &cloth.mesh;
        let mut hinges = Vec::new();
        for (e, &[a, b]) in m.edges.iter().enumerate() {
            let &[t, u] = m.e_tris.get(e) else { continue };
            let &[c, d] = m.e_opp.get(e) else { continue };
            // abc must run a, b; a pair wound against each other still folds the same way
            let forward = |t: u32| { let v = m.tris[t as usize]; (0..3).any(|i| v[i] == a && v[(i + 1) % 3] == b) };
            let (c, d) = if forward(t) || !forward(u) { (c, d) } else { (d, c) };
            if c != d {
                hinges.push(Hinge { v: [a, b, c, d], ..Default::default() });
            }
        }
        let v_hinges = Csr::build(m.n, hinges.iter().enumerate().flat_map(|(i, h)| {
            let v = h.v;
            (0..4u8).map(move |k| (v[k as usize], (i as u32, k)))
        }));
        let mut s = Sim {
            detector: Detector::new(&cloth, target), colors: m.colors(), x: target.to_vec(), vel: vec![V3::ZERO; m.n],
            pinned: vec![false; m.n], target: Vec::new(), rest: Vec::new(), area: Vec::new(), hinges, v_hinges, cloth,
        };
        s.set_target(target);
        s
    }

    /// The shape the cloth is pulled to, and from which it has no strain.
    pub fn set_target(&mut self, target: &[V3]) {
        let m = &self.cloth.mesh;
        assert_eq!(target.len(), m.n);
        self.target = target.to_vec();
        let at = |v: u32| target[v as usize];
        self.rest = m.tris.par_iter().map(|t| Rest::new(t.map(at))).collect();
        self.area = vec![0.0; m.n];
        for (t, r) in m.tris.iter().zip(&self.rest) {
            t.iter().for_each(|&v| self.area[v as usize] += r.area / 3.0);
        }
        self.hinges.par_iter_mut().for_each(|h| {
            let [a, b, c, d] = h.v.map(at);
            h.k = 0.0;
            if let Some((angle, _)) = fold(a, b, c, d) {
                let areas = 0.5 * ((b - a).cross(c - a).norm() + (b - a).cross(d - a).norm());
                h.angle = angle;
                h.k = (b - a).norm2() / areas.max(1e-8);
            }
        });
    }

    pub fn target(&self) -> &[V3] {
        &self.target
    }

    /// A new target, with the cloth taken along by as much as its target moved.
    pub fn follow(&mut self, target: &[V3]) {
        for (x, (new, old)) in self.x.iter_mut().zip(target.iter().zip(&self.target)) {
            *x += *new - *old;
        }
        self.set_target(target);
    }

    pub fn detect(&mut self, body: Option<&Body>, r: &Radii) -> Detected {
        self.detector.detect(&self.cloth, &self.x, body, r)
    }

    /// One time step from `self.x`.
    pub fn step(&mut self, body: Option<&Body>, p: &Params) -> Stats {
        let n = self.cloth.mesh.n;
        let h = p.dt;
        let start = self.x.clone();
        let inertia: Vec<V3> =
            (0..n).map(|v| if self.pinned[v] { start[v] } else { start[v] + self.vel[v] * h + p.gravity * (h * h) }).collect();
        let mut stats = Stats::default();
        let mut from = start.clone();
        let mut found = Detected::default();
        let mut touch: Csr<(u32, u8)> = Csr::default();
        let mut need = true;
        for i in 0..p.iterations {
            if std::mem::take(&mut need) {
                found = self.detector.detect(&self.cloth, &self.x, body, &p.radii);
                let c = &found.contacts;
                touch = Csr::build(n, c.iter().enumerate().flat_map(|(i, c)| {
                    let v = c.v;
                    (0..c.n).map(move |k| (v[k as usize], (i as u32, k)))
                }));
                from.copy_from_slice(&self.x);
                stats.detections += 1;
            }
            if i == 0 {
                // Equation 28.
                self.x.copy_from_slice(&inertia);
                hold(&mut self.x, &from, &found);
            }
            for c in 0..self.colors.len() {
                let moved: Vec<V3> = self.colors[c]
                    .par_iter()
                    .with_min_len(64)
                    .map(|&v| {
                        let v = v as usize;
                        if self.pinned[v] || self.area[v] == 0.0 {
                            return self.x[v];
                        }
                        let (f, m) = self.block(v, &inertia, &start, &found.contacts, touch.get(v), p);
                        let dx = m.solve(f).unwrap_or(V3::ZERO);
                        if dx.is_finite() { self.x[v] + dx } else { self.x[v] }
                    })
                    .collect();
                for (&v, x) in self.colors[c].iter().zip(moved) {
                    self.x[v as usize] = x;
                }
            }
            stats.held_back = hold(&mut self.x, &from, &found);
            need = stats.held_back as f32 >= (p.gamma_e * n as f32).max(1.0);
        }
        stats.worst_use = (0..n)
            .filter(|&v| found.tangled[v] == 0)
            .map(|v| ((self.x[v] - from[v]).norm() - 2e-7).max(0.0) / found.bound[v].max(1e-12))
            .fold(0.0, f32::max);
        stats.contacts = found.contacts.len();
        stats.tangled = found.tangled.iter().filter(|t| **t != 0).count();
        let left: f32 = (0..n)
            .into_par_iter()
            .filter(|&v| !self.pinned[v] && self.area[v] > 0.0)
            .map(|v| self.block(v, &inertia, &start, &found.contacts, touch.get(v), p).0.norm())
            .sum();
        stats.residual = left / n.max(1) as f32;
        for v in 0..n {
            self.vel[v] = (self.x[v] - start[v]) / h;
        }
        stats
    }

    /// Force and Hessian of one point (algorithm 4, lines 3 to 27).
    fn block(&self, v: usize, inertia: &[V3], start: &[V3], contacts: &[Contact], touch: &[(u32, u8)], p: &Params) -> (V3, M3) {
        let (x, m) = (&self.x, &self.cloth.mesh);
        let ih2 = 1.0 / (p.dt * p.dt);
        let mass = p.density * self.area[v] * ih2;
        let away = self.target[v] - x[v];
        let pull = p.k_attach * self.area[v] * (1.0 + away.norm2() / (p.far * p.far));
        let mut f = (inertia[v] - x[v]) * mass + away * pull;
        let mut h = M3::ZERO;
        for &t in m.v_tris.get(v) {
            let tv = m.tris[t as usize];
            let i = tv.iter().position(|&w| w as usize == v).unwrap();
            let (g, k) = self.rest[t as usize].force(tv.map(|w| x[w as usize]), i, p.mu, p.lambda);
            f += g;
            h += k;
        }
        for &(i, k) in self.v_hinges.get(v) {
            let e = &self.hinges[i as usize];
            let [a, b, c, d] = e.v.map(|w| x[w as usize]);
            if e.k > 0.0
                && let Some((angle, g)) = fold(a, b, c, d)
            {
                let s = 2.0 * p.k_bend * e.k;
                f -= g[k as usize] * (s * wrap(angle - e.angle));
                h += M3::outer(g[k as usize], g[k as usize], s);
            }
        }
        if p.damping > 0.0 {
            let s = p.damping / p.dt;
            f -= h.mul_v(x[v] - start[v]) * s;
            h += h.scale(s);
        }
        h += M3::identity(mass + pull);
        for &(i, k) in touch {
            let c = &contacts[i as usize];
            let hit = c.eval(x);
            let (g1, g2) = match c.kind {
                Kind::Stitch => (p.k_stitch * (hit.d - c.r), p.k_stitch),
                Kind::Plane if hit.d >= c.r => (0.0, 0.0),
                Kind::Plane => (-p.k_contact * (c.r - hit.d), p.k_contact),
                _ => { let (_, a, b) = activation(hit.d, c.r, p.k_contact); (a * c.fade, b * c.fade) }
            };
            let w = hit.w[k as usize];
            if g1 == 0.0 || w == 0.0 {
                continue;
            }
            f += hit.n * (-g1 * w);
            h += M3::outer(hit.n, hit.n, g2 * w * w);
            if p.friction > 0.0 && c.kind != Kind::Stitch {
                let u = (0..c.n as usize)
                    .fold(V3::ZERO, |a, j| a + (x[c.v[j] as usize] - start[c.v[j] as usize]) * hit.w[j]);
                let u = u - hit.n * u.dot(hit.n);
                let s = p.friction * -g1 * friction_scale(u.norm(), p.eps_v * p.dt);
                f -= u * (s * w);
                h += (M3::identity(1.0) + M3::outer(hit.n, hit.n, -1.0)).scale(s * w * w);
            }
        }
        (f, h)
    }
}

/// Truncates every move to its bound (equation 27); returns how many were cut.
fn hold(x: &mut [V3], from: &[V3], d: &Detected) -> usize {
    let mut cut = 0;
    for v in 0..x.len() {
        let by = x[v] - from[v];
        let (len, most) = (by.norm(), d.bound[v]);
        if len > most {
            x[v] = from[v] + by * (most / len * 0.9999);
            cut += 1;
        }
    }
    cut
}
