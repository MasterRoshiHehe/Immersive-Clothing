//! A top in a smaller size is too tight: the cloth lies closer, her skin is pressed in under it (by vi_body), and it covers less:
//! its upper edge goes down over the breasts, a lower edge that ends at them goes up, the cups get narrower. Straps and shoulders
//! reach further, everything else stays where it is. A bigger size leaves the garment as made.
//!
//! A pure function of the garment as made, with nothing of vi_body in it, so that ogc-cloth can use the same file: vi_body
//! presses her skin where the edges come to lie, ogc-cloth moves the cloth there. Model axes as made: x to her left, y
//! back, z up, metres.
//!
//! Every place in space has one way to go. So points of one place stay together, over seams, layers and levels of
//! detail, and a garment nobody has seen before works as well.

type V = [f32; 3];

/// Height of the middle of the breasts (where the nipple is), and how far above it the upper edge of the smallest size stays.
const MIDDLE: f32 = 0.2635;
const LEAST: f32 = 0.020;
/// Below here nothing moves, and above here neither.
const BOTTOM: f32 = 0.205;
const TOP: f32 = 0.415;
/// The edge goes down no further than this, and with cloth above it by no more than this share of what is left up there:
/// straps would be drawn out.
const MOST: f32 = 0.055;
const DRAWN: f32 = 0.65;
/// The smallest size.
const SMALLEST: f32 = 0.5;
/// Tops that nothing holds up end below here.
const NECK: f32 = 0.365;
/// Angle from straight ahead where cloth begins to stay in place, and where it does so altogether.
const FRONT: f32 = 0.95;
const SIDE: f32 = 1.48;
/// From here on what was measured above the breasts is her shoulder, and nothing to lie on.
const SHOULDER: f32 = 0.85;
/// What nothing holds up is a band all the way around her: at her sides and her back it goes this share of the way, and from
/// her sides on it takes this much more of a turn until only its height changes.
const AROUND: f32 = 0.70;
const BEHIND: f32 = 0.50;
/// A lower edge goes up no further than this, and stays this far below the middle. The cloth under it is drawn out over the
/// second way.
const RAISED: f32 = 0.042;
const LEAST_BELOW: f32 = 0.022;
const UNDER_IT: f32 = 0.060;
/// Angle of the middle of a breast, how far cloth beside it goes towards it at the smallest size, and what it covers to each
/// side in every size.
const BREAST: f32 = 0.654;
const NARROWER: f32 = 0.050;
/// Where cloth ends at the side of a breast, as a bib or a cup does, it goes further, but still covers this far from its middle.
const OPEN: f32 = 0.080;
const LEAST_OUT: f32 = 0.20;
const LEAST_BESIDE: f32 = 0.13;
/// A bib, which goes on down from there, gets slimmer all across: by this share, but still covers so much past the middle of a breast.
const BIB: f32 = 0.30;
const BIB_OUT: f32 = 0.05;
/// What reaches further around her is no bib.
const BIB_ENDS: f32 = 1.05;
/// Cloth that ends there and goes on down begins this much further down to do so, or its end would have a corner under the breast.
const TAPER: f32 = 0.070;
/// How much closer cloth lies at the smallest size.
const CLOSER: f32 = 0.65;
const CLOSEST: f32 = 0.75;
/// What covers all of the breast hangs from it as made. In the smallest size it lies on her below them too: from this far off on
/// this share of the rest is left, down to this height.
const SNUG: f32 = 0.004;
const LEFT: f32 = 0.15;
const DOWN_TO: f32 = 0.060;
/// Such a top that ends between the first and the breasts gets shorter from below: up to the third, and no more than the fourth.
/// One that ends lower than the second does it less and less. The way is taken from the cloth up to `SHRINKS`.
const SHORT: [f32; 2] = [0.0, 0.060];
const HEM: f32 = 0.196;
const HEM_MOST: f32 = 0.085;
const SHRINKS: f32 = 0.360;
const KEEPS_LONG: f32 = 0.62;
/// Sleeves stay.
const SLEEVE: [f32; 2] = [0.190, 0.230];
/// What straps hold goes straight down, not out around the breast: all of it at the upper edge up to this angle, and less
/// and less over so much more.
const STRAIGHT: f32 = 0.70;
const ROUNDS: f32 = 0.60;
/// Over the last of the way up to `TOP` that fades out.
const FADES: f32 = 0.050;
/// Straps lie at least this far off her chest, or as far as made.
const LIES: f32 = 0.0015;
/// The same for how far cloth hangs off the skin.
const NEAR: f32 = 0.045;
const FAR: f32 = 0.090;

/// Around this line she is measured.
const LINE: f32 = 0.010;
const LOW: f32 = 0.12;
const STEP: f32 = 0.01;
const TURN: f32 = std::f32::consts::PI / 36.0;
/// How far the front of her body as made is from the line x = 0, y = 0.01, every 10 mm up from z = 0.12 and every 5 degrees
/// from straight ahead to the side, in tenths of a millimetre. Made by top-press/gen_chest.py from her body mesh.
const CHEST: [[u16; 19]; 32] = [
    [1376, 1385, 1398, 1403, 1419, 1429, 1447, 1446, 1444, 1440, 1417, 1397, 1381, 1337, 1303, 1268, 1246, 1201, 1168],
    [1392, 1403, 1419, 1424, 1442, 1454, 1464, 1464, 1453, 1449, 1431, 1409, 1396, 1351, 1323, 1288, 1263, 1226, 1195],
    [1395, 1410, 1430, 1439, 1463, 1467, 1468, 1477, 1464, 1453, 1446, 1420, 1405, 1371, 1344, 1311, 1287, 1255, 1223],
    [1397, 1417, 1440, 1447, 1467, 1471, 1469, 1477, 1470, 1461, 1453, 1432, 1420, 1389, 1363, 1334, 1310, 1285, 1253],
    [1394, 1414, 1439, 1447, 1468, 1472, 1465, 1475, 1468, 1463, 1459, 1441, 1434, 1408, 1383, 1356, 1333, 1315, 1282],
    [1390, 1412, 1437, 1441, 1457, 1461, 1461, 1473, 1465, 1464, 1458, 1447, 1442, 1417, 1396, 1376, 1355, 1344, 1313],
    [1384, 1403, 1425, 1429, 1443, 1448, 1445, 1456, 1453, 1458, 1457, 1450, 1452, 1426, 1407, 1388, 1367, 1361, 1337],
    [1377, 1392, 1412, 1412, 1421, 1425, 1426, 1441, 1443, 1452, 1451, 1451, 1450, 1430, 1418, 1400, 1383, 1378, 1362],
    [1369, 1380, 1396, 1395, 1400, 1412, 1416, 1447, 1448, 1452, 1455, 1457, 1448, 1430, 1422, 1415, 1398, 1393, 1389],
    [1361, 1367, 1381, 1380, 1389, 1437, 1480, 1540, 1554, 1560, 1519, 1487, 1457, 1443, 1428, 1420, 1411, 1406, 1414],
    [1343, 1347, 1360, 1379, 1422, 1500, 1577, 1629, 1648, 1651, 1607, 1562, 1490, 1455, 1434, 1424, 1424, 1420, 1428],
    [1320, 1324, 1337, 1391, 1485, 1558, 1630, 1683, 1708, 1700, 1670, 1611, 1546, 1470, 1443, 1430, 1429, 1430, 1438],
    [1293, 1299, 1326, 1408, 1516, 1592, 1659, 1707, 1737, 1739, 1708, 1651, 1575, 1510, 1452, 1436, 1434, 1439, 1448],
    [1258, 1272, 1332, 1431, 1518, 1609, 1664, 1720, 1753, 1752, 1728, 1665, 1600, 1528, 1472, 1443, 1437, 1442, 1458],
    [1231, 1252, 1323, 1435, 1519, 1591, 1659, 1718, 1755, 1753, 1718, 1676, 1603, 1538, 1480, 1445, 1438, 1443, 1466],
    [1210, 1234, 1314, 1409, 1500, 1568, 1635, 1696, 1740, 1728, 1700, 1661, 1600, 1539, 1485, 1451, 1440, 1446, 1473],
    [1189, 1216, 1295, 1382, 1464, 1522, 1586, 1646, 1693, 1686, 1678, 1634, 1594, 1540, 1496, 1461, 1445, 1450, 1477],
    [1169, 1195, 1260, 1338, 1426, 1476, 1535, 1581, 1626, 1638, 1629, 1604, 1580, 1547, 1505, 1473, 1453, 1456, 1482],
    [1144, 1164, 1219, 1288, 1358, 1411, 1470, 1508, 1554, 1580, 1572, 1583, 1565, 1553, 1522, 1494, 1465, 1463, 1494],
    [1118, 1134, 1179, 1233, 1293, 1342, 1393, 1431, 1475, 1508, 1530, 1543, 1553, 1549, 1550, 1521, 1511, 1515, 1550],
    [1091, 1106, 1136, 1182, 1225, 1277, 1316, 1360, 1398, 1442, 1483, 1500, 1530, 1555, 1565, 1565, 1565, 1565, 1565],
    [1059, 1072, 1092, 1132, 1167, 1213, 1246, 1286, 1324, 1368, 1414, 1464, 1500, 1549, 1590, 1590, 1590, 1590, 1590],
    [1027, 1035, 1053, 1082, 1112, 1152, 1183, 1220, 1260, 1303, 1359, 1417, 1468, 1529, 1592, 1592, 1592, 1592, 1592],
    [994, 1000, 1016, 1034, 1065, 1091, 1129, 1158, 1198, 1241, 1297, 1359, 1429, 1492, 1593, 1593, 1593, 1593, 1593],
    [955, 961, 972, 990, 1017, 1039, 1069, 1101, 1135, 1179, 1232, 1299, 1367, 1448, 1545, 1545, 1545, 1545, 1545],
    [908, 912, 922, 937, 960, 982, 1009, 1041, 1071, 1112, 1159, 1219, 1291, 1373, 1488, 1488, 1488, 1488, 1488],
    [858, 862, 872, 884, 903, 928, 948, 976, 1009, 1043, 1089, 1143, 1209, 1291, 1409, 1409, 1409, 1409, 1409],
    [798, 804, 817, 827, 841, 865, 884, 910, 943, 973, 1015, 1065, 1124, 1199, 1311, 1311, 1311, 1311, 1311],
    [705, 728, 751, 767, 780, 800, 824, 843, 869, 906, 940, 984, 1042, 1109, 1193, 1193, 1193, 1193, 1193],
    [603, 627, 659, 692, 709, 727, 750, 773, 795, 825, 863, 904, 956, 1020, 1098, 1098, 1098, 1098, 1098],
    [557, 569, 585, 609, 610, 617, 629, 652, 683, 715, 758, 810, 866, 926, 1001, 1001, 1001, 1001, 1001],
    [500, 509, 525, 549, 550, 557, 569, 586, 602, 616, 633, 660, 691, 736, 805, 805, 805, 805, 805],
];

fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// How far her front is from the line, at this angle and height.
fn chest(turn: f32, z: f32) -> f32 {
    let at = |v: f32, n: usize| {
        let v = v.clamp(0.0, n as f32 - 1.001);
        (v as usize, v.fract())
    };
    let (i, up) = at((z - LOW) / STEP, CHEST.len());
    let (k, on) = at(turn.abs() / TURN, CHEST[0].len());
    let row = |i: usize| f32::from(CHEST[i][k]) * (1.0 - on) + f32::from(CHEST[i][k + 1]) * on;
    (row(i) * (1.0 - up) + row(i + 1) * up) * 1e-4
}

/// How far cloth outside of the middle of a breast goes towards it, for one towards it from the inside.
fn drawn_in(turn: f32) -> f32 {
    let wide = SIDE - BREAST;
    (std::f32::consts::PI * ((turn - BREAST) / wide).clamp(0.0, 1.0)).sin() * wide / BREAST
}

fn polar(p: V) -> (f32, f32) {
    let y = LINE - p[1];
    (p[0].atan2(y), p[0].hypot(y))
}

/// How one garment changes in one size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fit {
    /// Height of its upper edge over the breasts as made, and how far that goes down.
    pub edge: f32,
    pub down: f32,
    /// The same for its lower edge, and how far that goes up. Where it has none the first is where cloth stops moving.
    pub low: f32,
    pub up: f32,
    /// How far cloth goes towards the middle of a breast from its sides (radians), and how much closer it lies (a share).
    pub narrow: f32,
    pub close: f32,
    /// How much further down than anything else that begins.
    pub taper: f32,
    /// Where a bib ends beside her breasts, 0 for anything else: `narrow` is then the share it gets slimmer by.
    pub bib: f32,
    /// Nothing holds the upper edge up: what is above it goes down with it.
    pub free: bool,
    /// How much of what a top that covers all of the breast hangs off her is taken away, how high its hem is as made, and how far
    /// that goes up.
    pub snug: f32,
    pub hem: f32,
    pub lifts: f32,
    /// Two cups joined by a string: by how much each gets smaller (a share of its width and height), and where their middles
    /// were made, her left one last or first as the side goes (x to her left).
    pub shrink: f32,
    pub cups: [V; 2],
}

/// Two cups with only a string between them get so much smaller in the smallest size (user 2026-12-30: 30 % by width, then 15 % more) and
/// come to sit with their middles on her nipples, all of each as far
/// as the first from its middle, and ever less up to the second, along her (metres, as made).
const SHRINK: f32 = 0.52;
const CUP: [f32; 2] = [0.095, 0.165];
/// Cloth across the middle of her front no higher than this is a string.
const STRING: f32 = 0.015;
/// Her breasts lie about so far from the line she is measured around.
const OUT: f32 = 0.13;

/// How high the cloth across the middle of her front is, `None` for none.
fn across(points: &[V], faces: &[[u32; 3]]) -> Option<f32> {
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    for t in faces.iter().filter_map(|f| corners(points, f)) {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            if (a[0] > 0.0) == (b[0] > 0.0) { continue }
            let w = a[0] / (a[0] - b[0]);
            let (y, z) = (a[1] + (b[1] - a[1]) * w, a[2] + (b[2] - a[2]) * w);
            if y < LINE && (BOTTOM..TOP).contains(&z) { (low, high) = (low.min(z), high.max(z)) }
        }
    }
    (high >= low).then_some(high - low)
}

/// The middle of the cloth over each breast, by its area.
fn middles(points: &[V], faces: &[[u32; 3]]) -> Option<[V; 2]> {
    let mut sum = [[0.0f32; 4]; 2];
    for [a, b, c] in faces.iter().filter_map(|f| corners(points, f)) {
        let mid: V = std::array::from_fn(|k| (a[k] + b[k] + c[k]) / 3.0);
        if mid[1] >= LINE || !(BOTTOM..TOP - FADES).contains(&mid[2]) { continue }
        let (u, v): (V, V) = (std::array::from_fn(|k| b[k] - a[k]), std::array::from_fn(|k| c[k] - a[k]));
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let area = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        let s = &mut sum[usize::from(mid[0] < 0.0)];
        (0..3).for_each(|k| s[k] += mid[k] * area);
        s[3] += area;
    }
    sum.iter().all(|s| s[3] > 1e-6).then(|| sum.map(|s| [s[0] / s[3], s[1] / s[3], s[2] / s[3]]))
}

/// The angle at which cloth beside the middle of a breast ends, on the side where it reaches further. `None`: it goes on around her.
fn ends_beside(points: &[V], faces: &[[u32; 3]]) -> Option<f32> {
    const PARTS: usize = 30;
    let part = (SIDE - BREAST) / PARTS as f32;
    let mut there = [[false; PARTS]; 2];
    for f in faces {
        let Some(t) = corners(points, f) else { continue };
        if t.iter().all(|p| p[2] < MIDDLE - 0.012) || t.iter().all(|p| p[2] > MIDDLE + 0.012) || t.iter().any(|p| p[1] > LINE) { continue }
        let mid: V = std::array::from_fn(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0);
        let (turn, far) = polar(mid);
        if far - chest(turn, mid[2]) > NEAR { continue }
        let turns = t.map(|p| polar(p).0.abs());
        let at = |a: f32| ((a - BREAST) / part).floor();
        let (from, to) = (at(turns.into_iter().fold(f32::MAX, f32::min)), at(turns.into_iter().fold(0.0, f32::max)));
        if to >= 0.0 { (from.max(0.0) as usize..=(to as usize).min(PARTS - 1)).for_each(|k| there[usize::from(turn < 0.0)][k] = true) }
    }
    // A seam is no end.
    let end = |side: &[bool; PARTS]| (0..PARTS).find(|&k| side[k..].iter().take(4).all(|c| !*c)).map(|k| BREAST + k as f32 * part);
    end(&there[0]).zip(end(&there[1])).map(|(a, b)| a.max(b)).filter(|e| *e < SIDE - 0.1)
}

/// How high a garment ends in front: at the middle one of some places across, so that a knot or a tie does not count.
fn hem(points: &[V], faces: &[[u32; 3]]) -> f32 {
    const ACROSS: usize = 9;
    const WIDE: f32 = 0.10;
    let mut low = [f32::MAX; ACROSS];
    for t in faces.iter().filter_map(|f| corners(points, f)) {
        if t.iter().any(|p| p[1] > 0.0 || p[0].abs() > WIDE + 0.03) { continue }
        let (from, to) = t.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p[0]), a.1.max(p[0])));
        let z = t.iter().map(|p| p[2]).fold(f32::MAX, f32::min);
        for (k, l) in low.iter_mut().enumerate() {
            let x = (k as f32 / (ACROSS - 1) as f32 * 2.0 - 1.0) * WIDE;
            if (from..=to).contains(&x) { *l = l.min(z) }
        }
    }
    low.sort_unstable_by(f32::total_cmp);
    low[ACROSS / 2]
}

/// Short tops as the game has them are closed on the inside, by faces that run from the hem to the middle of her body. How high
/// the hem is of one that has such a lid. It lies between `LID` below and above that.
pub fn lid(points: &[V], faces: &[[u32; 3]]) -> Option<f32> {
    const SMALLEST: f32 = 0.5;
    let fit = Fit::new(points, faces, SMALLEST);
    let inmost = |p: &V| p[0].abs() < 0.05 && (p[1] + 0.02).abs() < 0.045 && (fit.hem - LID[0]..fit.hem + LID[1]).contains(&p[2]);
    (fit.snug > 0.0 && (0.0..0.300).contains(&fit.hem) && points.iter().any(inmost)).then_some(fit.hem)
}

pub const LID: [f32; 2] = [0.040, 0.100];

/// What a garment covers of her breasts: rows every 5 mm of height, parts of a breast's width, for each side.
struct Over([[[bool; Over::PARTS]; 2]; Over::ROWS]);

impl Over {
    const ROWS: usize = 60;
    const PARTS: usize = 12;
    /// Where the breasts are, to each side.
    const FROM: f32 = 0.30;
    const TO: f32 = 1.00;
    const ROW: f32 = 0.005;
    /// The row at the middle of the breasts.
    const MID: usize = 27;

    fn new(points: &[V], faces: &[[u32; 3]]) -> Over {
        let start = MIDDLE - Self::MID as f32 * Self::ROW;
        let mut over = [[[false; Self::PARTS]; 2]; Self::ROWS];
        for f in faces {
            let Some([a, b, c]) = corners(points, f) else { continue };
            if a[2].max(b[2]).max(c[2]) < start || a[2].min(b[2]).min(c[2]) > TOP || a[1].min(b[1]).min(c[1]) > LINE {
                continue;
            }
            let long = [(a, b), (b, c), (c, a)].map(|(p, q)| (0..3).map(|k| (p[k] - q[k]).powi(2)).sum::<f32>().sqrt()).into_iter().fold(0.0, f32::max);
            let n = ((long / 0.003).ceil() as usize).clamp(1, 40);
            for (i, j) in (0..=n).flat_map(|i| (0..=n - i).map(move |j| (i, j))) {
                let w = [i, j, n - i - j].map(|v| v as f32 / n as f32);
                let p: V = std::array::from_fn(|k| a[k] * w[0] + b[k] * w[1] + c[k] * w[2]);
                let (turn, far) = polar(p);
                let (row, part) = ((p[2] - start) / Self::ROW, (turn.abs() - Self::FROM) / (Self::TO - Self::FROM));
                if row >= 0.0 && (0.0..1.0).contains(&part) && far - chest(turn, p[2]) < NEAR && far > 0.03 && let Some(r) = over.get_mut(row as usize) {
                    r[usize::from(turn < 0.0)][(part * Self::PARTS as f32) as usize] = true;
                }
            }
        }
        Over(over)
    }

    /// How far from the middle a good part of the width is covered; straps are not. A sum, so that it hardly depends on
    /// where the points of the mesh happen to lie. And whether there is cloth past it.
    fn reach<'a>(rows: impl Iterator<Item = &'a [[bool; Self::PARTS]; 2]> + Clone) -> (f32, bool) {
        let mut far = 0.0;
        for r in rows.clone() {
            let part = r.iter().flatten().filter(|c| **c).count() as f32 / (2 * Self::PARTS) as f32;
            if part < 0.02 {
                break;
            }
            far += Self::ROW * ((part - 0.35) / 0.25).clamp(0.0, 1.0);
        }
        (far, rows.clone().nth((far / Self::ROW) as usize + 4).is_none_or(|r| r.iter().flatten().any(|c| *c)))
    }
}

impl Fit {
    /// Measure one level of detail, and use the result for all of them. `size`: 1 and more as made, 0.5 the
    /// smallest.
    pub fn new(points: &[V], faces: &[[u32; 3]], size: f32) -> Fit {
        /// The parts over the middle of a breast, and how far up from there cloth has to stay.
        const COVERED: [(usize, f32); 3] = [(5, 0.016), (6, 0.019), (7, 0.016)];
        if !size.is_finite() || size > 1.0 - 1e-3 {
            return Fit::default();
        }
        let over = Over::new(points, faces);
        let (lower, upper) = over.0.split_at(Over::MID);
        let (above, held) = Over::reach(upper.iter());
        if above <= 0.0 {
            return Fit::default();
        }
        let edge = MIDDLE + above;
        // Up there is a neckline, and shoulders that hold it.
        // Thin straps may lie further out than the breasts are looked at.
        let more = held || edge > NECK || points.iter().any(|p| p[1] < LINE && p[2] > edge + 0.02 && p[2] < TOP);
        let (below, _) = Over::reach(lower.iter().rev());
        // Cloth that goes on down her body has no lower edge here.
        let low = MIDDLE - below;
        let ends = below < (Over::MID as f32 - 1.5) * Over::ROW;
        let share = ((1.0 - size) / (1.0 - SMALLEST)).min(1.0);
        let up = if ends { (MIDDLE - LEAST_BELOW - low).clamp(0.0, RAISED) } else { 0.0 };
        let from = if up > 0.0 { low } else { BOTTOM };
        // What it covers in the middle of the breasts it covers in every size.
        let mut most = if more { ((TOP - edge) * DRAWN).min(MOST) } else { f32::MAX };
        for (side, (part, need)) in (0..2).flat_map(|s| COVERED.map(|c| (s, c))) {
            let high = MIDDLE + Over::ROW * upper.iter().take_while(|r| r[side][part]).count() as f32;
            if high > MIDDLE {
                most = most.min(((high - MIDDLE - need) * (edge - from) / (high - from)).max(0.0));
            }
        }
        let down = (edge - MIDDLE - LEAST).max(0.3 * (edge - MIDDLE)).clamp(0.0, most.max(0.0));
        // The same to the sides: how far cloth reaches from the middle, where it is narrowest.
        let part = (Over::TO - Over::FROM) / Over::PARTS as f32;
        let middle = ((BREAST - Over::FROM) / part) as usize;
        let beside = (0..2).flat_map(|side| over.0[Over::MID - 2..Over::MID + 3].iter().map(move |r| {
            let r = &r[side];
            let (out, inner) = (r[middle..].iter().take_while(|c| **c).count(), r[..=middle].iter().rev().take_while(|c| **c).count());
            // Bare on one side of the middle: nothing to lose there.
            (out.min(inner) as f32 - 0.5).max(0.0) * part
        })).fold(f32::MAX, f32::min);
        let mut narrow = NARROWER * ease((beside - LEAST_BESIDE) / 0.12);
        let (mut taper, mut bib) = (0.0, 0.0);
        if let Some(end) = ends_beside(points, faces) {
            if !ends { taper = TAPER }
            let room = (end - BREAST - LEAST_OUT) / drawn_in(end);
            narrow = narrow.max(room.min(OPEN) * ease((beside - LEAST_BESIDE) / 0.12));
            if !ends && end < BIB_ENDS { (bib, narrow) = (end, ((end - BREAST - BIB_OUT) / end).clamp(0.0, BIB)) }
        }
        // A top that covers everything only lies closer.
        if down < 0.001 && up == 0.0 { narrow = 0.0 }
        // Cloth drawn together keeps the slopes of its folds.
        let close = ((down + up) / (edge - from)).clamp(CLOSER, CLOSEST);
        // Does it cover all of the breast, down to where the ribs begin?
        let mut snug = 0.0;
        let (mut at, mut lifts) = (0.0, 0.0);
        if !ends {
            snug = share;
            at = hem(points, faces);
            if (SHORT[0]..MIDDLE).contains(&at) {
                lifts = (HEM - at).clamp(0.0, HEM_MOST) * ease((at - SHORT[0]) / (SHORT[1] - SHORT[0])) * share;
                // The cloth in between is not pressed together to less than this.
                lifts = lifts.min((edge - at) * (1.0 - KEEPS_LONG) - down * share).max(0.0);
            }
        }
        let string = ends && across(points, faces).is_some_and(|high| high < STRING);
        let (shrink, cups) = middles(points, faces).filter(|_| string).map_or((0.0, [[0.0; 3]; 2]), |c| (SHRINK * share, c));
        Fit { shrink, cups, snug, hem: at, lifts, edge, down: down * share, low: if lifts > 0.0 { at } else { from }, up: up * share, narrow: narrow * share, close: close * share, taper, bib, free: !more }
    }

    /// Where a point of the garment as made comes to lie.
    pub fn moved(&self, p: V) -> V {
        let to = self.sized(p);
        if self.shrink == 0.0 || p[1] >= LINE || !(BOTTOM..TOP).contains(&p[2]) {
            return to;
        }
        let side = usize::from(p[0] < 0.0);
        let ((turn, far), (mid, _), c) = (polar(to), polar(self.sized(self.cups[side])), self.sized(self.cups[side]));
        let d = ((turn - mid) * OUT).hypot(to[2] - c[2]);
        let by = self.shrink * (1.0 - ease((d - CUP[0]) / (CUP[1] - CUP[0])));
        // All of the cup goes to the nipple of its side.
        let there = by / SHRINK;
        let (on, up) = (BREAST.copysign(mid) - mid, MIDDLE - c[2]);
        let (t, z) = (turn + (mid - turn) * by + on * there, to[2] + (c[2] - to[2]) * by + up * there);
        let r = far - chest(turn, to[2]) + chest(t, z);
        [r * t.sin(), LINE - r * t.cos(), z]
    }

    /// The same before cups get smaller.
    fn sized(&self, p: V) -> V {
        let bottom = if self.snug > 0.0 { if self.lifts > 0.0 { self.hem - UNDER_IT } else { DOWN_TO } } else if self.up == 0.0 { self.low } else { self.low - UNDER_IT } - self.taper;
        // A shorter one is so all around her.
        let shorter = if self.lifts > 0.0 { self.lifts * (1.0 - ((p[2] - self.hem) / (SHRINKS.min(self.edge) - self.hem).max(0.05)).clamp(0.0, 1.0)) * (1.0 - ease((p[0].abs() - SLEEVE[0]) / (SLEEVE[1] - SLEEVE[0]))) } else { 0.0 };
        let stays = [p[0], p[1], p[2] + shorter];
        if (self.down == 0.0 && self.up == 0.0 && self.close == 0.0) || !(bottom..TOP).contains(&p[2]) || (p[1] >= LINE && !self.free) {
            return stays;
        }
        let (turn, far) = polar(p);
        let off = far - chest(turn, p[2]);
        let near = 1.0 - ease((off - NEAR) / (FAR - NEAR));
        let front = (1.0 - ease((turn.abs() - FRONT) / (SIDE - FRONT))) * near;
        let share = if self.free { near * AROUND + front * (1.0 - AROUND) } else { front };
        if share <= 0.0 {
            if shorter <= 0.0 { return stays }
            // Up there her sides are further out.
            let r = far + (chest(turn, stays[2]) - chest(turn, p[2])) * (1.0 - ease((turn.abs() - SIDE) / BEHIND)) * near;
            return [r * turn.sin(), LINE - r * turn.cos(), stays[2]];
        }
        let z = p[2];
        // What holds the edge up goes with it less and less, and stays as straight as it was made.
        if z > self.edge && !self.free {
            let r = (off + chest(turn, self.edge)).max(0.02);
            let at = [r * turn.sin(), LINE - r * turn.cos(), self.edge];
            let to = self.sized(at);
            let less = (TOP - z) / (TOP - self.edge);
            let q: V = std::array::from_fn(|k| p[k] + (to[k] - at[k]) * less);
            let (t, r) = polar(q);
            let least = chest(t, q[2]) + off.min(LIES);
            let r = if t.abs() < SHOULDER { r.max(least) } else { r };
            return [r * t.sin(), LINE - r * t.cos(), q[2]];
        }
        let by = if z < self.low {
            self.up * (z - bottom) / (self.low - bottom).max(1e-6)
        } else if z < self.edge {
            let on = (z - self.low) / (self.edge - self.low);
            self.up * (1.0 - on) - self.down * on
        } else {
            -self.down
        };
        let to_z = z + by * share + shorter;
        let ends = self.edge.min(TOP - FADES);
        // The sides and the way off the skin: at the breasts only, and softly out from there.
        let here = ease((z - bottom) / (0.04 + self.taper)) * (1.0 - ease((z - ends) / (TOP - ends)));
        let t = turn.abs();
        let by = if self.bib > 0.0 { -t.min(self.bib) * ((SIDE - t) / (SIDE - self.bib)).clamp(0.0, 1.0) } else if t < BREAST { (std::f32::consts::PI * t / BREAST).sin() } else { -drawn_in(t) };
        // Down along her front, as far off it as before or closer.
        let off = if off > 0.0 { off * (1.0 - self.close * here * front) } else { off };
        let off = if off > SNUG { off - (off - SNUG) * (1.0 - LEFT) * self.snug * here * front } else { off };
        // The same angle lies further out where the breast is fuller, and would take the straps along.
        let straight = if self.free { 0.0 } else { ease((z - MIDDLE) / (self.edge - MIDDLE).max(1e-6)) * (1.0 - ease((t - STRAIGHT) / ROUNDS)) };
        let round = turn + turn.signum() * by * self.narrow * here;
        let mut to_turn = round;
        if straight > 0.0 {
            let mut there = turn;
            for _ in 0..6 {
                there = (p[0] / (off + chest(there, to_z)).max(0.02)).clamp(-1.0, 1.0).asin();
            }
            to_turn += (there - round) * straight;
        }
        // Her body is only known in front.
        let behind = ease((t - SIDE) / BEHIND);
        let r = (off + (chest(to_turn, to_z) - chest(turn, z)) * (1.0 - behind) * if shorter > 0.0 { near } else { 1.0 } + chest(turn, z)).max(0.02);
        [r * to_turn.sin(), LINE - r * to_turn.cos(), to_z]
    }
}

fn corners(points: &[V], f: &[u32; 3]) -> Option<[V; 3]> {
    let [a, b, c] = f.map(|i| points.get(i as usize).copied());
    Some([a?, b?, c?])
}

/// The place on the garment as made that is nearest to `p`: a face and the shares of its corners. A point that moved has
/// to follow the bones as the cloth did that lay there before, not as it did itself: between the middle of a breast and
/// its upper end that is up to 3 cm on big breasts.
pub fn holds(points: &[V], faces: &[[u32; 3]], p: V) -> Option<(usize, V)> {
    let mut best: Option<(f32, usize, V)> = None;
    for (i, f) in faces.iter().enumerate() {
        let Some(t) = corners(points, f) else { continue };
        let far = best.map_or(f32::MAX, |b| b.0);
        // Not even the box around it is as near.
        let box_: f32 = (0..3).map(|k| (t[0][k].min(t[1][k]).min(t[2][k]) - p[k]).max(p[k] - t[0][k].max(t[1][k]).max(t[2][k])).max(0.0).powi(2)).sum();
        if box_ >= far {
            continue;
        }
        let w = nearest(t, p);
        let d: f32 = (0..3).map(|k| (t[0][k] * w[0] + t[1][k] * w[1] + t[2][k] * w[2] - p[k]).powi(2)).sum();
        if d < far {
            best = Some((d, i, w));
        }
    }
    best.map(|b| (b.1, b.2))
}

/// Shares of the corners for the place on a triangle that is nearest to `p`.
fn nearest([a, b, c]: [V; 3], p: V) -> V {
    let sub = |a: V, b: V| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: V, b: V| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (e, f, g) = (sub(b, a), sub(c, a), sub(p, a));
    let (ee, ef, ff, eg, fg) = (dot(e, e), dot(e, f), dot(f, f), dot(e, g), dot(f, g));
    let det = ee * ff - ef * ef;
    let (u, v) = if det > 1e-14 { ((ff * eg - ef * fg) / det, (ee * fg - ef * eg) / det) } else { (-1.0, -1.0) };
    if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
        return [1.0 - u - v, u, v];
    }
    let on = |a: V, b: V| { let l = sub(b, a); (dot(l, sub(p, a)) / dot(l, l).max(1e-14)).clamp(0.0, 1.0) };
    let (x, y, z) = (on(a, b), on(b, c), on(c, a));
    let all = [[1.0 - x, x, 0.0], [0.0, 1.0 - y, y], [z, 0.0, 1.0 - z]];
    let far = |w: &V| (0..3).map(|k| (a[k] * w[0] + b[k] * w[1] + c[k] * w[2] - p[k]).powi(2)).sum::<f32>();
    all.into_iter().min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or([1.0, 0.0, 0.0])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tube around her front, 4 mm off the skin, from one height to another, with straps if asked for.
    fn top(from: f32, to: f32, straps: bool) -> (Vec<V>, Vec<[u32; 3]>) {
        let (rows, cols) = (30, 60);
        let (mut p, mut f) = (Vec::new(), Vec::new());
        let mut sheet = |lo: f32, hi: f32, a: f32, b: f32| {
            let first = p.len() as u32;
            for (i, k) in (0..=rows).flat_map(|i| (0..=cols).map(move |k| (i, k))) {
                let (z, t) = (lo + (hi - lo) * i as f32 / rows as f32, a + (b - a) * k as f32 / cols as f32);
                let r = chest(t, z) + 0.004;
                p.push([r * t.sin(), LINE - r * t.cos(), z]);
                if i < rows && k < cols {
                    let a = first + (i * (cols + 1) + k) as u32;
                    let up = cols as u32 + 1;
                    f.extend([[a, a + 1, a + up], [a + 1, a + up + 1, a + up]]);
                }
            }
        };
        sheet(from, to, -1.5, 1.5);
        if straps {
            sheet(to, 0.42, 0.45, 0.6);
            sheet(to, 0.42, -0.6, -0.45);
        }
        (p, f)
    }

    #[test]
    fn a_small_top_ends_lower_and_a_big_one_stays() {
        for (to, straps) in [(0.32, false), (0.32, true), (0.30, true), (0.37, false)] {
            let (p, f) = top(0.18, to, straps);
            let end = |size: f32| {
                let fit = Fit::new(&p, &f, size);
                assert!(size >= 1.0 || (fit.edge - to).abs() < 0.008, "{fit:?} {to}");
                let row = p.iter().filter(|q| (q[2] - to).abs() < 1e-4 && q[0].abs() < 0.08);
                row.map(|q| fit.moved(*q)[2]).fold(f32::MIN, f32::max)
            };
            let all = [0.5, 0.7, 0.9, 1.0].map(end);
            assert!(all.windows(2).all(|w| w[1] > w[0] + 0.0005), "{to} {straps} {all:?}");
            assert!(all[0] >= MIDDLE + LEAST - 0.006 && to - all[0] > 0.014 && all[3] == to && end(1.15) == to && end(1.3) == to, "{to} {straps} {all:?}");
        }
    }

    #[test]
    fn what_nothing_holds_up_goes_down_to_the_middle_and_what_covers_all_lies_closer() {
        // A tube that covers all of the breasts is a band around their middle in the smallest size.
        let (p, f) = top(0.188, 0.342, false);
        let fit = Fit::new(&p, &f, 0.5);
        let front = |z: f32| p.iter().filter(|q| (q[2] - z).abs() < 1e-4 && q[0].abs() < 0.08).map(|q| fit.moved(*q)[2]).fold(f32::MIN, f32::max);
        assert!(fit.free && front(0.342) < MIDDLE + 0.03 && front(0.188) > 0.21, "{fit:?}");
        let (p, f) = top(-0.05, 0.43, false);
        let fit = Fit::new(&p, &f, 0.5);
        let off = |q: V| { let (t, r) = polar(q); r - chest(t, q[2]) };
        assert!(p.iter().filter(|q| (q[2] - 0.27).abs() < 0.03 && q[0].abs() < 0.08).all(|q| { let m = fit.moved(*q); (m[2] - q[2]).abs() < 0.002 && off(m) < off(*q) - 0.001 && off(m) > 0.0005 }), "{fit:?}");
    }

    #[test]
    fn a_short_shirt_gets_shorter_from_below_and_lies_on_her_there() {
        for (from, up) in [(0.11, 0.05), (0.07, 0.05), (-0.05, 0.0)] {
            let (p, f) = top(from, 0.42, false);
            // It hangs 25 mm off her.
            let p: Vec<V> = p.iter().map(|q| { let (t, r) = polar(*q); [(r + 0.021) * t.sin(), LINE - (r + 0.021) * t.cos(), q[2]] }).collect();
            let fit = Fit::new(&p, &f, 0.5);
            let q: Vec<V> = p.iter().map(|p| fit.moved(*p)).collect();
            let ends = |p: &[V]| p.iter().map(|p| p[2]).fold(f32::MAX, f32::min);
            assert!(ends(&q) - ends(&p) >= up && (up > 0.0 || ends(&q) == ends(&p)), "{from}: {} {fit:?}", ends(&q));
            for q in q.iter().filter(|q| q[0].abs() < 0.10 && (0.19..0.36).contains(&q[2])) {
                let (t, r) = polar(*q);
                assert!((0.001..0.009).contains(&(r - chest(t, q[2]))), "{from}: {q:?} {}", r - chest(t, q[2]));
            }
        }
    }

    #[test]
    fn a_small_band_ends_higher_too_and_still_covers_the_middle() {
        for from in [0.165, 0.18, 0.20] {
            let (p, f) = top(from, 0.30, true);
            let fit = Fit::new(&p, &f, 0.5);
            assert!((fit.low - from).abs() < 0.008, "{fit:?}");
            let front = p.iter().filter(|q| (q[2] - from).abs() < 1e-4 && q[0].abs() < 0.08).map(|q| fit.moved(*q)[2]);
            let (lo, hi) = front.fold((f32::MAX, f32::MIN), |a, z| (a.0.min(z), a.1.max(z)));
            assert!(lo > from + 0.02 && hi < MIDDLE - 0.012, "{from}: {lo} {hi}");
            let q: Vec<V> = p.iter().map(|p| fit.moved(*p)).collect();
            let over = Over::new(&q, &f);
            assert!((0..2).all(|s| over.0[Over::MID - 2..Over::MID + 3].iter().all(|r| r[s][3..6].iter().all(|c| *c))));
        }
        // A shirt has no lower edge there.
        let (p, f) = top(0.05, 0.30, false);
        assert_eq!(Fit::new(&p, &f, 0.5).up, 0.0);
    }

    #[test]
    fn cloth_is_not_torn_and_keeps_off_the_skin() {
        for (to, straps) in [(0.30, false), (0.29, true), (0.42, false)] {
            let (p, f) = top(0.10, to, straps);
            for size in [0.5, 0.75, 1.3] {
                let fit = Fit::new(&p, &f, size);
                let q: Vec<V> = p.iter().map(|p| fit.moved(*p)).collect();
                let long = |p: &[V], a: u32, b: u32| (0..3).map(|k| (p[a as usize][k] - p[b as usize][k]).powi(2)).sum::<f32>().sqrt();
                for (a, b) in f.iter().flat_map(|f| [(f[0], f[1]), (f[1], f[2]), (f[2], f[0])]) {
                    let by = long(&q, a, b) / long(&p, a, b).max(1e-5);
                    assert!((0.45..1.6).contains(&by), "{to} {size}: {by} at {:?}", p[a as usize]);
                }
                for q in &q {
                    let (t, r) = polar(*q);
                    let off = r - chest(t, q[2]);
                    assert!((0.0012..0.0041).contains(&off), "{q:?} {off}");
                }
            }
        }
    }

    #[test]
    fn the_rest_of_her_clothes_stays() {
        let (p, f) = top(0.18, 0.30, false);
        let fit = Fit::new(&p, &f, 0.5);
        for q in [[0.0, -0.1, 0.05], [0.4, 0.0, 0.3], [0.4, 0.1, 0.28], [0.05, -0.3, 0.27], [0.0, -0.05, 0.45]] {
            assert_eq!(fit.moved(q), q);
        }
        // Her back: a band comes along there, what hangs on her shoulders stays.
        let back = [0.1, 0.1, 0.28];
        let to = fit.moved(back);
        assert!(to[2] < back[2] - 0.005 && (0..2).all(|k| (to[k] - back[k]).abs() < 1e-4), "{to:?}");
        let (p, f) = top(0.18, 0.30, true);
        assert_eq!(Fit::new(&p, &f, 0.5).moved(back), back);
        let (p, f) = top(0.18, 0.30, false);
        assert_eq!(Fit::new(&p, &f, 1.0), Fit::default());
        assert_eq!(Fit::new(&p, &f, f32::NAN), Fit::default());
        assert_eq!(Fit::new(&[], &[[0, 1, 2]], 0.5), Fit::default());
        // A skirt is no top.
        let low: Vec<V> = p.iter().map(|p| [p[0], p[1], p[2] - 0.2]).collect();
        assert_eq!(Fit::new(&low, &f, 0.5), Fit::default());
    }

    #[test]
    fn a_point_follows_the_cloth_that_was_there() {
        let (p, f) = top(0.18, 0.30, false);
        let fit = Fit::new(&p, &f, 0.5);
        for q in p.iter().step_by(97) {
            let to = fit.moved(*q);
            let (i, w) = holds(&p, &f, to).unwrap();
            let at: V = std::array::from_fn(|k| (0..3).map(|c| p[f[i][c] as usize][k] * w[c]).sum());
            assert!((0..3).all(|k| (at[k] - to[k]).abs() < 0.004) && (w.iter().sum::<f32>() - 1.0).abs() < 1e-4, "{at:?} {to:?}");
        }
        assert!(holds(&p, &[], [0.0; 3]).is_none());
    }

    #[test]
    fn two_cups_on_a_string_get_smaller_and_a_band_does_not() {
        // Two triangles of cloth on her and a string from one to the other, or cloth as high as they are.
        let on = |turn: f32, z: f32| { let r = chest(turn, z) + 0.002; [r * turn.sin(), LINE - r * turn.cos(), z] };
        let top = |middle: f32| {
            let mut p: Vec<V> = vec![on(0.25, 0.245), on(1.05, 0.245), on(0.65, 0.320)];
            p.extend([on(-0.25, 0.245), on(-1.05, 0.245), on(-0.65, 0.320)]);
            p.extend([on(0.25, 0.245 + middle), on(-0.25, 0.245 + middle)]);
            (p, vec![[0, 1, 2], [3, 5, 4], [3, 0, 6], [3, 6, 7]])
        };
        let (p, f) = top(0.004);
        let fit = Fit::new(&p, &f, 0.5);
        assert!(fit.shrink > 0.51, "{fit:?}");
        // The middle of a cup is on her nipple.
        let middle = fit.moved(fit.cups[0]);
        assert!((polar(middle).0.abs() - BREAST).abs() < 0.03 && (middle[2] - MIDDLE).abs() < 0.004, "{middle:?}");
        let without = Fit { shrink: 0.0, ..fit };
        let wide = |fit: &Fit| (fit.moved(p[1])[0] - fit.moved(p[0])[0]).abs();
        assert!((0.38..0.60).contains(&(wide(&fit) / wide(&without))), "{}", wide(&fit) / wide(&without));
        assert_eq!(Fit::new(&p, &f, 1.0).shrink, 0.0);
        let (p, f) = top(0.050);
        assert_eq!(Fit::new(&p, &f, 0.5).shrink, 0.0);
    }
}
