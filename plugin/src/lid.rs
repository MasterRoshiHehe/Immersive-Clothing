//! Short loose tops as the game has them are closed on the inside: from the hem a lid of faces runs to one point deep in her
//! body, so that nobody looks up into them. From below that is a white sheet under the breasts. It is not drawn: what is seen
//! there then is her skin. Only the front and the sides, as cloth has no inside, and one would look out through her back.
//! Points stay as they are, and so does all that is reckoned with them: whoever reads these faces here gets the game's own.
use std::collections::HashMap;
use std::sync::Mutex;

use ogc::contact::Body;
use ogc::math::V3;

use crate::fit;
use crate::trial::with;
use crate::wear::{Shape, Worn};

/// This deep in her body is no cloth that lies on her.
const DEEP: f32 = 0.015;
const FAR: f32 = 0.150;
/// This far round to her back it is left out (radians).
const ROUND: f32 = 1.66;

/// A word of a list of meshlets: where it is, as it was, and as it is with the face left out.
pub type Words = Vec<(usize, u32, u32)>;

static OURS: Mutex<Option<HashMap<usize, Words>>> = Mutex::new(None);

/// The list at `at` as the game made it.
pub fn as_made(at: usize, b: Vec<u8>) -> Vec<u8> {
    match OURS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|o| o.get(&at)) {
        Some(words) => with(b.clone(), words, false).unwrap_or(b),
        None => b,
    }
}

/// How high the hem of a top is that has such a lid. `None`: it is none of those.
fn hem(s: &Shape) -> Option<f32> {
    if s.trunk || s.across != Some(true) { return None }
    fit::lid(&s.made.iter().map(|p| [p.x, p.y, p.z]).collect::<Vec<_>>(), &s.tris)
}

/// Which of these faces are the lid.
fn lid(hem: f32, made: &[V3], tris: &[[u32; 3]], her: &Body) -> Vec<bool> {
    let there = hem - fit::LID[0]..hem + fit::LID[1];
    let deep: Vec<bool> = made.iter().map(|p| there.contains(&p.z) && her.nearest(*p, FAR).is_some_and(|(q, n, _)| (*p - q).dot(n) < -DEEP)).collect();
    tris.iter().map(|t| {
        let rim = t.iter().filter(|v| !deep[**v as usize]).fold(V3::ZERO, |a, v| a + made[*v as usize]);
        t.iter().any(|v| deep[*v as usize]) && t.iter().all(|v| there.contains(&made[*v as usize].z)) && rim.x.abs().atan2(-rim.y) < ROUND
    }).collect()
}

/// The lid of `s` in one of its meshes, `None` where it has none.
pub fn of(s: &Shape, trunk: &Shape) -> Option<impl Fn(&[V3], &[[u32; 3]]) -> Vec<bool> + use<>> {
    let (hem, her) = (hem(s)?, Body::new(trunk.made.len(), &trunk.tris, &trunk.made));
    Some(move |made: &[V3], tris: &[[u32; 3]]| lid(hem, made, tris, &her))
}

/// The words of a list to change so that these faces are not drawn: all three corners on one point.
pub(crate) fn words(b: &[u8], out: &[bool]) -> Option<Words> {
    let list = 12 + 16 * usize::from(u16::from_le_bytes([*b.first()?, *b.get(1)?]));
    out.iter().enumerate().filter(|o| *o.1).map(|(i, _)| {
        let at = list + 4 * i;
        let was = u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?);
        let v = was & 127;
        Some((at, was, was & !0x1F_FFFF | v | v << 7 | v << 14))
    }).collect()
}

/// Of all that is worn, at every distance.
pub fn all(worn: &Worn) -> Vec<(crate::garment::Geometry, Words)> {
    let Some(trunk) = worn.skin.iter().find(|s| s.trunk) else { return Vec::new() };
    worn.skin.iter().chain(&worn.cloth).filter_map(|s| Some((s, of(s, trunk)?))).flat_map(|(s, lid)| {
        s.parts.iter().zip(&s.places).filter_map(|(p, made)| {
            let b = as_made(p.at.meshlets, crate::mem::bytes(p.at.meshlets, p.at.meshlets_len)?);
            let w = words(&b, &lid(made, &crate::wear::faces(&b, made.len())?))?;
            (!w.is_empty()).then(|| (p.at.clone(), w))
        }).collect::<Vec<_>>()
    }).collect()
}

#[cfg(windows)]
pub use live::Lids;

#[cfg(windows)]
mod live {
    use super::*;
    use crate::garment::Geometry;
    use crate::renderer::Renderer;
    use crate::trial::set;

    /// The lids that are left out. Dropped, they are there again.
    pub struct Lids(Vec<(Geometry, Words)>, Renderer);

    impl Lids {
        pub fn new(all: Vec<(Geometry, Words)>, renderer: Renderer) -> Lids {
            let l = Lids(all, renderer);
            {
                let mut ours = OURS.lock().unwrap_or_else(|e| e.into_inner());
                l.0.iter().for_each(|(g, w)| { ours.get_or_insert_default().insert(g.meshlets, w.clone()); });
            }
            l.show();
            l
        }

        /// How many are left out now.
        pub fn show(&self) -> usize {
            self.0.iter().filter(|m| set(m, true, self.1) == Some(true)).count()
        }

        pub fn count(&self) -> (usize, usize) {
            (self.0.len(), self.0.iter().map(|m| m.1.len()).sum())
        }
    }

    impl Drop for Lids {
        fn drop(&mut self) {
            for m in &self.0 {
                // Where it cannot be written it stays known what the game had there.
                if set(m, false, self.1) != Some(false) && let Some(o) = OURS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() { o.remove(&m.0.meshlets); }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_reads_a_list_without_its_lid_gets_the_games_own() {
        let t = |g: u32, a: u32, b: u32, c: u32| g << 21 | a | b << 7 | c << 14;
        let b: Vec<u8> = [1u16, 0].iter().flat_map(|v| v.to_le_bytes()).chain([0u8; 24]).chain([t(3, 0, 1, 2), t(3, 1, 3, 2)].iter().flat_map(|v| v.to_le_bytes())).collect();
        let w = words(&b, &[false, true]).unwrap();
        assert_eq!(w, [(32, t(3, 1, 3, 2), t(3, 1, 1, 1))]);
        let ours = with(b.clone(), &w, true).unwrap();
        assert_ne!(ours, b);
        *OURS.lock().unwrap() = Some(HashMap::from([(77, w)]));
        assert_eq!(as_made(77, ours.clone()), b);
        assert_eq!(as_made(78, ours.clone()), ours);
        // Something else has come to lie there.
        let mut other = ours.clone();
        other[32] = 99;
        assert_eq!(as_made(77, other.clone()), other);
        assert!(words(&b[..30], &[true, true]).is_none());
    }
}
