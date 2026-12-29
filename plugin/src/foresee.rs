//! Where the bones will be when new points are seen. They are sent a frame after the pose they were made for, and a body on
//! springs has moved on by then.
use std::time::Duration;

use ogc::math::V3;

use crate::bones::Trs;

/// Poses further apart than this say nothing about where a bone is going.
const APART: f32 = 0.12;
/// Never further ahead than this, in seconds, and
const AHEAD: f32 = 0.09;
/// no bone further than this from where it is.
const REACH: f32 = 0.06;
/// Nor turned further than this from how it is, as half the sine of the angle: 15 degrees.
const TURN: f32 = 0.13;
/// A bone that turned further than this between two poses (45 degrees, as the cosine of half of it), or went further, did not
/// move: the camera cut to another pose. Taken on from there, some bones would be bent off the ones beside them, and the cloth
/// between them would be thrown out.
const CUT: (f32, f32) = (0.924, 0.15);

/// Whether the two poses are the ends of a cut and not of a move.
pub fn cut(a: &[Trs], b: &[Trs]) -> bool {
    a.iter().zip(b).any(|(a, b)| (a.t - b.t).norm() > CUT.1 || a.q.iter().zip(&b.q).map(|(a, b)| a * b).sum::<f32>().abs() < CUT.0)
}

/// `p[0]` is the newest pose, then the ones before it; `dt[i]` the time between `p[i]` and `p[i + 1]`.
fn ahead(p: &[&[f32]], dt: &[f32], h: f32, out: &mut [f32]) {
    for (i, o) in out.iter_mut().enumerate() {
        let v = (p[0][i] - p[1][i]) / dt[0];
        // How the speed itself changes. Not more than the speed: that would be a jerk, not a swing.
        let bend = p.get(2).map_or(0.0, |q| (v - (p[1][i] - q[i]) / dt[1]) / ((dt[0] + dt[1]) / 2.0) * (h + dt[0]) / 2.0);
        *o = p[0][i] + (v + bend.clamp(-v.abs().max(0.05), v.abs().max(0.05))) * h;
    }
}

/// The newest pose taken `by` further, from up to three poses, the newest first, with the age of each against it.
pub fn foresee(poses: &[(Duration, Vec<Trs>)], by: Duration) -> Vec<Trs> {
    let now = &poses[0].1;
    let h = by.as_secs_f32().min(AHEAD);
    let dt: Vec<f32> = poses.windows(2).map(|w| (w[1].0.saturating_sub(w[0].0)).as_secs_f32()).take_while(|d| (0.002..APART).contains(d)).collect();
    let whole = poses.windows(2).take(dt.len()).take_while(|w| !cut(&w[0].1, &w[1].1)).count();
    let dt = &dt[..whole];
    if dt.is_empty() || h <= 0.0 {
        return now.clone();
    }
    let known = &poses[..=dt.len()];
    (0..now.len()).map(|b| {
        let sides: Vec<[f32; 7]> = known.iter().map(|p| {
            let (n, o) = (&now[b], &p.1[b]);
            // The same turn can be written with either sign.
            let s = if n.q.iter().zip(&o.q).map(|(a, b)| a * b).sum::<f32>() < 0.0 { -1.0 } else { 1.0 };
            [o.q[0] * s, o.q[1] * s, o.q[2] * s, o.q[3] * s, o.t.x, o.t.y, o.t.z]
        }).collect();
        let mut to = [0.0; 7];
        ahead(&sides.iter().map(|s| &s[..]).collect::<Vec<_>>(), dt, h, &mut to);
        // As far as it may turn.
        let mut turn = [0, 1, 2, 3].map(|k| to[k] - now[b].q[k]);
        let far = turn.iter().map(|v| v * v).sum::<f32>().sqrt();
        if far > TURN { turn.iter_mut().for_each(|v| *v *= TURN / far); (0..4).for_each(|k| to[k] = now[b].q[k] + turn[k]) }
        let len = to[..4].iter().map(|v| v * v).sum::<f32>().sqrt();
        let mut by = V3 { x: to[4], y: to[5], z: to[6] } - now[b].t;
        if by.norm() > REACH {
            by = by * (REACH / by.norm());
        }
        let good = len > 0.5 && len.is_finite() && by.is_finite();
        if good { Trs { q: [to[0] / len, to[1] / len, to[2] / len, to[3] / len], t: now[b].t + by, s: now[b].s } } else { now[b] }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ogc::math::v3;

    fn at(t: f32) -> Trs {
        // 20 mm each way, two and a half times a second, and a turn of some degrees with it.
        let (s, a) = ((t * 15.7).sin(), 0.1 * (t * 15.7).cos());
        Trs { q: [a.sin(), 0.0, 0.0, a.cos()], t: v3(0.0, 0.0, 1.0 + 0.02 * s), s: v3(1.0, 1.0, 1.0) }
    }

    #[test]
    fn a_swing_is_met_where_it_will_be() {
        let (mut late, mut met) = (0.0f32, 0.0f32);
        for k in 0..200 {
            let t = k as f32 * 0.013;
            let p: Vec<_> = (0..3).map(|i| (Duration::from_secs_f32(0.033 * i as f32), vec![at(t - 0.033 * i as f32)])).collect();
            let to = foresee(&p, Duration::from_millis(50))[0];
            let real = at(t + 0.05);
            late = late.max((p[0].1[0].t - real.t).norm());
            met = met.max((to.t - real.t).norm());
            assert!((to.q.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 1e-5);
        }
        assert!(late > 0.014 && met < 0.5 * late, "{late} {met}");
    }

    #[test]
    fn what_stands_still_stays_and_a_leap_is_not_carried_on() {
        let still = |z: f32| vec![Trs { q: [0.0, 0.0, 0.0, 1.0], t: v3(0.0, 0.0, z), s: v3(1.0, 1.0, 1.0) }];
        let p = |a: f32, b: f32, ms: u64| [(Duration::ZERO, still(a)), (Duration::from_millis(ms), still(b))];
        let by = Duration::from_millis(60);
        assert_eq!(foresee(&p(1.0, 1.0, 33), by), still(1.0));
        assert_eq!(foresee(&p(1.0, 0.0, 400), by), still(1.0));
        assert_eq!(foresee(&p(1.0, 0.0, 33), by), still(1.0));
        assert!((foresee(&p(1.0, 0.9, 33), by)[0].t.z - 1.0 - REACH).abs() < 1e-4);
        assert_eq!(foresee(&p(1.0, 1.0, 33)[..1], by), still(1.0));
    }

    #[test]
    fn nothing_is_guessed_across_a_cut_and_no_bone_turns_far_ahead() {
        let at = |deg: f32| { let a = deg.to_radians() / 2.0; vec![Trs { q: [a.sin(), 0.0, 0.0, a.cos()], t: V3::ZERO, s: v3(1.0, 1.0, 1.0) }] };
        let p = |a: f32, b: f32| [(Duration::ZERO, at(a)), (Duration::from_millis(33), at(b))];
        let by = Duration::from_millis(33);
        assert_eq!(foresee(&p(90.0, 0.0), by), at(90.0));
        let to = foresee(&p(40.0, 0.0), by)[0];
        assert!((2.0 * to.q[0].asin().to_degrees() - 55.0).abs() < 1.0, "{to:?}");
        assert!(cut(&at(90.0), &at(0.0)) && !cut(&at(40.0), &at(0.0)));
    }
}
