//! Bounding box tree over primitives: built once, refitted when the points move.
use std::arch::x86_64::*;

use crate::math::{V3, v3};

const LEAF: usize = 4;
/// Primitives that search together.
const GROUP: usize = 8;

/// Four numbers at once. Every x86-64 processor has what this uses.
#[derive(Clone, Copy, Debug)]
struct Four(__m128);

impl Four {
    fn of(p: V3) -> Four {
        Four(unsafe { _mm_set_ps(0.0, p.z, p.y, p.x) })
    }

    fn v3(self) -> V3 {
        let mut v = [0.0f32; 4];
        unsafe { _mm_storeu_ps(v.as_mut_ptr(), self.0) };
        v3(v[0], v[1], v[2])
    }

    fn min(self, b: Four) -> Four {
        Four(unsafe { _mm_min_ps(self.0, b.0) })
    }

    fn max(self, b: Four) -> Four {
        Four(unsafe { _mm_max_ps(self.0, b.0) })
    }

    #[inline(always)]
    fn norm2(self) -> f32 {
        unsafe {
            let s = _mm_mul_ps(self.0, self.0);
            let t = _mm_add_ps(s, _mm_movehl_ps(s, s));
            _mm_cvtss_f32(_mm_add_ss(t, _mm_shuffle_ps::<1>(s, s)))
        }
    }
}

/// The fourth numbers are always 0.
#[derive(Clone, Copy, Debug)]
struct Box3 {
    lo: Four,
    hi: Four,
}

impl Box3 {
    const NONE: Box3 = Box3 { lo: Four(unsafe { std::mem::zeroed() }), hi: Four(unsafe { std::mem::zeroed() }) };

    fn of(b: (V3, V3)) -> Box3 {
        Box3 { lo: Four::of(b.0), hi: Four::of(b.1) }
    }

    fn with(self, b: Box3) -> Box3 {
        Box3 { lo: self.lo.min(b.lo), hi: self.hi.max(b.hi) }
    }

    /// Squared distance between two boxes.
    #[inline(always)]
    fn far(&self, b: &Box3) -> f32 {
        unsafe {
            let gap = _mm_max_ps(_mm_sub_ps(self.lo.0, b.hi.0), _mm_sub_ps(b.lo.0, self.hi.0));
            Four(_mm_max_ps(gap, _mm_setzero_ps())).norm2()
        }
    }

    /// Squared distance from a point to the furthest corner.
    #[inline(always)]
    fn furthest(&self, p: Four) -> f32 {
        unsafe { Four(_mm_max_ps(_mm_sub_ps(p.0, self.lo.0), _mm_sub_ps(self.hi.0, p.0))).norm2() }
    }
}

#[derive(Clone, Copy, Debug)]
struct Node {
    b: Box3,
    /// Leaf: first primitive in `order`; else: index of the right child (the left one follows the node).
    at: u32,
    count: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Bvh {
    nodes: Vec<Node>,
    order: Vec<u32>,
    /// Box of every primitive, in `order`.
    boxes: Vec<Box3>,
    /// The boxes of nodes and primitives in the shape as made, where that is known.
    made: Vec<Box3>,
    boxes_made: Vec<Box3>,
}

/// Leaves out whatever was made within `apart` of `at`.
#[derive(Clone, Copy)]
pub struct Kin {
    pub at: V3,
    pub apart: f32,
}

impl Bvh {
    pub fn build(n: usize, bounds: impl Fn(usize) -> (V3, V3)) -> Bvh {
        Bvh::with_leaf(n, LEAF, bounds)
    }

    fn with_leaf(n: usize, leaf: usize, bounds: impl Fn(usize) -> (V3, V3)) -> Bvh {
        let mut b = Bvh { order: (0..n as u32).collect(), boxes: vec![Box3::NONE; n], ..Default::default() };
        if n > 0 {
            let mid: Vec<V3> = (0..n).map(|i| { let (l, h) = bounds(i); (l + h) * 0.5 }).collect();
            b.split(0, n, leaf, &mid);
            b.refit(bounds);
        }
        b
    }

    /// Remembers the boxes of the shape as made, for `Kin`.
    pub fn with_made(mut self, bounds: impl Fn(usize) -> (V3, V3)) -> Bvh {
        let now = self.clone();
        self.refit(bounds);
        Bvh { made: self.nodes.iter().map(|n| n.b).collect(), boxes_made: self.boxes, ..now }
    }

    fn split(&mut self, from: usize, to: usize, leaf: usize, mid: &[V3]) {
        let at = self.nodes.len();
        self.nodes.push(Node { b: Box3::NONE, at: from as u32, count: (to - from) as u32 });
        if to - from <= leaf {
            return;
        }
        let (mut lo, mut hi) = (v3(f32::MAX, f32::MAX, f32::MAX), v3(f32::MIN, f32::MIN, f32::MIN));
        for &i in &self.order[from..to] {
            lo = lo.min(mid[i as usize]);
            hi = hi.max(mid[i as usize]);
        }
        let s = hi - lo;
        let axis = if s.x >= s.y && s.x >= s.z { 0 } else if s.y >= s.z { 1 } else { 2 };
        let half = (from + to) / 2;
        self.order[from..to].select_nth_unstable_by(half - from, |a, b| {
            mid[*a as usize].get(axis).total_cmp(&mid[*b as usize].get(axis))
        });
        self.split(from, half, leaf, mid);
        let right = self.nodes.len() as u32;
        self.split(half, to, leaf, mid);
        self.nodes[at] = Node { at: right, count: 0, ..self.nodes[at] };
    }

    pub fn refit(&mut self, bounds: impl Fn(usize) -> (V3, V3)) {
        for (b, &p) in self.boxes.iter_mut().zip(&self.order) {
            *b = Box3::of(bounds(p as usize));
        }
        for i in (0..self.nodes.len()).rev() {
            let n = self.nodes[i];
            self.nodes[i].b = if n.count > 0 {
                let b = &self.boxes[n.at as usize..(n.at + n.count) as usize];
                b[1..].iter().fold(b[0], |a, b| a.with(*b))
            } else {
                self.nodes[i + 1].b.with(self.nodes[n.at as usize].b)
            };
        }
    }

    /// The box of everything.
    pub fn whole(&self) -> Option<(V3, V3)> {
        self.nodes.first().map(|n| (n.b.lo.v3(), n.b.hi.v3()))
    }

    /// Every primitive whose box is within `r` of `c`.
    pub fn sphere(&self, c: V3, r: f32, not: Option<Kin>, mut f: impl FnMut(u32)) {
        self.closest_to_box(c, c, r, not, |p, _| f(p))
    }

    /// Looks for something closest: `f` is given a primitive and the radius that still matters, and may shrink it.
    pub fn closest(&self, c: V3, r: f32, f: impl FnMut(u32, &mut f32)) {
        self.closest_to_box(c, c, r, None, f)
    }

    /// The same for a box: primitives whose box is within the remaining radius of it.
    pub fn closest_to_box(&self, lo: V3, hi: V3, mut r: f32, not: Option<Kin>, mut f: impl FnMut(u32, &mut f32)) {
        if self.nodes.is_empty() {
            return;
        }
        let q = Box3::of((lo, hi));
        // Without kin nothing is nearer than -1.
        let (kin, apart) = not.map_or((q.lo, -1.0), |k| (Four::of(k.at), k.apart * k.apart));
        let left_out = |made: &[Box3], i: usize| apart >= 0.0 && made[i].furthest(kin) <= apart;
        let mut stack = [(0u32, 0.0f32); 64];
        stack[0] = (0, q.far(&self.nodes[0].b));
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let (i, d) = stack[top];
            if d > r * r || left_out(&self.made, i as usize) {
                continue;
            }
            let n = &self.nodes[i as usize];
            if n.count > 0 {
                for i in n.at as usize..(n.at + n.count) as usize {
                    if q.far(&self.boxes[i]) <= r * r && !left_out(&self.boxes_made, i) {
                        f(self.order[i], &mut r);
                    }
                }
                continue;
            }
            let (a, b) = ((i + 1, q.far(&self.nodes[i as usize + 1].b)), (n.at, q.far(&self.nodes[n.at as usize].b)));
            let (near, away) = if a.1 <= b.1 { (a, b) } else { (b, a) };
            let r2 = r * r;
            if away.1 <= r2 {
                stack[top] = away;
                top += 1;
            }
            if near.1 <= r2 {
                stack[top] = near;
                top += 1;
            }
        }
    }

    /// Every primitive whose box meets this one.
    pub fn boxed(&self, lo: V3, hi: V3, mut f: impl FnMut(u32)) {
        self.closest_to_box(lo, hi, 0.0, None, |p, _| f(p))
    }
}

/// Neighbouring primitives that search the trees together: most of the way through a tree is the same for all of them.
#[derive(Clone, Debug, Default)]
pub struct Groups {
    ids: Vec<u32>,
    start: Vec<u32>,
    made: Vec<Box3>,
}

impl Groups {
    /// `ids`: the primitives, `made`: their boxes in the shape as made.
    pub fn new(ids: &[u32], made: impl Fn(u32) -> (V3, V3)) -> Groups {
        let b = Bvh::with_leaf(ids.len(), GROUP, |i| made(ids[i]));
        let leaves: Vec<&Node> = b.nodes.iter().filter(|n| n.count > 0).collect();
        Groups {
            ids: b.order.iter().map(|&i| ids[i as usize]).collect(),
            start: leaves.iter().map(|n| n.at).chain([ids.len() as u32]).collect(),
            made: leaves.iter().map(|n| n.b).collect(),
        }
    }

    pub fn len(&self) -> usize {
        self.made.len()
    }

    pub fn is_empty(&self) -> bool {
        self.made.is_empty()
    }

    pub fn get(&self, g: usize) -> &[u32] {
        &self.ids[self.start[g] as usize..self.start[g + 1] as usize]
    }
}

/// What a group found: primitives and their boxes, one array for each number, so that all are measured at once.
#[derive(Default)]
pub struct Found {
    lo: [Vec<f32>; 3],
    hi: [Vec<f32>; 3],
    id: Vec<u32>,
    far: Vec<f32>,
}

impl Found {
    pub fn clear(&mut self) {
        self.lo.iter_mut().chain(&mut self.hi).for_each(Vec::clear);
        self.id.clear();
    }

    fn push(&mut self, b: &Box3, id: u32) {
        let (lo, hi) = (b.lo.v3(), b.hi.v3());
        for (k, (l, h)) in [(lo.x, hi.x), (lo.y, hi.y), (lo.z, hi.z)].into_iter().enumerate() {
            self.lo[k].push(l);
            self.hi[k].push(h);
        }
        self.id.push(id);
    }

    /// Those whose box is within `r` of this box, the closest one first. `f` may shrink the radius.
    pub fn near(&mut self, (lo, hi): (V3, V3), mut r: f32, mut f: impl FnMut(u32, &mut f32)) {
        let n = self.id.len();
        if n == 0 {
            return;
        }
        self.far.resize(n, 0.0);
        let (l, h) = ([&self.lo[0][..n], &self.lo[1][..n], &self.lo[2][..n]], [&self.hi[0][..n], &self.hi[1][..n], &self.hi[2][..n]]);
        let far = &mut self.far[..n];
        let most = |a: f32, b: f32| if a > b { a } else { b };
        for i in 0..n {
            let x = most(most(l[0][i] - hi.x, lo.x - h[0][i]), 0.0);
            let y = most(most(l[1][i] - hi.y, lo.y - h[1][i]), 0.0);
            let z = most(most(l[2][i] - hi.z, lo.z - h[2][i]), 0.0);
            far[i] = x * x + y * y + z * z;
        }
        let first = (0..n).min_by(|&a, &b| far[a].total_cmp(&far[b])).unwrap();
        if far[first] > r * r {
            return;
        }
        f(self.id[first], &mut r);
        for i in 0..n {
            if far[i] <= r * r && i != first {
                f(self.id[i], &mut r);
            }
        }
    }
}

impl Bvh {
    /// Adds every primitive within `r` of the box to `out`. `not`: the group as made and the distance under which nothing
    /// of its own garment counts.
    pub fn gather(&self, (lo, hi): (V3, V3), r: f32, not: Option<(&Groups, usize, f32)>, out: &mut Found, id: impl Fn(u32) -> u32) {
        if self.nodes.is_empty() {
            return;
        }
        let (q, r2) = (Box3::of((lo, hi)), r * r);
        let left_out = |made: &[Box3], i: usize| {
            not.is_some_and(|(g, k, apart)| {
                let (a, b) = (&g.made[k], &made[i]);
                unsafe { Four(_mm_max_ps(_mm_sub_ps(a.hi.0, b.lo.0), _mm_sub_ps(b.hi.0, a.lo.0))).norm2() <= apart * apart }
            })
        };
        let mut stack = [0u32; 64];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let i = stack[top] as usize;
            let n = &self.nodes[i];
            if q.far(&n.b) > r2 || left_out(&self.made, i) {
                continue;
            }
            if n.count > 0 {
                for i in n.at as usize..(n.at + n.count) as usize {
                    if q.far(&self.boxes[i]) <= r2 && !left_out(&self.boxes_made, i) {
                        out.push(&self.boxes[i], id(self.order[i]));
                    }
                }
            } else {
                stack[top] = i as u32 + 1;
                stack[top + 1] = n.at;
                top += 2;
            }
        }
    }
}
