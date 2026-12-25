//! Contact detection (paper algorithms 1 and 2) with the conservative bounds (equations 21 to 26), plus the one-sided
//! contact of section 3.9 for the body and for clothing layers that already cut into each other.
//!
//! `a in U_a` contacts between cloth primitives are `Vf` and `Ee`. They keep what is apart, apart. The game hands us
//! clothes that already cut into each other or into the body, which the paper's guarantee does not cover: those pairs
//! get a `Plane` contact towards the right side and are left out of the bounds until they are apart.

use rayon::prelude::*;

use crate::bvh::{Bvh, Groups};
use crate::detect::{Detector, nearest_tri};
use crate::distance::{TriFeat, point_triangle, segment_segment};
use crate::math::V3;
use crate::mesh::Mesh;

#[derive(Clone, Copy, Debug)]
pub struct Radii {
    /// Contact radius between cloth.
    pub r: f32,
    /// Contact radius between different layers.
    pub between: f32,
    /// Query radius, at least `r` and `between`.
    pub rq: f32,
    /// Distance cloth keeps from the body.
    pub body: f32,
    /// How deep in the body cloth is still found.
    pub body_depth: f32,
    /// How deep behind a lower layer an upper one is still found.
    pub layer_depth: f32,
    /// Share of the distance a point may move (0 < g < 0.5).
    pub gamma_p: f32,
    /// Contact of a garment with itself.
    pub own: bool,
    /// Sheets of one garment made closer than this (cloth and lining, a folded hem) are stitched, not kept apart.
    pub stitch: f32,
    /// Parts of one garment made closer than this never collide with each other.
    pub apart: f32,
    /// Look for new neighbours of only one in so many groups each time. What is known is still measured every time.
    pub parts: u32,
    /// Clothes that are worn: skin only ever pushes cloth outwards. Cloth that a limb has passed through is let go, so
    /// that it can return, instead of being kept on the wrong side of that limb.
    pub worn: bool,
    /// Cloth keeps at least this far from the skin, even where it was made closer, and
    pub least: f32,
    /// only what was made deeper under the skin than this is meant to be there.
    pub tucked: f32,
}

impl Default for Radii {
    fn default() -> Self {
        Radii { r: 0.002, between: 0.002, rq: 0.006, body: 0.002, body_depth: 0.04, layer_depth: 0.02, gamma_p: 0.45, own: true, stitch: 0.004, apart: 0.004, parts: 1, worn: false, least: 0.0, tucked: 0.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Point `v[0]` against the face `v[1..n]` (a vertex, an edge or a triangle).
    Vf,
    /// Edge `v[0], v[1]` against edge `v[2], v[3]`.
    Ee,
    /// `sum w x` must stay `r` above the plane.
    Plane,
    /// `sum w x` is pulled to height `r` over the plane, from both sides.
    Stitch,
}

#[derive(Clone, Copy, Debug)]
pub struct Contact {
    pub kind: Kind,
    pub n: u8,
    pub v: [u32; 4],
    pub w: [f32; 4],
    pub r: f32,
    pub dir: V3,
    pub off: f32,
    /// Fades nearly parallel edge pairs (Li et al. 2020).
    pub fade: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Hit {
    pub n: V3,
    /// Distance, or height over the plane.
    pub d: f32,
    pub w: [f32; 4],
}

impl Contact {
    /// Direction, distance and weights at the present positions.
    #[inline]
    pub fn eval(&self, x: &[V3]) -> Hit {
        let p = |i: usize| x[self.v[i] as usize];
        let w = match self.kind {
            Kind::Plane | Kind::Stitch => {
                let q = (0..self.n as usize).fold(V3::ZERO, |a, i| a + p(i) * self.w[i]);
                return Hit { n: self.dir, d: q.dot(self.dir) - self.off, w: self.w };
            }
            Kind::Vf => match self.n {
                2 => [1.0, -1.0, 0.0, 0.0],
                3 => {
                    let e = p(2) - p(1);
                    let t = ((p(0) - p(1)).dot(e) / e.norm2().max(1e-30)).clamp(0.0, 1.0);
                    [1.0, t - 1.0, -t, 0.0]
                }
                _ => {
                    let (b, _) = point_triangle(p(0), p(1), p(2), p(3));
                    [1.0, -b[0], -b[1], -b[2]]
                }
            },
            Kind::Ee => {
                let (s, t, _, _) = segment_segment(p(0), p(1), p(2), p(3));
                [1.0 - s, s, t - 1.0, -t]
            }
        };
        let g = (0..self.n as usize).fold(V3::ZERO, |a, i| a + p(i) * w[i]);
        let d = g.norm();
        Hit { n: if d > 1e-12 { g / d } else { V3::ZERO }, d, w }
    }
}

/// The body: moved by the animation, never by the cloth.
#[derive(Clone, Debug, Default)]
pub struct Body {
    pub mesh: Mesh,
    pub pos: Vec<V3>,
    pub tri_n: Vec<V3>,
    pub vert_n: Vec<V3>,
    pub(crate) tri_bvh: Bvh,
    pub(crate) edge_bvh: Bvh,
    pub(crate) groups: Groups,
}

pub(crate) fn tri_box(m: &Mesh, x: &[V3], t: usize) -> (V3, V3) {
    let [a, b, c] = m.tris[t].map(|v| x[v as usize]);
    (a.min(b).min(c), a.max(b).max(c))
}

pub(crate) fn edge_box(m: &Mesh, x: &[V3], e: usize) -> (V3, V3) {
    let [a, b] = m.edges[e].map(|v| x[v as usize]);
    (a.min(b), a.max(b))
}

/// Unit triangle normals (times `flip`) and angle-weighted vertex normals.
pub fn normals(m: &Mesh, x: &[V3], flip: Option<&[f32]>) -> (Vec<V3>, Vec<V3>) {
    let tri: Vec<V3> = (m.tris.par_iter().enumerate())
        .map(|(i, t)| {
            let [a, b, c] = t.map(|v| x[v as usize]);
            (b - a).cross(c - a).normalized() * flip.map_or(1.0, |f| f[i])
        })
        .collect();
    let vert = (0..m.n)
        .into_par_iter()
        .map(|v| {
            let mut n = V3::ZERO;
            for &t in m.v_tris.get(v) {
                let t = t as usize;
                let k = m.tris[t].iter().position(|&w| w as usize == v).unwrap();
                let e1 = (x[m.tris[t][(k + 1) % 3] as usize] - x[v]).normalized();
                let e2 = (x[m.tris[t][(k + 2) % 3] as usize] - x[v]).normalized();
                n += tri[t] * e1.dot(e2).clamp(-1.0, 1.0).acos();
            }
            n.normalized()
        })
        .collect();
    (tri, vert)
}

pub(crate) fn edge_normal(m: &Mesh, tri_n: &[V3], e: usize) -> V3 {
    m.e_tris.get(e).iter().fold(V3::ZERO, |a, &t| a + tri_n[t as usize]).normalized()
}

pub(crate) fn feature_normal(m: &Mesh, tri_n: &[V3], vert_n: &[V3], t: usize, f: TriFeat) -> V3 {
    match f {
        TriFeat::F => tri_n[t],
        TriFeat::E(k) => edge_normal(m, tri_n, m.tri_edges[t][k as usize] as usize),
        TriFeat::V(k) => vert_n[m.tris[t][k as usize] as usize],
    }
}

/// `true` on the open rim of a sheet, where inside and outside mean nothing.
pub(crate) fn on_rim(m: &Mesh, rim: &[bool], t: usize, f: TriFeat) -> bool {
    match f {
        TriFeat::F => false,
        TriFeat::E(k) => m.e_tris.get(m.tri_edges[t][k as usize] as usize).len() < 2,
        TriFeat::V(k) => rim[m.tris[t][k as usize] as usize],
    }
}

fn rim(m: &Mesh) -> Vec<bool> {
    let mut out = vec![false; m.n];
    for (e, ends) in m.edges.iter().enumerate() {
        if m.e_tris.get(e).len() < 2 {
            ends.iter().for_each(|&v| out[v as usize] = true);
        }
    }
    out
}

pub(crate) fn bary(p: [V3; 3], w: [f32; 3]) -> V3 {
    p[0] * w[0] + p[1] * w[1] + p[2] * w[2]
}

/// Distance, face, place on it, and which part of it that is.
pub(crate) type Near = (f32, usize, [f32; 3], TriFeat);

impl Body {
    pub fn new(n: usize, tris: &[[u32; 3]], pos: &[V3]) -> Body {
        let mesh = Mesh::new(n, tris);
        let tri_bvh = Bvh::build(mesh.tris.len(), |t| tri_box(&mesh, pos, t));
        let edge_bvh = Bvh::build(mesh.edges.len(), |e| edge_box(&mesh, pos, e));
        let used: Vec<u32> = (0..n as u32).filter(|&v| !mesh.v_tris.get(v as usize).is_empty()).collect();
        let groups = Groups::new(&used, |v| (pos[v as usize], pos[v as usize]));
        let mut b = Body { mesh, tri_bvh, edge_bvh, groups, ..Default::default() };
        b.set(pos);
        b
    }

    pub fn set(&mut self, pos: &[V3]) {
        assert_eq!(pos.len(), self.mesh.n);
        self.pos = pos.to_vec();
        (self.tri_n, self.vert_n) = normals(&self.mesh, pos, None);
        let (m, x) = (&self.mesh, &self.pos);
        self.tri_bvh.refit(|t| tri_box(m, x, t));
        self.edge_bvh.refit(|e| edge_box(m, x, e));
    }

    /// Closest face within `r`.
    pub(crate) fn face(&self, p: V3, r: f32) -> Option<Near> {
        let mut best: Option<Near> = None;
        self.tri_bvh.closest(p, r, |t, r| {
            let c = self.mesh.tris[t as usize].map(|v| self.pos[v as usize]);
            let (w, f) = point_triangle(p, c[0], c[1], c[2]);
            let d = (p - bary(c, w)).norm();
            if d < *r {
                *r = d;
                best = Some((d, t as usize, w, f));
            }
        });
        best
    }

    /// A place on a face and the way out there.
    pub(crate) fn at(&self, (_, t, w, f): Near) -> (V3, V3) {
        (bary(self.mesh.tris[t].map(|v| self.pos[v as usize]), w), feature_normal(&self.mesh, &self.tri_n, &self.vert_n, t, f))
    }

    /// Closest point within `r`: the point, its outward normal, the distance.
    pub fn nearest(&self, p: V3, r: f32) -> Option<(V3, V3, f32)> {
        self.face(p, r).map(|near| { let (q, n) = self.at(near); (q, n, near.0) })
    }

    /// Closest place within `r`: the corners of its face and their shares.
    pub fn on(&self, p: V3, r: f32) -> Option<([u32; 3], [f32; 3])> {
        self.face(p, r).map(|(_, t, w, _)| (self.mesh.tris[t], w))
    }

    /// Whether skin lies between `a` and `b`.
    pub fn between(&self, a: V3, b: V3) -> bool {
        let (way, mut any) = (b - a, false);
        self.tri_bvh.closest((a + b) * 0.5, way.norm() * 0.5 + 1e-4, |t, r| {
            let [p, q, s] = self.mesh.tris[t as usize].map(|v| self.pos[v as usize]);
            let (e, f, o) = (q - p, s - p, a - p);
            let h = way.cross(f);
            let det = e.dot(h);
            if det.abs() < 1e-14 { return; }
            let (u, k) = (o.dot(h) / det, o.cross(e));
            let (v, at) = (way.dot(k) / det, f.dot(k) / det);
            if u >= 0.0 && v >= 0.0 && u + v <= 1.0 && (0.0..=1.0).contains(&at) {
                (any, *r) = (true, 0.0);
            }
        });
        any
    }

    /// The closest place within `r` on a face that looks the way `n` does.
    pub fn alike(&self, p: V3, n: V3, r: f32) -> Option<V3> {
        let mut best = None;
        self.tri_bvh.closest(p, r, |t, r| {
            if self.tri_n[t as usize].dot(n) < 0.5 { return; }
            let c = self.mesh.tris[t as usize].map(|v| self.pos[v as usize]);
            let q = bary(c, point_triangle(p, c[0], c[1], c[2]).0);
            let d = (p - q).norm();
            if d < *r { (*r, best) = (d, Some(q)); }
        });
        best
    }

    /// The face of the skin closest to `p`, and the height over it.
    pub fn over(&self, p: V3, r: f32) -> Option<(u32, f32)> {
        self.face(p, r).map(|near| { let (q, n) = self.at(near); (near.1 as u32, if (p - q).dot(n) < 0.0 { -near.0 } else { near.0 }) })
    }

    /// Height over the skin, negative inside. None when further than `r`.
    pub fn height(&self, p: V3, r: f32) -> Option<f32> {
        self.nearest(p, r).map(|(c, n, d)| if (p - c).dot(n) < 0.0 { -d } else { d })
    }
}

/// What detection needs to know about the cloth that does not change from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct Cloth {
    pub mesh: Mesh,
    /// The shape the garment was made in. Only distances inside one garment are taken from it.
    pub rest: Vec<V3>,
    /// Lower layers lie closer to the skin. At most 32.
    pub layer: Vec<u8>,
    /// +1 when a triangle's winding faces away from the skin, -1 for linings.
    pub flip: Vec<f32>,
    /// Points of faces that already cut into their own garment as made: nothing between two of them is kept apart.
    pub crossed: Vec<bool>,
    /// Distance each point keeps from the skin: less where it was made closer, 0 where it was made under the skin.
    pub body_r: Vec<f32>,
    /// Bit `l`: made on the wrong side of layer `l`, so it is left alone there.
    pub skip: Vec<u32>,
    /// Point, face of the sheet next to it, place on that face, height over it as made.
    pub stitches: Vec<(u32, u32, [f32; 3], f32)>,
    pub(crate) rim: Vec<bool>,
    pub(crate) layers: usize,
}

impl Cloth {
    pub fn new(mesh: Mesh, rest: Vec<V3>, layer: Vec<u8>, flip: Vec<f32>) -> Cloth {
        assert!(rest.len() == mesh.n && layer.len() == mesh.n && flip.len() == mesh.tris.len());
        assert!(mesh.tris.iter().all(|t| t.iter().all(|&v| layer[v as usize] == layer[t[0] as usize])));
        let layers = layer.iter().max().map_or(0, |l| *l as usize + 1);
        assert!(layers <= 32);
        let rim = rim(&mesh);
        let mut crossed = vec![false; mesh.n];
        for (e, t) in crossings(&mesh, &rest) {
            let (e, t) = (mesh.edges[e as usize], mesh.tris[t as usize]);
            if layer[e[0] as usize] == layer[t[0] as usize] {
                e.iter().chain(&t).for_each(|&v| crossed[v as usize] = true);
            }
        }
        let n = mesh.n;
        Cloth { mesh, rest, layer, flip, crossed, body_r: vec![f32::MAX; n], skip: vec![0; n], stitches: Vec::new(), rim, layers }
    }

    /// Learns from the shape as made, on the skin it was made for, what the maker meant to be closer or hidden.
    pub fn learn(&mut self, skin: &Body, k: &Radii) {
        let x = self.rest.clone();
        let m = &self.mesh;
        let (tri_n, _) = normals(m, &x, Some(&self.flip));
        let trees = Detector::new(self, &x).tris;
        self.stitches = (0..m.n)
            .into_par_iter()
            .filter(|&v| !m.v_tris.get(v).is_empty())
            .filter_map(|v| {
                let ring = m.v_nbr.get(v);
                let other = |t: &[u32; 3]| t.iter().all(|w| *w != v as u32 && !ring.contains(w));
                let (_, t, w, _) = nearest_tri(&trees[self.layer[v] as usize], m, &x, x[v], k.stitch, other)?;
                Some((v as u32, t as u32, w, (x[v] - bary(m.tris[t].map(|v| x[v as usize]), w)).dot(tri_n[t])))
            })
            .collect();
        self.body_r = x.par_iter().map(|p| skin.height(*p, k.body_depth).map_or(f32::MAX, |h| if h < -k.tucked { 0.0 } else { (0.8 * h).max(k.least) })).collect();
        if self.layers > 1 {
            let d = Detector::new(self, &x).detect(self, &x, None, k);
            self.skip = d.tangled;
        }
    }
}

/// Edge-triangle crossings of the cloth with itself, exactly tested. For checks, not for the solver.
pub fn crossings(m: &Mesh, x: &[V3]) -> Vec<(u32, u32)> {
    let bvh = Bvh::build(m.tris.len(), |t| tri_box(m, x, t));
    (0..m.edges.len())
        .into_par_iter()
        .flat_map_iter(|e| {
            let ev = m.edges[e];
            let [a, b] = ev.map(|v| x[v as usize]);
            let mut out = Vec::new();
            bvh.boxed(a.min(b), a.max(b), |t| {
                let tv = m.tris[t as usize];
                if tv.contains(&ev[0]) || tv.contains(&ev[1]) {
                    return;
                }
                if pierces(a, b, tv.map(|v| x[v as usize])) {
                    out.push((e as u32, t));
                }
            });
            out
        })
        .collect()
}

/// Does segment ab go through the triangle? In f64.
pub fn pierces(a: V3, b: V3, t: [V3; 3]) -> bool {
    type D = [f64; 3];
    let d = |v: V3| -> D { [v.x as f64, v.y as f64, v.z as f64] };
    let vol = |p: D, q: D, r: D, s: D| {
        let u: D = std::array::from_fn(|i| q[i] - p[i]);
        let v: D = std::array::from_fn(|i| r[i] - p[i]);
        let w: D = std::array::from_fn(|i| s[i] - p[i]);
        u[0] * (v[1] * w[2] - v[2] * w[1]) - u[1] * (v[0] * w[2] - v[2] * w[0]) + u[2] * (v[0] * w[1] - v[1] * w[0])
    };
    let (a, b, [p, q, r]) = (d(a), d(b), t.map(d));
    if vol(a, p, q, r) * vol(b, p, q, r) >= 0.0 {
        return false;
    }
    let (i, j, k) = (vol(a, b, p, q), vol(a, b, q, r), vol(a, b, r, p));
    (i > 0.0 && j > 0.0 && k > 0.0) || (i < 0.0 && j < 0.0 && k < 0.0)
}
