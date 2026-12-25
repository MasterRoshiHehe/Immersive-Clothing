//! Contact detection (paper algorithms 1 and 2) with the conservative bounds (equations 21 to 26), and the one-sided
//! contacts of section 3.9.
//!
//! What is close to what is looked for in groups of neighbours, starting from the distance found last time. With
//! `Radii::parts` above 1 only some of the groups look for new neighbours each time; the others measure the ones they
//! know. That gives up the paper's guarantee, which a moving body does not leave anyway.
use rayon::prelude::*;

use crate::blocks::{edge_feasible, vertex_feasible};
use crate::bvh::{Bvh, Found, Groups};
use crate::contact::{Body, Cloth, Contact, Kind, Near, Radii, bary, edge_box, edge_normal, feature_normal, normals, on_rim, tri_box};
use crate::distance::{SegFeat, TriFeat, point_triangle, segment_segment};
use crate::math::V3;
use crate::mesh::Mesh;

/// Normals that disagree more than this belong to different body parts (a sleeve against the hip).
const FACING: f32 = -0.2;
/// Layers lie over each other along the way out of the skin. A face off to the side, like the turned edge of an open
/// front, is no layer over or under a point.
const STACKED: f32 = 0.5;
/// Under this distance the rounding of f32 is no longer small against the room `gamma_p` leaves.
const ROUNDING: f32 = 5e-6;
/// A point made closer to the skin than this is glued to it by the game, or hidden under it.
const MADE_ON_SKIN: f32 = 1e-4;
/// A search looks this much further than what was found last time before it looks everywhere.
const WIDER: f32 = 2.0;
/// Sheets further apart than this as made do not lie over each other.
pub const OVER: f32 = 0.08;

#[derive(Clone, Debug, Default)]
pub struct Detected {
    pub contacts: Vec<Contact>,
    /// Equation 21.
    pub bound: Vec<f32>,
    /// Bit `l`: the point is on the wrong side of layer `l`.
    pub tangled: Vec<u32>,
}

/// A point or a face of another part of the cloth that a point is near to.
type Pairs = (f32, Vec<(u32, f32)>, Vec<Contact>);
type Key = (u32, u32, u32, u32);
type EdgePairs = (f32, Vec<(Key, Contact)>);
/// Another edge, and the places on both.
type Cross = (u32, f32, f32);

/// What the last searches found. Kept, so that the next ones know where to begin.
#[derive(Clone, Debug, Default)]
struct Known {
    /// Of every point for every layer: the closest face.
    over: Vec<Option<Near>>,
    /// Of every edge: the edge of a lower layer that crosses its way.
    ridge: Vec<Option<Cross>>,
    vf: Vec<Pairs>,
    ee: Vec<EdgePairs>,
    /// Of every point: the closest skin.
    skin: Vec<Option<Near>>,
    /// Of every skin point for every layer: the closest face, and whether that is under the skin.
    tip: Vec<Option<(Near, bool)>>,
    /// Of every edge: the edge of the skin that crosses its way, and whether this one is under it.
    skin_ridge: Vec<Option<(Cross, bool)>>,
}

/// Primitives of one layer, numbered from 0 in the tree.
pub(crate) type Tree = (Bvh, Vec<u32>);

#[derive(Clone, Debug, Default)]
pub struct Detector {
    pub(crate) tris: Vec<Tree>,
    edges: Vec<Tree>,
    point_groups: Vec<Groups>,
    edge_groups: Vec<Groups>,
    known: Known,
    turn: usize,
}

/// The face of one tree closest to `p`, not further than `r`.
pub(crate) fn nearest_tri(tree: &Tree, m: &Mesh, x: &[V3], p: V3, r: f32, ok: impl Fn(&[u32; 3]) -> bool) -> Option<Near> {
    let mut best = None;
    tree.0.closest(p, r, |t, r| closer(m, x, p, tree.1[t as usize] as usize, &ok, r, &mut best));
    best
}

fn closer(m: &Mesh, x: &[V3], p: V3, t: usize, ok: &impl Fn(&[u32; 3]) -> bool, r: &mut f32, best: &mut Option<Near>) {
    if !ok(&m.tris[t]) {
        return;
    }
    let c = m.tris[t].map(|v| x[v as usize]);
    let (w, f) = point_triangle(p, c[0], c[1], c[2]);
    let d = (p - bary(c, w)).norm();
    if d < *r {
        *r = d;
        *best = Some((d, t, w, f));
    }
}

/// The box around some boxes.
fn around(b: impl Iterator<Item = (V3, V3)>) -> (V3, V3) {
    b.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).unwrap()
}

/// How far to look first: near the last distance, everywhere when nothing was there.
fn first(last: Option<f32>, reach: f32) -> f32 {
    last.map_or(reach, |d| (d * WIDER + 1e-3).min(reach))
}

/// Searches for every group whose turn it is, `each` results a primitive, and puts them where they belong.
fn search<T: Send>(groups: &Groups, each: usize, turn: (usize, usize), out: &mut [T], f: impl Fn(usize, &[u32], &mut Found, &mut Vec<T>) + Sync) {
    let got: Vec<(usize, Vec<T>)> = (0..groups.len())
        .into_par_iter()
        .filter(|g| g % turn.1 == turn.0)
        .map_init(Found::default, |found, g| {
            let ids = groups.get(g);
            let mut v = Vec::with_capacity(ids.len() * each);
            found.clear();
            f(g, ids, found, &mut v);
            debug_assert_eq!(v.len(), ids.len() * each);
            (g, v)
        })
        .collect();
    for (g, v) in got {
        let at = groups.get(g).iter().flat_map(|&id| (0..each).map(move |k| id as usize * each + k));
        at.zip(v).for_each(|(i, v)| out[i] = v);
    }
}

/// All that a detection works with.
struct Now<'a> {
    c: &'a Cloth,
    m: &'a Mesh,
    x: &'a [V3],
    k: &'a Radii,
    tri_n: Vec<V3>,
    vert_n: Vec<V3>,
}

impl Now<'_> {
    fn layer(&self, v: u32) -> usize {
        self.c.layer[v as usize] as usize
    }

    fn edge(&self, e: u32) -> [V3; 2] {
        self.m.edges[e as usize].map(|v| self.x[v as usize])
    }

    fn face(&self, t: usize, w: [f32; 3]) -> V3 {
        bary(self.m.tris[t].map(|v| self.x[v as usize]), w)
    }

    fn skipped(&self, a: &[u32], layer: usize) -> bool {
        a.iter().any(|&v| self.c.skip[v as usize] >> layer & 1 != 0)
    }

    /// Pairs that are not kept apart by distance.
    fn mixed(&self, tangled: &[u32], a: &[u32], b: &[u32]) -> bool {
        let (la, lb) = (self.layer(a[0]), self.layer(b[0]));
        if la == lb {
            let crossed = |a: &[u32]| a.iter().any(|&v| self.c.crossed[v as usize]);
            return !self.k.own || crossed(a) && crossed(b);
        }
        let off = |a: &[u32], l: usize| a.iter().any(|&v| (self.c.skip[v as usize] | tangled[v as usize]) >> l & 1 != 0);
        off(a, lb) || off(b, la)
    }

    /// Parts of one garment made too close to collide, seen by their points alone: this settles nearly all pairs of a
    /// garment with itself, before anything is measured.
    fn kin(&self, a: &[u32], b: &[u32]) -> bool {
        let (rest, near) = (&self.c.rest, self.k.apart * self.k.apart);
        self.layer(a[0]) == self.layer(b[0])
            && a.iter().any(|&a| b.iter().any(|&b| (rest[a as usize] - rest[b as usize]).norm2() <= near))
    }

    /// A point against the closest face of another layer: a contact when the face is on the wrong side.
    fn behind(&self, v: usize, (_, t, w, f): Near, outward: Option<V3>) -> Option<Contact> {
        let (m, x) = (self.m, self.x);
        let face = feature_normal(m, &self.tri_n, &self.vert_n, t, f);
        let up = if self.layer(v as u32) > self.layer(m.tris[t][0]) { 1.0 } else { -1.0 };
        let by = x[v] - self.face(t, w);
        if on_rim(m, &self.c.rim, t, f) || by.dot(face) * up >= 0.0 || face.dot(self.vert_n[v]) < FACING {
            return None;
        }
        let dir = -by.normalized();
        if dir.dot(outward.unwrap_or(self.vert_n[v])) * up < STACKED {
            return None;
        }
        let [a, b, e] = m.tris[t];
        Some(self.plane4([v as u32, a, b, e], [1.0, -w[0], -w[1], -w[2]], dir))
    }

    /// Two edges of different layers that have passed through each other.
    fn passed(&self, e: u32, (o, s, t): Cross) -> Option<Contact> {
        let ([a, b], [p, q]) = (self.edge(e), self.edge(o));
        let by = (a + (b - a) * s) - (p + (q - p) * t);
        let d = by.norm();
        let (up, low) = (edge_normal(self.m, &self.tri_n, e as usize), edge_normal(self.m, &self.tri_n, o as usize));
        if d < 1e-7 || by.dot(low) > -STACKED * d || by.dot(up) > -STACKED * d {
            return None;
        }
        let ([a, b], [p, q]) = (self.m.edges[e as usize], self.m.edges[o as usize]);
        Some(self.plane4([a, b, p, q], [1.0 - s, s, t - 1.0, -t], -by / d))
    }

    /// Contact radius of two parts: layers over each other keep further apart than a garment from itself. A sleeve against
    /// a hip needs no such room, and would press the lower one into the skin.
    fn r(&self, a: u32, b: u32) -> f32 {
        let over = self.layer(a) != self.layer(b) && (self.c.rest[a as usize] - self.c.rest[b as usize]).norm2() < OVER * OVER;
        if over { self.k.between } else { self.k.r }
    }

    fn plane4(&self, v: [u32; 4], w: [f32; 4], dir: V3) -> Contact {
        Contact { kind: Kind::Plane, n: 4, v, w, r: self.r(v[0], v[3]), dir, off: 0.0, fade: 1.0 }
    }

    /// From this distance to the skin on a contact is known, before it does anything.
    fn soon(&self) -> f32 {
        self.k.body + self.k.gamma_p * self.k.rq
    }

    /// Cloth `p` against skin `q`, `inside` when `p` is under the skin. `n`: the way out at `q`.
    fn skin_plane(&self, p: V3, (q, n): (V3, V3), inside: bool, v: [u32; 4], w: [f32; 4], count: u8, cloth_n: V3) -> Option<Contact> {
        let r = v[..count as usize].iter().fold(self.k.body, |a, &v| a.min(self.c.body_r[v as usize]));
        let g = p - q;
        let d = g.norm();
        if r < MADE_ON_SKIN || !inside && d >= self.soon() {
            return None;
        }
        let dir = if d < 1e-7 { n } else if inside { -g / d } else { g / d };
        if self.k.worn && dir.dot(cloth_n) < 0.0 {
            return None;
        }
        Some(Contact { kind: Kind::Plane, n: count, v, w, r, dir, off: q.dot(dir), fade: 1.0 })
    }

    /// For the closest pair of a skin tip or ridge `q` and cloth `p`: is `p` under the skin? That only counts when it
    /// really is, and `q` is about the nearest way out: further off, a curved skin always looks like an inside. `None`:
    /// this pair says nothing.
    fn under(&self, body: &Body, p: V3, (q, n): (V3, V3), cloth_n: V3) -> Option<bool> {
        let d = (p - q).norm();
        if d >= self.soon() && (q - p).dot(cloth_n) <= 0.0 {
            return Some(false);
        }
        let depth = body.height(p, d * 1.001 + 1e-6).map_or(0.0, |h| -h);
        if depth <= 0.0 {
            return Some(false);
        }
        (n.dot(cloth_n) > 0.3 && d <= 1.5 * depth + self.k.body).then_some(true)
    }
}

impl Detector {
    pub fn new(c: &Cloth, x: &[V3]) -> Detector {
        let m = &c.mesh;
        let (tris, edges) = (m.tris.len() as u32, m.edges.len() as u32);
        let at = |v: u32| c.layer[v as usize] as usize;
        let used = |v: u32| !m.v_tris.get(v as usize).is_empty();
        let tree = |ids: Vec<u32>, of: &dyn Fn(&[V3], usize) -> (V3, V3)| {
            let made = |i: usize| of(&c.rest, ids[i] as usize);
            (Bvh::build(ids.len(), |i| of(x, ids[i] as usize)).with_made(made), ids)
        };
        let points_of = |l: usize| -> Vec<u32> { (0..m.n as u32).filter(|&v| at(v) == l && used(v)).collect() };
        let edges_of = |l: usize| -> Vec<u32> { (0..edges).filter(|&e| at(m.edges[e as usize][0]) == l).collect() };
        let layers = 0..c.layers;
        Detector {
            tris: layers.clone().map(|l| tree((0..tris).filter(|&t| at(m.tris[t as usize][0]) == l).collect(), &|x, t| tri_box(m, x, t))).collect(),
            edges: layers.clone().map(|l| tree(edges_of(l), &|x, e| edge_box(m, x, e))).collect(),
            point_groups: layers.clone().map(|l| Groups::new(&points_of(l), |v| (c.rest[v as usize], c.rest[v as usize]))).collect(),
            edge_groups: layers.map(|l| Groups::new(&edges_of(l), |e| edge_box(m, &c.rest, e as usize))).collect(),
            known: Known::default(),
            turn: 0,
        }
    }

    pub fn detect(&mut self, c: &Cloth, x: &[V3], body: Option<&Body>, k: &Radii) -> Detected {
        let m = &c.mesh;
        assert!(k.rq >= k.r.max(k.between) && k.gamma_p > 0.0 && k.gamma_p < 0.5 && k.parts > 0);
        self.tris.par_iter_mut().chain(&mut self.edges).enumerate().for_each(|(i, (b, ids))| {
            if i < c.layers { b.refit(|i| tri_box(m, x, ids[i] as usize)) } else { b.refit(|i| edge_box(m, x, ids[i] as usize)) }
        });
        let (tri_n, vert_n) = normals(m, x, Some(&c.flip));
        let now = Now { c, m, x, k, tri_n, vert_n };

        // The first time everybody looks.
        let known = &mut self.known;
        let fresh = known.vf.len() != m.n;
        if fresh {
            *known = Known {
                over: vec![None; m.n * c.layers], ridge: vec![None; m.edges.len()], vf: vec![(k.rq, Vec::new(), Vec::new()); m.n],
                ee: vec![(k.rq, Vec::new()); m.edges.len()], skin: vec![None; m.n], tip: Vec::new(), skin_ridge: vec![None; m.edges.len()],
            };
        }
        let turn = if fresh { (0, 1) } else { (self.turn % k.parts as usize, k.parts as usize) };
        self.turn += 1;

        let mut contacts = Vec::new();
        if let Some(body) = body {
            self.skin(&now, body, turn, &mut contacts);
        }
        let mut tangled = vec![0u32; m.n];
        if c.layers > 1 {
            self.layers(&now, body, turn, &mut contacts, &mut tangled);
        }
        self.points(&now, turn, &tangled);
        self.edges(&now, turn, &tangled);

        let known = &self.known;
        let mut tri_min = vec![k.rq; m.tris.len()];
        for (_, tris, out) in &known.vf {
            for &(t, d) in tris {
                tri_min[t as usize] = tri_min[t as usize].min(d);
            }
            contacts.extend(out.iter().filter(|c| turn.1 == 1 || !now.mixed(&tangled, &c.v[..1], &c.v[1..c.n as usize])));
        }
        let mut pairs: Vec<&(Key, Contact)> =
            known.ee.iter().flat_map(|e| &e.1).filter(|(_, c)| turn.1 == 1 || !now.mixed(&tangled, &c.v[..2], &c.v[2..])).collect();
        pairs.sort_unstable_by_key(|p| (p.0, p.1.v));
        pairs.dedup_by_key(|p| p.0);
        contacts.extend(pairs.into_iter().map(|p| p.1));

        // Equation 21.
        let bound = (0..m.n)
            .map(|v| {
                let e = m.v_edges.get(v).iter().fold(k.rq, |a, &e| a.min(known.ee[e as usize].0));
                let t = m.v_tris.get(v).iter().fold(k.rq, |a, &t| a.min(tri_min[t as usize]));
                let d = known.vf[v].0.min(e).min(t);
                // Never 0: a point must be able to leave.
                if d < ROUNDING { k.gamma_p.min(0.3) * d } else { k.gamma_p * d }
            })
            .collect();

        contacts.extend(c.stitches.iter().map(|&(v, t, w, high)| {
            let [a, b, e] = m.tris[t as usize];
            Contact {
                kind: Kind::Stitch, n: 4, v: [v, a, b, e], w: [1.0, -w[0], -w[1], -w[2]], r: high, dir: now.tri_n[t as usize], off: 0.0, fade: 1.0,
            }
        }));
        Detected { contacts, bound, tangled }
    }

    /// Which points and edges are behind another layer. Upper ones must be over a lower sheet, lower ones under an upper.
    fn layers(&mut self, now: &Now, body: Option<&Body>, turn: (usize, usize), contacts: &mut Vec<Contact>, tangled: &mut [u32]) {
        let (c, m, x, k, layers) = (now.c, now.m, now.x, now.k, now.c.layers);
        let last = self.known.over.clone();
        for (mine, groups) in self.point_groups.iter().enumerate() {
            search(groups, layers, turn, &mut self.known.over, |_, ids, near, out| {
                out.resize(ids.len() * layers, None);
                let all = around(ids.iter().map(|&v| (x[v as usize], x[v as usize])));
                for (l, tree) in self.tris.iter().enumerate().filter(|t| t.0 != mine) {
                    let start = |v: u32| first(last[v as usize * layers + l].map(|n| n.0), k.layer_depth);
                    near.clear();
                    tree.0.gather(all, ids.iter().map(|&v| start(v)).fold(0.0, f32::max), None, near, |t| tree.1[t as usize]);
                    let ok = |t: &[u32; 3]| !now.skipped(t, mine);
                    for (i, &v) in ids.iter().enumerate().filter(|v| !now.skipped(&[*v.1], l)) {
                        let (p, mut best) = (x[v as usize], None);
                        near.near((p, p), start(v), |t, r| closer(m, x, p, t as usize, &ok, r, &mut best));
                        if best.is_none() && start(v) < k.layer_depth {
                            best = nearest_tri(tree, m, x, p, k.layer_depth, ok);
                        }
                        out[i * layers + l] = best;
                    }
                }
            });
        }
        let known = &self.known;
        let outward = |v: usize| body.and_then(|b| known.skin[v].map(|n| b.at(n).1));
        let found: Vec<Contact> = known.over.par_iter().enumerate().filter_map(|(i, n)| now.behind(i / layers, (*n)?, outward(i / layers))).collect();
        for p in &found {
            tangled[p.v[0] as usize] |= 1 << c.layer[p.v[1] as usize];
        }
        contacts.extend(found);

        // Two layers can also cut through each other between their points, where a ridge of one meets a ridge of the other.
        let points = &*tangled;
        for (mine, groups) in self.edge_groups.iter().enumerate().skip(1) {
            search(groups, 1, turn, &mut self.known.ridge, |_, ids, near, out| {
                let all = around(ids.iter().map(|&e| edge_box(m, x, e as usize)));
                self.edges[..mine].iter().for_each(|(tree, of)| tree.gather(all, k.rq, None, near, |o| of[o as usize]));
                out.extend(ids.iter().map(|&e| {
                    let mut best = None;
                    let ([a, b], ev) = (now.edge(e), m.edges[e as usize]);
                    near.near(edge_box(m, x, e as usize), k.rq, |o, r| {
                        if now.mixed(points, &ev, &m.edges[o as usize]) {
                            return;
                        }
                        let [p, q] = now.edge(o);
                        cross(a, b, p, q, o, r, &mut best);
                    });
                    best
                }));
            });
        }
        let found: Vec<Contact> = self.known.ridge.par_iter().enumerate()
            .filter_map(|(e, n)| { let n = (*n)?; (!now.mixed(points, &m.edges[e], &m.edges[n.0 as usize])).then(|| now.passed(e as u32, n)).flatten() })
            .collect();
        for p in &found {
            let l = |i: usize| c.layer[p.v[i] as usize];
            p.v[..2].iter().for_each(|&v| tangled[v as usize] |= 1 << l(2));
            p.v[2..].iter().for_each(|&v| tangled[v as usize] |= 1 << l(0));
        }
        contacts.extend(found);
    }

    /// Algorithm 1.
    fn points(&mut self, now: &Now, turn: (usize, usize), tangled: &[u32]) {
        let (c, m, x, k) = (now.c, now.m, now.x, now.k);
        for (mine, groups) in self.point_groups.iter().enumerate() {
            search(groups, 1, turn, &mut self.known.vf, |g, ids, near, all| {
                let whole = around(ids.iter().map(|&v| (x[v as usize], x[v as usize])));
                for (l, (tree, of)) in self.tris.iter().enumerate() {
                    tree.gather(whole, k.rq, (l == mine).then_some((groups, g, k.apart)), near, |t| of[t as usize]);
                }
                all.extend(ids.iter().map(|&v| {
                    let p = x[v as usize];
                    let (mut min, mut tris, mut out) = (k.rq, Vec::new(), Vec::<Contact>::new());
                    near.near((p, p), k.rq, |t, _| {
                        let tv = m.tris[t as usize];
                        if now.kin(&[v], &tv) || now.mixed(tangled, &[v], &tv) {
                            return;
                        }
                        let (w, f) = { let [a, b, c] = tv.map(|w| x[w as usize]); point_triangle(p, a, b, c) };
                        let d = (p - now.face(t as usize, w)).norm();
                        if d >= k.rq {
                            return;
                        }
                        // Stitched sheets are filtered out, as the paper does (section 5.1.3).
                        if now.layer(v) == mine && now.layer(tv[0]) == mine {
                            let [a, b, e] = tv.map(|w| c.rest[w as usize]);
                            let (w, _) = point_triangle(c.rest[v as usize], a, b, e);
                            if (c.rest[v as usize] - bary([a, b, e], w)).norm() <= k.apart {
                                return;
                            }
                        }
                        min = min.min(d);
                        tris.push((t, d));
                        if d >= now.r(v, tv[0]) {
                            return;
                        }
                        let edge = |i: u8| m.tri_edges[t as usize][i as usize] as usize;
                        let (n, face) = match f {
                            TriFeat::V(i) => (2, [tv[i as usize], 0, 0]),
                            TriFeat::E(i) => (3, { let e = m.edges[edge(i)]; [e[0], e[1], 0] }),
                            TriFeat::F => (4, tv),
                        };
                        if out.iter().any(|o| o.n == n && o.v[1..] == face) {
                            return;
                        }
                        let inside = match f {
                            TriFeat::V(_) => vertex_feasible(m, x, p, face[0] as usize),
                            TriFeat::E(i) => edge_feasible(m, x, p, edge(i)),
                            TriFeat::F => true,
                        };
                        if inside {
                            out.push(Contact {
                                kind: Kind::Vf, n, v: [v, face[0], face[1], face[2]], w: [0.0; 4], r: now.r(v, tv[0]), dir: V3::ZERO, off: 0.0, fade: 1.0,
                            });
                        }
                    });
                    (min, tris, out)
                }));
            });
        }
    }

    /// Algorithm 2. A pair is kept when both closest points lie in a block of the other edge (equation 17).
    fn edges(&mut self, now: &Now, turn: (usize, usize), tangled: &[u32]) {
        let (c, m, x, k) = (now.c, now.m, now.x, now.k);
        // Nothing further than this is looked for, so it also is what the bound may count on.
        let start: Vec<f32> = self.known.ee.iter().map(|e| k.rq.min(e.0 * WIDER).max(k.r.max(k.between))).collect();
        for (mine, groups) in self.edge_groups.iter().enumerate() {
            search(groups, 1, turn, &mut self.known.ee, |g, ids, near, all| {
                let whole = around(ids.iter().map(|&e| edge_box(m, x, e as usize)));
                let most = ids.iter().map(|&e| start[e as usize]).fold(0.0, f32::max);
                for (l, (tree, of)) in self.edges.iter().enumerate() {
                    tree.gather(whole, most, (l == mine).then_some((groups, g, k.apart)), near, |o| of[o as usize]);
                }
                all.extend(ids.iter().map(|&e| {
                    let ev = m.edges[e as usize];
                    let [a, b] = now.edge(e);
                    let (mut min, mut out) = (start[e as usize], Vec::new());
                    // A pair further apart than what this edge already has may be passed over: its distance then is more
                    // than both edges' own minimum, or the other edge finds it.
                    near.near(edge_box(m, x, e as usize), min, |o, near| {
                        let ov = m.edges[o as usize];
                        if ev.contains(&ov[0]) || ev.contains(&ov[1]) || now.kin(&ev, &ov) || now.mixed(tangled, &ev, &ov) {
                            return;
                        }
                        let [p, q] = now.edge(o);
                        let (s, t, fs, ft) = segment_segment(a, b, p, q);
                        let (ce, co) = (a + (b - a) * s, p + (q - p) * t);
                        let d = (ce - co).norm();
                        if d >= k.rq {
                            return;
                        }
                        let [ra, rb, rp, rq] = [ev[0], ev[1], ov[0], ov[1]].map(|v| c.rest[v as usize]);
                        if now.layer(ov[0]) == mine {
                            let (s, t, _, _) = segment_segment(ra, rb, rp, rq);
                            if ((ra + (rb - ra) * s) - (rp + (rq - rp) * t)).norm() <= k.apart {
                                return;
                            }
                        }
                        min = min.min(d);
                        *near = near.min(min.max(k.r.max(k.between)));
                        if d >= now.r(ev[0], ov[0]) || o < e {
                            return;
                        }
                        let ok = |f: SegFeat, other: &[u32; 2], at: V3| match f {
                            SegFeat::I => true,
                            SegFeat::V(i) => vertex_feasible(m, x, at, other[i as usize] as usize),
                        };
                        if !ok(ft, &ov, ce) || !ok(fs, &ev, co) {
                            return;
                        }
                        let id = |f: SegFeat, v: &[u32; 2], e: u32| match f {
                            SegFeat::I => (1, e),
                            SegFeat::V(i) => (0, v[i as usize]),
                        };
                        let (i, j) = (id(fs, &ev, e), id(ft, &ov, o));
                        let (i, j) = (i.min(j), i.max(j));
                        let across = (b - a).cross(q - p).norm2();
                        let eps = 1e-3 * (rb - ra).norm2() * (rq - rp).norm2();
                        let y = if eps > 0.0 { (across / eps).min(1.0) } else { 1.0 };
                        out.push(((i.0, i.1, j.0, j.1), Contact {
                            kind: Kind::Ee, n: 4, v: [ev[0], ev[1], ov[0], ov[1]], w: [0.0; 4], r: now.r(ev[0], ov[0]), dir: V3::ZERO, off: 0.0, fade: y * (2.0 - y),
                        }));
                    });
                    (min, out)
                }));
            });
        }
    }

    /// Section 3.9: cloth against a solid, by penetration depth. Points and edges of both sides.
    fn skin(&mut self, now: &Now, body: &Body, turn: (usize, usize), contacts: &mut Vec<Contact>) {
        let (c, m, x, k, layers) = (now.c, now.m, now.x, now.k, now.c.layers);
        let reach = k.body_depth.max(now.soon());
        let of_skin = |t: u32| t;

        let last = self.known.skin.clone();
        for groups in &self.point_groups {
            search(groups, 1, turn, &mut self.known.skin, |_, ids, near, out| {
                let start = |v: u32| first(last[v as usize].map(|n| n.0), reach);
                let all = around(ids.iter().map(|&v| (x[v as usize], x[v as usize])));
                body.tri_bvh.gather(all, ids.iter().map(|&v| start(v)).fold(0.0, f32::max), None, near, of_skin);
                out.extend(ids.iter().map(|&v| {
                    let (p, mut best) = (x[v as usize], None);
                    near.near((p, p), start(v), |t, r| closer(&body.mesh, &body.pos, p, t as usize, &|_: &[u32; 3]| true, r, &mut best));
                    if best.is_none() && start(v) < reach { body.face(p, reach) } else { best }
                }));
            });
        }
        contacts.par_extend(self.known.skin.par_iter().enumerate().filter_map(|(v, near)| {
            let at = body.at((*near)?);
            let inside = (x[v] - at.0).dot(at.1) < 0.0;
            // Cloth deep inside that faces the other way belongs to another body part.
            if inside && (x[v] - at.0).norm() > 3.0 * k.body && at.1.dot(now.vert_n[v]) < FACING {
                return None;
            }
            now.skin_plane(x[v], at, inside, [v as u32, 0, 0, 0], [1.0, 0.0, 0.0, 0.0], 1, now.vert_n[v])
        }));

        // Tips of the skin against faces of the cloth.
        let mut turn_tips = turn;
        if self.known.tip.len() != body.mesh.n * layers {
            self.known.tip = vec![None; body.mesh.n * layers];
            turn_tips = (0, 1);
        }
        let last = self.known.tip.clone();
        search(&body.groups, layers, turn_tips, &mut self.known.tip, |_, ids, near, out| {
            out.resize(ids.len() * layers, None);
            let all = around(ids.iter().map(|&b| (body.pos[b as usize], body.pos[b as usize])));
            let ok = |t: &[u32; 3]| t.iter().all(|&v| c.body_r[v as usize] >= MADE_ON_SKIN);
            for (l, tree) in self.tris.iter().enumerate() {
                let start = |b: u32| first(last[b as usize * layers + l].map(|n| n.0.0), reach);
                near.clear();
                tree.0.gather(all, ids.iter().map(|&b| start(b)).fold(0.0, f32::max), None, near, |t| tree.1[t as usize]);
                for (i, &b) in ids.iter().enumerate() {
                    let (q, mut best) = (body.pos[b as usize], None);
                    near.near((q, q), start(b), |t, r| closer(m, x, q, t as usize, &ok, r, &mut best));
                    if best.is_none() && start(b) < reach {
                        best = nearest_tri(tree, m, x, q, reach, ok);
                    }
                    out[i * layers + l] = best.map(|n| {
                        let (_, t, w, f) = n;
                        let cloth_n = feature_normal(m, &now.tri_n, &now.vert_n, t, f);
                        let says = if on_rim(m, &c.rim, t, f) { None } else { now.under(body, now.face(t, w), (q, body.vert_n[b as usize]), cloth_n) };
                        // A pair that says nothing is still a place to start from: as far away it makes no contact.
                        (if says.is_none() { (n.0, usize::MAX, w, f) } else { n }, says.unwrap_or(false))
                    });
                }
            }
        });
        contacts.par_extend(self.known.tip.par_iter().enumerate().filter_map(|(i, near)| {
            let ((_, t, w, _), inside) = (*near).filter(|n| n.0.1 != usize::MAX)?;
            let (b, tv) = (i / layers, m.tris[t]);
            now.skin_plane(now.face(t, w), (body.pos[b], body.vert_n[b]), inside, [tv[0], tv[1], tv[2], 0], [w[0], w[1], w[2], 0.0], 3, now.tri_n[t])
        }));

        // Edges that cross while all points are on the right side.
        for groups in &self.edge_groups {
            search(groups, 1, turn, &mut self.known.skin_ridge, |_, ids, near, out| {
                body.edge_bvh.gather(around(ids.iter().map(|&e| edge_box(m, x, e as usize))), now.soon(), None, near, of_skin);
                out.extend(ids.iter().map(|&e| {
                    let [a, b] = now.edge(e);
                    let mut best = None;
                    near.near(edge_box(m, x, e as usize), now.soon(), |o, r| {
                        let [p, q] = body.mesh.edges[o as usize].map(|v| body.pos[v as usize]);
                        cross(a, b, p, q, o, r, &mut best);
                    });
                    let near = best?;
                    let (p, at) = on_ridge(now, body, e, near);
                    now.under(body, p, at, edge_normal(m, &now.tri_n, e as usize)).map(|inside| (near, inside))
                }));
            });
        }
        contacts.par_extend(self.known.skin_ridge.par_iter().enumerate().filter_map(|(e, near)| {
            let (near, inside) = (*near)?;
            let ((p, at), ev, s) = (on_ridge(now, body, e as u32, near), m.edges[e], near.1);
            now.skin_plane(p, at, inside, [ev[0], ev[1], 0, 0], [1.0 - s, s, 0.0, 0.0], 2, edge_normal(m, &now.tri_n, e))
        }));
    }
}

/// Keeps the edge `o` = pq when it is closer to ab than `r`, and closest between its ends.
fn cross(a: V3, b: V3, p: V3, q: V3, o: u32, r: &mut f32, best: &mut Option<Cross>) {
    let (s, t, fs, ft) = segment_segment(a, b, p, q);
    if (fs, ft) != (SegFeat::I, SegFeat::I) {
        return;
    }
    let d = ((a + (b - a) * s) - (p + (q - p) * t)).norm();
    if d < *r {
        *r = d;
        *best = Some((o, s, t));
    }
}

/// The place on cloth edge `e`, and the one on the skin edge with the way out there.
fn on_ridge(now: &Now, body: &Body, e: u32, (o, s, t): Cross) -> (V3, (V3, V3)) {
    let ([a, b], [p, q]) = (now.edge(e), body.mesh.edges[o as usize].map(|v| body.pos[v as usize]));
    (a + (b - a) * s, (p + (q - p) * t, edge_normal(&body.mesh, &body.tri_n, o as usize)))
}
