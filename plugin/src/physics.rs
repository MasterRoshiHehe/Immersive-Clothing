//! Which clothes swing and how: `physics.txt`, the one built in and the one beside the log. A new garment is a line there.
use std::path::Path;
use std::sync::RwLock;
use std::time::SystemTime;

use crate::sway::Kind;

const OWN: &str = include_str!("physics.txt");

#[derive(Clone, Debug, Default, PartialEq)]
struct Table {
    fabrics: Vec<(String, Kind)>,
    wears: Vec<(String, [usize; 2], Kind)>,
}

static TABLE: RwLock<Option<Table>> = RwLock::new(None);

fn set(k: &mut Kind, word: &str) -> Result<(), String> {
    let wrong = || format!("{word:?} is not understood");
    let (key, v) = word.split_once('=').ok_or_else(wrong)?;
    let v = v.parse::<f32>().ok().filter(|v| v.is_finite()).ok_or_else(wrong)?;
    match key {
        "weight" => k.weight = v.clamp(40.0, 2000.0),
        "stiff" => k.stiff = v.clamp(0.5, 5.0),
        "calm" => k.calm = v.clamp(0.05, 0.95),
        "share" => k.share = v.clamp(0.02, 0.6),
        "bend" => k.bend = v.clamp(0.5, 4.0),
        "often" => k.often = v.clamp(0.3, 6.0),
        "most" => k.most = v.clamp(0.005, 0.3),
        "from" => k.from = Some(v.clamp(-1.0, 1.0)),
        "whole" => k.whole = v != 0.0,
        "press" => k.press = v.clamp(0.5, 0.98),
        "short" => k.short = v.clamp(0.0, 0.4),
        "lifts" => k.lifts = v != 0.0,
        "off" => k.off = v != 0.0,
        "legs" => k.legs = v != 0.0,
        "sheet" => k.sheet = v != 0.0,
        _ => return Err(wrong()),
    }
    Ok(())
}

impl Table {
    /// Takes the lines of `text` over what is there. What is wrong with those left out is said.
    fn add(&mut self, text: &str) -> Vec<String> {
        text.lines().enumerate().filter_map(|(i, l)| self.line(l.split(';').next().unwrap_or("")).err().map(|e| format!("line {}: {e}", i + 1))).collect()
    }

    fn line(&mut self, l: &str) -> Result<(), String> {
        let w: Vec<&str> = l.split_whitespace().collect();
        match w.as_slice() {
            [] => Ok(()),
            ["fabric", name, keys @ ..] => {
                let mut k = Kind::default();
                keys.iter().try_for_each(|w| set(&mut k, w))?;
                self.fabrics.retain(|f| f.0 != *name);
                self.fabrics.push((name.to_string(), k));
                Ok(())
            }
            ["wear", name, "off"] => { self.wears.retain(|w| w.0 != *name); Ok(()) }
            ["wear", name, points, faces, fabric, keys @ ..] => {
                let n = |s: &str| s.parse::<usize>().map_err(|_| format!("{s:?} is not a number"));
                let size = [n(points)?, n(faces)?];
                let mut k = self.fabrics.iter().find(|f| f.0 == *fabric).ok_or_else(|| format!("no fabric {fabric:?}"))?.1;
                keys.iter().try_for_each(|w| set(&mut k, w))?;
                self.wears.retain(|w| w.0 != *name && w.1 != size);
                self.wears.push((name.to_string(), size, k));
                Ok(())
            }
            _ => Err(format!("{:?} is not understood", l.trim())),
        }
    }
}

/// Which bottom lies over which, by what its garment is called: shorts over pants over tights over underwear, the order
/// the mod takes them off in.
pub fn layer(size: [usize; 2]) -> u8 {
    if TABLE.read().ok().is_some_and(|t| t.is_none()) { take(""); }
    TABLE.read().ok().and_then(|t| t.as_ref().and_then(|t| t.wears.iter().find(|w| w.1 == size).map(|w| layer_of(&w.0)))).unwrap_or(2)
}

fn layer_of(name: &str) -> u8 {
    if name.contains("undies") { 0 } else if name.contains("basebottoms") { 1 } else if name.contains("shorts") { 3 } else { 2 }
}

/// Reads the table again, with `more` lines. What there is to say about it.
pub fn take(more: &str) -> String {
    let mut t = Table::default();
    t.add(OWN);
    let own = t.wears.len();
    let wrong = t.add(more);
    let said = format!("{} clothes swing, {own} of them built in{}", t.wears.len(), wrong.iter().map(|w| format!("; physics.txt, {w}")).collect::<String>());
    if let Ok(mut at) = TABLE.write() { *at = Some(t) }
    said
}

/// How a garment with so many points and faces swings.
pub fn kind(size: [usize; 2]) -> Option<Kind> {
    if TABLE.read().ok()?.is_none() { take(""); }
    TABLE.read().ok()?.as_ref()?.wears.iter().find(|w| w.1 == size).map(|w| w.2)
}

#[derive(Default)]
pub struct File {
    seen: Option<SystemTime>,
    read: bool,
}

impl File {
    /// What there is to say when the file is new, changed or gone.
    pub fn read(&mut self, folder: &Path) -> Option<String> {
        let at = folder.join("physics.txt");
        let time = std::fs::metadata(&at).and_then(|m| m.modified()).ok();
        if self.read && time == self.seen { return None }
        let text = if time.is_some() { std::fs::read_to_string(&at).ok()? } else { String::new() };
        (self.seen, self.read) = (time, true);
        Some(take(&text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_built_in_is_right_and_lines_beside_it_win() {
        let mut t = Table::default();
        assert_eq!(t.add(OWN), Vec::<String>::new());
        let of = |t: &Table, n: &str| t.wears.iter().find(|w| w.0.starts_with(n)).map(|w| w.2);
        let (j, s) = (of(&t, "jacketdenim").unwrap(), of(&t, "skirtpencil_fr1_008").unwrap());
        assert_eq!((j.often, j.calm, j.most, j.from, j.bend, j.lifts, j.whole), (2.0, 0.35, 0.045, Some(0.32), 1.4, false, false));
        assert_eq!((s.often, s.calm, s.most, s.from, s.bend, s.lifts, s.whole), (1.4, 0.22, 0.13, None, 1.0, true, true));
        let said = t.add("wear a 10 20 light most=0.05\r\nwear b 1 x light\nwear c 1 2 wool\nfoo\nwear skirtpencil_fr1_008 off\nwear jacketdenim_fr1_007 5220 5390 heavy ; other\nwear d 1 2 light size=3");
        assert_eq!(said.len(), 4, "{said:?}");
        assert_eq!((of(&t, "a").unwrap().most, of(&t, "skirtpencil_fr1_008"), of(&t, "jacketdenim").unwrap().whole), (0.05, None, true));
    }

    #[test]
    fn a_longer_skirt_swings_slower_and_further() {
        let mut t = Table::default();
        t.add(OWN);
        let k = t.fabrics.iter().find(|f| f.0 == "pleats").unwrap().1;
        let (a, b) = (k.hung(0.24), k.hung(0.6));
        assert!((a.often - 1.37).abs() < 0.03 && (a.most - 0.103).abs() < 0.01, "{a:?}");
        assert!(b.often < 0.9 && b.most > a.most && b.most <= 0.2, "{b:?}");
    }
}
