//! A trial, only when it is asked for by hand (Scroll Lock held for two seconds): does the game draw faces that were changed in memory? For
//! ten seconds every other face over the chest is left out of what is worn there, then all are put back. Whoever plays sees
//! whether there were holes. Points stay as they are, and nothing is made larger or smaller.
use ogc::math::V3;

/// What is worn over the chest, as made.
fn chest(p: V3) -> bool {
    p.x.abs() < 0.2 && (0.05..0.42).contains(&p.z)
}

/// The words of a list of meshlets to change, by where they are in it: as they are, and as faces with all three corners on
/// one point, of which nothing is drawn. The number of the meshlet stays in them.
pub fn holes(b: &[u8], made: &[V3]) -> Option<Vec<(usize, u32, u32)>> {
    let tris = crate::wear::faces(b, made.len())?;
    let list = 12 + 16 * usize::from(u16::from_le_bytes([b[0], b[1]]));
    tris.iter().enumerate().filter(|(i, t)| i % 2 == 0 && t.iter().all(|v| chest(made[*v as usize]))).map(|(i, _)| {
        let at = list + 4 * i;
        let was = u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?);
        let v = was & 127;
        Some((at, was, was & !0x1F_FFFF | v | v << 7 | v << 14))
    }).collect()
}

/// `b` with those words, `ours` or its own. `None` when something else than one of the two is there: then it is not that list any more.
pub(crate) fn with(mut b: Vec<u8>, words: &[(usize, u32, u32)], ours: bool) -> Option<Vec<u8>> {
    for (at, was, new) in words {
        let w = b.get_mut(*at..at + 4)?;
        if ![*was, *new].contains(&u32::from_le_bytes(w.try_into().ok()?)) { return None }
        w.copy_from_slice(&if ours { *new } else { *was }.to_le_bytes());
    }
    Some(b)
}

#[cfg(windows)]
pub use live::Trial;
#[cfg(windows)]
pub(crate) use live::set;

#[cfg(windows)]
mod live {
    use super::*;
    use crate::garment::Geometry;
    use crate::log::Log;
    use crate::mem::{bytes, read, write};
    use crate::renderer::Renderer;
    use crate::{host, wear::Part};
    use std::time::{Duration, Instant};

    const LONG: Duration = Duration::from_secs(10);
    /// How long it is tried to put faces back where that fails.
    const TRY: Duration = Duration::from_secs(20);

    pub struct Trial {
        meshes: Vec<(Geometry, Vec<(usize, u32, u32)>)>,
        renderer: Renderer,
        until: Instant,
    }

    /// The list is still that of the mesh.
    fn there(g: &Geometry) -> bool {
        read::<usize>(g.at + 0x40).and_then(read::<usize>).and_then(|l| read::<usize>(l + 0x18)) == Some(g.meshlets)
    }

    /// `None`: it is gone, and nothing of ours in it. `Some(false)`: it could not be written.
    pub(crate) fn set((g, words): &(Geometry, Vec<(usize, u32, u32)>), ours: bool, renderer: Renderer) -> Option<bool> {
        let b = Some(g).filter(|g| there(g)).and_then(|g| bytes(g.meshlets, g.meshlets_len)).and_then(|b| with(b, words, ours))?;
        let (from, to) = (words[0].0, words[words.len() - 1].0 + 4);
        Some(write(g.meshlets + from, &b[from..to]) && renderer.show(host::base(), g.meshlets, g.meshlets_len))
    }

    impl Trial {
        /// `parts`: the meshes of what is worn, for every distance.
        pub fn start<'a>(parts: impl Iterator<Item = &'a Part>, renderer: Renderer, log: &Log) -> Option<Trial> {
            let meshes: Vec<_> = parts.filter(|p| there(&p.at)).filter_map(|p| {
                let words = holes(&bytes(p.at.meshlets, p.at.meshlets_len)?, &p.made_now()?)?;
                (!words.is_empty()).then(|| (p.at.clone(), words))
            }).collect();
            if meshes.is_empty() { log.say("trial of changed faces: nothing is worn over the chest"); return None }
            let count: usize = meshes.iter().map(|m| m.1.len()).sum();
            let inside = meshes.iter().filter(|m| renderer.holds(host::base(), m.0.meshlets, m.0.meshlets_len)).count();
            // From here on whatever happens leads to `drop`.
            let t = Trial { meshes, renderer, until: Instant::now() + LONG };
            let done = t.meshes.iter().filter(|m| set(m, true, t.renderer) == Some(true)).count();
            log.say(&format!("trial of changed faces: {count} faces of {} meshes left out for {} s, {done} written, {inside} in the memory the runner watches", t.meshes.len(), LONG.as_secs()));
            Some(t)
        }

        /// Once a frame. `end`: at once. `false`: over, all is as it was.
        pub fn go_on(&mut self, end: bool, log: &Log) -> bool {
            let now = Instant::now();
            if !end && now < self.until { return true }
            let mut meshes = std::mem::take(&mut self.meshes);
            let all = meshes.len();
            meshes.retain(|m| set(m, false, self.renderer) == Some(false));
            self.meshes = meshes;
            if self.meshes.is_empty() { log.say(&format!("trial of changed faces: over, {all} meshes put back")); return false }
            if now > self.until + TRY { log.say(&format!("trial of changed faces: {} meshes could not be put back", self.meshes.len())); self.meshes.clear(); return false }
            true
        }
    }

    impl Drop for Trial {
        fn drop(&mut self) {
            self.meshes.iter().for_each(|m| { set(m, false, self.renderer); });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    #[test]
    fn faces_left_out_come_back_and_others_are_never_touched() {
        // Two meshlets: a square over the chest and one below it.
        let made: Vec<V3> = [0.2f32, 0.0].iter().flat_map(|z| [(0.0, 0.0), (0.05, 0.0), (0.0, 0.05), (0.05, 0.05)].map(|(x, y)| v3(x, -0.1, z + y))).collect();
        let half = |v: &[u16]| v.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>();
        let word = |v: &[u32]| v.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>();
        let t = |g: u32, a: u32, b: u32, c: u32| g << 21 | a | b << 7 | c << 14;
        let b = [half(&[2, 0x8000]), word(&[4, 8]), half(&[1 << 7 | 3, 0, 0, 0, 0, 0, 0, 0]), half(&[1 << 7 | 3, 0, 4, 2, 0, 0, 0, 0]),
            word(&[t(0, 0, 1, 2), t(0, 1, 3, 2), t(1, 0, 1, 2), t(1, 1, 3, 2)]), half(&[0, 1, 2, 3, 4, 5, 6, 7])].concat();
        let words = holes(&b, &made).unwrap();
        assert_eq!(words, [(44, t(0, 0, 1, 2), t(0, 0, 0, 0))]);
        let changed = with(b.clone(), &words, true).unwrap();
        assert_eq!(crate::wear::faces(&changed, 8).unwrap(), [[0, 0, 0], [1, 3, 2], [4, 5, 6], [5, 7, 6]]);
        assert_eq!(with(changed, &words, false).unwrap(), b);
        // Half written, it still comes back; something else in its place is left alone.
        assert_eq!(with(b.clone(), &words, false).unwrap(), b);
        let mut other = b.clone();
        other[44] = 77;
        assert!(with(other, &words, false).is_none());
    }
}
