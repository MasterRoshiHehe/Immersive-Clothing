//! The last few seconds of movement, kept while the outfit is worn and saved at the key for a clip report as
//! `marks/move-NN.bin`: the bones, what vi_body said, and where she was, so that a run can be played again outside the game.
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::mark::Vi;
use crate::press::Press;
use crate::world::Place;

/// So long is kept, a moment at most every `STEP`.
const SPAN: Duration = Duration::from_secs(5);
const STEP: Duration = Duration::from_millis(30);

#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    /// Since the first one kept, in ms.
    pub ms: u32,
    /// The bones as `Skeleton::now` gives them.
    pub bones: Vec<u8>,
    pub press: Arc<Press>,
    pub high: Option<f32>,
    pub place: Option<Place>,
}

#[derive(Default)]
pub struct Tape {
    /// The skeleton these are of: another one has other slots.
    skeleton: usize,
    kept: VecDeque<(Instant, Moment)>,
}

impl Tape {
    pub fn add(&mut self, now: Instant, skeleton: usize, bones: &[u8], press: &Arc<Press>, high: Option<f32>, place: Option<Place>) {
        if skeleton != self.skeleton {
            (self.skeleton, self.kept) = (skeleton, VecDeque::new());
        }
        if self.kept.back().is_some_and(|k| now.duration_since(k.0) < STEP) {
            return;
        }
        while self.kept.front().is_some_and(|k| now.duration_since(k.0) > SPAN) {
            self.kept.pop_front();
        }
        self.kept.push_back((now, Moment { ms: 0, bones: bones.to_vec(), press: press.clone(), high, place }));
    }

    /// What is kept, oldest first. Cheap: the bones and the press are shared or small.
    pub fn moments(&self) -> Vec<Moment> {
        let Some(first) = self.kept.front().map(|k| k.0) else { return Vec::new() };
        self.kept.iter().map(|(at, m)| Moment { ms: at.duration_since(first).as_millis() as u32, ..m.clone() }).collect()
    }
}

pub fn bytes(moments: &[Moment]) -> Vec<u8> {
    let mut out = (moments.len() as u32).to_le_bytes().to_vec();
    for m in moments {
        out.extend(m.ms.to_le_bytes());
        out.extend(m.high.unwrap_or(f32::NAN).to_le_bytes());
        let p = m.place.unwrap_or(Place { x: f64::NAN, y: f64::NAN, turn: f32::NAN });
        out.extend(p.x.to_le_bytes());
        out.extend(p.y.to_le_bytes());
        out.extend(p.turn.to_le_bytes());
        let vi = Vi { press: (*m.press).clone(), sizes: Vec::new() }.bytes();
        for part in [&m.bones, &vi] {
            out.extend((part.len() as u32).to_le_bytes());
            out.extend(part);
        }
    }
    out
}

pub fn read(b: &[u8]) -> Option<Vec<Moment>> {
    fn take<'a>(b: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
        let (a, rest) = b.split_at_checked(n)?;
        *b = rest;
        Some(a)
    }
    fn four(b: &mut &[u8]) -> Option<[u8; 4]> { take(b, 4)?.try_into().ok() }
    fn eight(b: &mut &[u8]) -> Option<[u8; 8]> { take(b, 8)?.try_into().ok() }
    let mut b = b;
    let n = u32::from_le_bytes(four(&mut b)?);
    (0..n).map(|_| {
        let ms = u32::from_le_bytes(four(&mut b)?);
        let high = Some(f32::from_le_bytes(four(&mut b)?)).filter(|h| h.is_finite());
        let (x, y) = (f64::from_le_bytes(eight(&mut b)?), f64::from_le_bytes(eight(&mut b)?));
        let turn = f32::from_le_bytes(four(&mut b)?);
        let len = u32::from_le_bytes(four(&mut b)?) as usize;
        let bones = take(&mut b, len)?.to_vec();
        let len = u32::from_le_bytes(four(&mut b)?) as usize;
        let press = Arc::new(Vi::read(take(&mut b, len)?)?.press);
        Some(Moment { ms, bones, press, high, place: x.is_finite().then_some(Place { x, y, turn }) })
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    #[test]
    fn the_last_seconds_are_kept_and_come_back() {
        let (mut t, from) = (Tape::default(), Instant::now());
        let press = Arc::new(Press::new(64, vec![(1, v3(0.0, 0.01, 0.0))]));
        for k in 0..1000 {
            t.add(from + Duration::from_millis(10 * k), 1, &[k as u8; 48], &press, Some(2.0), None);
        }
        let m = t.moments();
        assert!(m.len() > 140 && m.len() < 180 && m[0].ms == 0 && m.last().unwrap().ms <= 5000, "{}", m.len());
        assert_eq!(read(&bytes(&m)), Some(m));
        t.add(from + Duration::from_secs(20), 2, &[0; 48], &press, None, None);
        assert_eq!(t.moments().len(), 1);
    }
}
