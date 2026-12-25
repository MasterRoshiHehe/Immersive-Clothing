//! Triangle mesh topology. Edges may have any number of faces (game garments are not always manifold).
use std::collections::HashMap;

/// Compressed lists: items of `i` are `items[start[i]..start[i + 1]]`.
#[derive(Clone, Debug, Default)]
pub struct Csr<T> {
    pub start: Vec<u32>,
    pub items: Vec<T>,
}

impl<T: Copy + Default> Csr<T> {
    pub fn build(n: usize, pairs: impl Iterator<Item = (u32, T)> + Clone) -> Csr<T> {
        let mut start = vec![0u32; n + 1];
        for (i, _) in pairs.clone() {
            start[i as usize + 1] += 1;
        }
        for i in 0..n {
            start[i + 1] += start[i];
        }
        let mut at = start.clone();
        let mut items = vec![T::default(); start[n] as usize];
        for (i, v) in pairs {
            items[at[i as usize] as usize] = v;
            at[i as usize] += 1;
        }
        Csr { start, items }
    }
    #[inline]
    pub fn get(&self, i: usize) -> &[T] {
        &self.items[self.start[i] as usize..self.start[i + 1] as usize]
    }
}

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub n: usize,
    pub tris: Vec<[u32; 3]>,
    pub edges: Vec<[u32; 2]>,
    /// Edge ids of each triangle: 01, 12, 20.
    pub tri_edges: Vec<[u32; 3]>,
    pub v_nbr: Csr<u32>,
    pub v_tris: Csr<u32>,
    pub v_edges: Csr<u32>,
    /// Vertices opposite to an edge, one per face at the edge.
    pub e_opp: Csr<u32>,
    pub e_tris: Csr<u32>,
}

impl Mesh {
    /// Triangles that name a vertex twice are dropped.
    pub fn new(n: usize, tris: &[[u32; 3]]) -> Mesh {
        let tris: Vec<[u32; 3]> =
            tris.iter().copied().filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0]).collect();
        assert!(tris.iter().flatten().all(|&v| (v as usize) < n), "triangle index out of range");
        let mut ids: HashMap<(u32, u32), u32> = HashMap::new();
        let mut edges = Vec::new();
        let mut tri_edges = Vec::with_capacity(tris.len());
        for t in &tris {
            let mut te = [0; 3];
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                te[k] = *ids.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    edges.push([a.min(b), a.max(b)]);
                    edges.len() as u32 - 1
                });
            }
            tri_edges.push(te);
        }
        let ends = edges.iter().enumerate().flat_map(|(i, e)| [(e[0], i as u32), (e[1], i as u32)]);
        let v_edges = Csr::build(n, ends);
        let v_nbr = Csr::build(n, edges.iter().flat_map(|e| [(e[0], e[1]), (e[1], e[0])]));
        let v_tris = Csr::build(n, tris.iter().enumerate().flat_map(|(i, t)| t.map(|v| (v, i as u32))));
        let sides = || tri_edges.iter().zip(&tris).enumerate();
        let e_opp = Csr::build(edges.len(), sides().flat_map(|(_, (te, t))| [(te[0], t[2]), (te[1], t[0]), (te[2], t[1])]));
        let e_tris = Csr::build(edges.len(), sides().flat_map(|(i, (te, _))| te.map(|e| (e, i as u32))));
        Mesh { n, tris, edges, tri_edges, v_nbr, v_tris, v_edges, e_opp, e_tris }
    }

    /// Greedy vertex colouring: no two vertices of one triangle or one hinge share a colour.
    pub fn colors(&self) -> Vec<Vec<u32>> {
        let mut color = vec![u32::MAX; self.n];
        let mut out: Vec<Vec<u32>> = Vec::new();
        let mut used = Vec::new();
        for v in 0..self.n {
            used.clear();
            used.resize(out.len(), false);
            let mut mark = |w: u32| {
                if color[w as usize] != u32::MAX {
                    used[color[w as usize] as usize] = true;
                }
            };
            self.v_nbr.get(v).iter().for_each(|&w| mark(w));
            for &t in self.v_tris.get(v) {
                for (k, &e) in self.tri_edges[t as usize].iter().enumerate() {
                    // the edge across from v: its other side is v's hinge partner
                    if self.tris[t as usize][(k + 2) % 3] == v as u32 {
                        self.e_opp.get(e as usize).iter().filter(|&&w| w != v as u32).for_each(|&w| mark(w));
                    }
                }
            }
            let c = used.iter().position(|u| !u).unwrap_or(out.len());
            if c == out.len() {
                out.push(Vec::new());
            }
            out[c].push(v as u32);
            color[v] = c as u32;
        }
        out
    }
}
