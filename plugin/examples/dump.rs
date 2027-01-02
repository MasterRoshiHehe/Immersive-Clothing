//! Puts what the test plugin 0.1.0 saved from the running game back at the same addresses, so that the mod's own code
//! reads it as it would in the game. args: outfit-NN.bin, ogc-probe.log, body.json.
use std::collections::HashMap;

use ogc_cloth::bones::{Made, Rest, Skeleton, Trs, check, joaat, records};
use ogc_cloth::garment::{Geometry, Model, Stream};
use ogc_cloth::mem::{pointer, read};
use ogc_cloth::wear::{Found, read_worn};

pub fn place(file: &str) {
    let b = std::fs::read(file).unwrap();
    let word = |o: usize| u64::from_le_bytes(b[o..o + 8].try_into().unwrap()) as usize;
    let (mut o, mut pages) = (0, std::collections::HashSet::new());
    while o < b.len() {
        let (at, len) = (word(o), word(o + 8));
        for p in at >> 12..=(at + len - 1) >> 12 {
            if pages.insert(p) {
                let m = unsafe { libc::mmap((p << 12) as _, 4096, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_FIXED_NOREPLACE, -1, 0) };
                assert_eq!(m as usize, p << 12, "place taken");
            }
        }
        unsafe { std::ptr::copy_nonoverlapping(b[o + 16..].as_ptr(), at as *mut u8, len) };
        o += 16 + len;
    }
}

fn section(log: &str, file: &str) -> String {
    let n: usize = file.rsplit("outfit-").next().unwrap()[..2].parse().unwrap();
    let t = std::fs::read_to_string(log).unwrap();
    let t = &t[t.rfind(&format!("Z outfit {n}\n")).unwrap() + 3..];
    t[..t.find("Z outfit ").unwrap_or(t.len())].to_owned()
}

fn hex(s: &str) -> usize {
    usize::from_str_radix(s.trim().trim_start_matches("0x"), 16).unwrap()
}

/// What is worn and the skeleton. The saved blocks lack the lists between a drawable and its meshes, so those come from
/// the log.
pub fn first(log: &str, file: &str) -> (Vec<Found>, usize) {
    place(file);
    let t = section(log, file);
    let (mut out, mut sk, mut piece, mut word, mut at) = (Vec::<Found>::new(), 0, 0, 0, 0);
    for l in t.lines() {
        let w: Vec<&str> = l.split_whitespace().collect();
        match w.first() {
            Some(&"piece") => piece = w[1].trim_end_matches(':').parse().unwrap(),
            Some(&"word") => {
                (word, at) = (w[1].parse().unwrap(), hex(w[5].trim_end_matches(',')));
                out.push(Found { piece, word, at, models: Vec::new(), bones: Vec::new() });
            }
            Some(&"level") => {
                let (m, n): (usize, usize) = (hex(w[3].trim_end_matches(':')), w[4].parse().unwrap());
                let list = if n > 0 { pointer(m + 0x28).unwrap() } else { 0 };
                out.last_mut().unwrap().models.push(Model { at: m, level: w[1].parse().unwrap(), bones: (0..n).map(|i| read(list + 4 * i).unwrap()).collect(), geometries: Vec::new() });
            }
            Some(&"geometry") => {
                let n = |i: usize| w[i].trim_matches(['(', ')', ',']);
                let g = hex(w[1].trim_end_matches(':'));
                let streams = w[12..].iter().map(|s| { let v: Vec<&str> = s.split([':', '/']).collect(); (v[0].parse::<u8>().unwrap(), v[1].parse::<u8>().unwrap(), v[2].parse::<u8>().unwrap()) }).collect::<Vec<_>>();
                let buffer = pointer(g + 8).unwrap();
                let declaration = pointer(buffer + 0x40).unwrap();
                out.last_mut().unwrap().models.last_mut().unwrap().geometries.push(Geometry {
                    at: g, buffer, count: n(2).parse().unwrap(), points: hex(n(5)), points_len: n(6).parse().unwrap(), meshlets: hex(n(9)), meshlets_len: n(10).parse().unwrap(),
                    streams: streams.iter().map(|&(slot, size, format)| Stream { slot, at: read(declaration + 4 * slot as usize).unwrap(), size, format }).collect(),
                });
            }
            Some(&"brings") => out.last_mut().unwrap().bones.extend(records(hex(w[1]), None).into_iter().flatten()),
            Some(&"skeleton") => sk = hex(w[1].trim_end_matches(':')),
            _ => {}
        }
    }
    let _ = (word, at);
    (out, sk)
}

/// Names of all bones by number: the person's own from their records, the rest as a clip report of the same outfit has them.
pub fn names(report: &str, own: &[(u32, Made)], most: usize) -> (Vec<u32>, usize) {
    let t = std::fs::read_to_string(report).unwrap();
    let t = &t[t.find("\"pose\": {").unwrap() + 9..];
    let mut out: Vec<u32> = own.iter().map(|o| o.0).collect();
    let (mut name, mut agree) = (0, 0);
    for l in t.lines() {
        let l = l.trim();
        if l.ends_with("\": {") {
            let n = l.split('"').nth(1).unwrap();
            name = n.strip_prefix("0x").map_or_else(|| joaat(n), |h| hex(h) as u32);
        } else if let Some(i) = l.strip_prefix("\"bone\": ") {
            let i: usize = i.trim_end_matches(',').parse().unwrap();
            if i < own.len() { agree += usize::from(own[i].0 == name) } else if i < most { if out.len() <= i { out.resize(i + 1, 0) } out[i] = name }
        }
    }
    (out, agree)
}

/// The same from the `named` line of `marks.log`.
pub fn named(log: &str, file: &str, own: &[(u32, Made)]) -> (Vec<u32>, usize) {
    let t = section(log, file);
    let mut out: Vec<u32> = own.iter().map(|o| o.0).collect();
    let mut agree = 0;
    for (n, i) in t.lines().find_map(|l| l.strip_prefix("  named ")).unwrap().split_whitespace().map(|v| v.split_once(':').unwrap()) {
        let (n, i): (u32, usize) = (hex(n) as u32, i.parse().unwrap());
        if out.len() <= i { out.resize(i + 1, 0) }
        agree += usize::from(out[i] == n);
        if i >= own.len() { out[i] = n }
    }
    (out, agree)
}

/// Writes saved blocks over what is there already.
pub fn over(file: &str) {
    let b = std::fs::read(file).unwrap();
    let word = |o: usize| u64::from_le_bytes(b[o..o + 8].try_into().unwrap()) as usize;
    let mut o = 0;
    while o < b.len() {
        let (at, len) = (word(o), word(o + 8));
        assert!(read::<u64>(at).is_some() && read::<u64>(at + len - 8).is_some());
        unsafe { std::ptr::copy_nonoverlapping(b[o + 16..].as_ptr(), at as *mut u8, len) };
        o += 16 + len;
    }
}

/// Where all bones are in a saved outfit, by number.
pub fn pose(log: &str, file: &str, n: usize) -> Vec<Trs> {
    let sk = section(log, file).lines().find_map(|l| l.strip_prefix("  skeleton ").map(|l| hex(l.split(':').next().unwrap()))).unwrap();
    let b = std::fs::read(file).unwrap();
    let word = |o: usize| u64::from_le_bytes(b[o..o + 8].try_into().unwrap()) as usize;
    let find = |at: usize| { let mut o = 0; loop { let (a, l) = (word(o), word(o + 8)); if a <= at && at < a + l { return o + 16 + at - a } o += 16 + l } };
    let o = find(sk);
    let slots = u32::from_le_bytes(b[o + 0x1D8..o + 0x1DC].try_into().unwrap()) as usize;
    // A mark whose game numbered the bones anew may not have the old places: bind pose then.
    let mut there = 0; let mut saved = false; while there < b.len() { let (a, l) = (word(there), word(there + 8)); saved |= a <= word(o) && word(o) < a + l; there += 16 + l }
    if !saved { eprintln!("POSE not saved in {file}"); return vec![Trs { q: [0.0, 0.0, 0.0, 1.0], t: ogc::math::V3::ZERO, s: ogc::math::v3(1.0, 1.0, 1.0) }; n] }
    let places = &b[find(word(o)) + (slots + 1) * 0x30..];
    (0..n).map(|i| Skeleton::one(places, i).unwrap_or(Trs { q: [0.0, 0.0, 0.0, 1.0], t: ogc::math::V3::ZERO, s: ogc::math::v3(1.0, 1.0, 1.0) })).collect()
}

#[allow(dead_code)]
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (found, sk) = first(&a[2], &a[1]);
    let sk = Skeleton::read(sk).unwrap();
    let mine = records(sk.data, None).unwrap();
    let rest = Rest(mine.iter().copied().collect::<HashMap<_, _>>());
    println!("{} bones, {} their own; the two descriptions differ by {:?}", mine.len(), sk.own, check(sk.data, &mine, &rest));
    if let Some(r) = a.get(3) {
        let (n, agree) = names(r, &mine, 2048);
        println!("names in the report: {agree} agree with the person's own, {} more", n[mine.len()..].iter().filter(|n| **n != 0).count());
    }
    read_worn(&found, &rest.0).said.iter().for_each(|s| println!("{s}"));
}
