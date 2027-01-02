//! Her skin as it is drawn: the near mesh of her upper body read back from memory, with what vi_body made of it. The skin
//! worked with here is coarser and was found to lie a good way off it (user 2027-01-02: a strap laid by that one hung 1 to
//! 2 cm over her breasts), so a strap is laid by this one.
use std::sync::Mutex;
use std::time::{Duration, Instant};

use ogc::contact::Body;
use ogc::math::V3;

use crate::bones::Aff;
use crate::wear::Part;

/// So often her skin is read again.
const READ: Duration = Duration::from_millis(100);
/// So much of the way onto her skin a strap goes (user 2027-01-02: hung as lifted it was too high, laid on her too low, "just
/// do a mix of them").
const MIX: f32 = 0.5;
/// And this much nearer her than that, never past her skin (user 2027-01-02: "just under 1 cm lower, it's almost there").
const LOWER: f32 = 0.006;
/// A strap this far off her or this far under her skin is laid on it again, and else left: vi_body gives way 2 mm under a
/// strap that lies on her, and following that would take it deeper without end.
const OFF: f32 = 0.003;
const UNDER: f32 = 0.008;
/// How far a strap point is looked for from her, and the furthest it is taken toward her and away.
const REACH: f32 = 0.06;
const MOST: (f32, f32) = (-0.02, 0.045);

/// One mesh, and which of its points are on her chest (`place` in the lists of [`Skin`]).
struct Mesh { part: Part, chest: Vec<(usize, usize)> }

#[derive(Default)]
struct Skin {
    meshes: Vec<Mesh>,
    tris: Vec<[u32; 3]>,
    /// By chest point: where it was as made when last read, and the bones it hangs on.
    made: Vec<V3>,
    hang: Vec<[(u16, f32); 8]>,
    read: Option<Instant>,
    /// By point of the suit: how far its strap is taken toward her.
    held: Vec<f32>,
}

static SKIN: Mutex<Skin> = Mutex::new(Skin { meshes: Vec::new(), tris: Vec::new(), made: Vec::new(), hang: Vec::new(), read: None, held: Vec::new() });

fn chest(p: V3) -> bool {
    p.x.abs() < 0.19 && p.y < 0.02 && p.z > 0.25 && p.z < 0.48
}

/// Takes note of the meshes to read. `names`: the bones of the rig, more are added where needed.
pub fn of(worn: &crate::wear::Worn, names: &mut Vec<u32>) {
    let mut skin = Skin::default();
    for s in worn.skin.iter().filter(|s| !s.moves()) {
        let Some(near) = &s.near else { continue };
        let mut place = vec![u32::MAX; near.made.len()];
        let mut from = 0;
        for part in &s.parts[near.parts.clone()] {
            let mut mesh = Mesh { part: part.clone(), chest: Vec::new() };
            let count = part.own.len();
            for (i, &p) in near.made.iter().enumerate().skip(from).take(count).filter(|p| chest(*p.1)) {
                place[i] = skin.made.len() as u32;
                mesh.chest.push((i - from, skin.made.len()));
                skin.made.push(p);
                skin.hang.push(near.hang[i].map(|(b, w)| {
                    let Some(&name) = near.names.get(b as usize).filter(|_| w > 0.0) else { return (0, 0.0) };
                    let k = names.iter().position(|n| *n == name).unwrap_or_else(|| { names.push(name); names.len() - 1 });
                    (k as u16, w)
                }));
            }
            from += count;
            if !mesh.chest.is_empty() { skin.meshes.push(mesh) }
        }
        skin.tris.extend(near.tris.iter().filter_map(|t| { let t = t.map(|v| place[v as usize]); (!t.contains(&u32::MAX)).then_some(t) }));
    }
    if let Ok(mut s) = SKIN.lock() { *s = skin }
}

fn read(skin: &mut Skin) {
    for m in &skin.meshes {
        let Some(now) = m.part.made_now() else { continue };
        for &(i, place) in &m.chest {
            if let Some(p) = now.get(i) { skin.made[place] = *p }
        }
    }
}

/// Where the strap meets the cup, and the corner of that, stay this far over her: vi_body gives way only under the strap
/// itself, and she must not show through there.
fn over(made: V3) -> f32 {
    let t = ((made.z - 0.31) / 0.02).clamp(0.0, 1.0);
    crate::atop::OVER * (1.0 - t * t * (3.0 - 2.0 * t))
}

/// Of a strap `off` her, how far it goes toward her.
fn lowered(off: f32) -> f32 {
    (off * MIX + LOWER).min(off.max(off * MIX))
}

/// How far a point is to be from her skin's surface: `held` kept unless the strap would be [`OFF`] her or [`UNDER`] it.
fn settle(off: f32, held: f32) -> f32 {
    if off - held > OFF || off - held < -UNDER { off.clamp(MOST.0, MOST.1) } else { held }
}

/// The way each point of `points` is to go so that the straps lie on her drawn skin. `m`: the bones of the rig as they are
/// posed now. `x`: the suit, posed.
pub fn lay(made: &[V3], points: &[usize], x: &[V3], m: &[Aff]) -> Vec<V3> {
    let mut by = vec![V3::ZERO; x.len()];
    let Ok(mut skin) = SKIN.lock() else { return by };
    let now = Instant::now();
    if skin.read.is_none_or(|t| now.duration_since(t) >= READ) {
        skin.read = Some(now);
        read(&mut skin);
    }
    if skin.tris.is_empty() { return by }
    let at: Vec<V3> = crate::scene::bend(m, &skin.hang).iter().zip(&skin.made).map(|(a, p)| a.point(*p)).collect();
    let body = Body::new(at.len(), &skin.tris, &at);
    skin.held.resize(x.len(), 0.0);
    for &v in points {
        let w = crate::atop::strap(made[v]);
        if w <= 0.0 { continue }
        let Some((on, up, _)) = body.nearest(x[v], REACH) else { continue };
        let off = (x[v] - on).dot(up) - over(made[v]);
        skin.held[v] = settle(off, skin.held[v]);
        by[v] = up * -(lowered(skin.held[v]) * w);
    }
    by
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_strap_goes_halfway_and_6_mm_more_but_not_past_her() {
        assert!((super::lowered(0.018) - 0.015).abs() < 1e-6);
        assert_eq!(super::lowered(0.01), 0.01);
        assert_eq!(super::lowered(-0.004), -0.002);
    }

    #[test]
    fn a_strap_is_laid_once_and_does_not_follow_what_gives_under_it() {
        let held = super::settle(0.02, 0.0);
        assert_eq!(held, 0.02);
        // Her skin gave way 2 mm under it: it stays.
        assert_eq!(super::settle(0.022, held), held);
        // She bounced away from it, or into it.
        assert_eq!(super::settle(0.03, held), 0.03);
        assert_eq!(super::settle(0.01, held), 0.01);
    }
}
