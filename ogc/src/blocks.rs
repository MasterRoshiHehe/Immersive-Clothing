//! The offset blocks of the paper (section 3.2, 3.5): which face of a mesh a point is in contact with.
use crate::math::V3;
use crate::mesh::Mesh;

/// Equation 8 (and 15, the same test on the edge-only manifold): `x` lies in the block of vertex `v`.
pub fn vertex_feasible(m: &Mesh, pos: &[V3], x: V3, v: usize) -> bool {
    let xv = pos[v];
    m.v_nbr.get(v).iter().all(|&w| (x - xv).dot(xv - pos[w as usize]) >= 0.0)
}

/// Equation 9: `x` lies in the block of edge `e`.
pub fn edge_feasible(m: &Mesh, pos: &[V3], x: V3, e: usize) -> bool {
    let [a, b] = m.edges[e].map(|v| pos[v as usize]);
    let d = b - a;
    if (x - a).dot(d) <= 0.0 || (x - b).dot(-d) <= 0.0 {
        return false;
    }
    let len2 = d.norm2().max(1e-30);
    m.e_opp.get(e).iter().all(|&o| {
        let xo = pos[o as usize];
        let foot = a + d * ((xo - a).dot(d) / len2);
        (x - foot).dot(foot - xo) >= 0.0
    })
}
