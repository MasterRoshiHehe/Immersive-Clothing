//! The wear lines of garments for physics.txt: `counts <folder with NAME.zdd and list.txt> <fabric>`. Prints "wear STEM points faces fabric".
use ogc_cloth::{garment, wear};
use ogc_cloth::wear::Shape;

fn leak(b: &[u8]) -> usize {
    let mut v = vec![0u64; b.len().div_ceil(8) + 64];
    unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), v.as_mut_ptr().cast(), b.len()) };
    let at = (v.as_ptr() as usize + 15) & !15;
    unsafe { std::ptr::copy(v.as_ptr().cast::<u8>(), at as *mut u8, b.len()) };
    std::mem::forget(v);
    at
}

/// A clothing file, with addresses in place of its offsets.
fn load(name: &str, virt: usize) -> usize {
    let b = std::fs::read(name).unwrap();
    let mut head = b[..virt].to_vec();
    head.extend([0; 64]);
    let (p, at) = (leak(&b[virt..]), leak(&head));
    for o in (0..virt).step_by(8) {
        let q = unsafe { &mut *((at + o) as *mut u64) };
        if (0x5000_0000..0x5000_0000 + virt as u64).contains(q) { *q = at as u64 + *q - 0x5000_0000 }
        else if (0x6000_0000..0x6000_0000 + (b.len() - virt) as u64).contains(q) { *q = p as u64 + *q - 0x6000_0000 }
    }
    at
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    // list.txt: "name virtual-size" a line.
    for line in std::fs::read_to_string(format!("{}/list.txt", a[0])).unwrap().lines() {
        let (name, virt) = line.split_once(' ').unwrap();
        let file = format!("{}/{name}.zdd", a[0]);
        let virt: usize = virt.parse().unwrap();
        let b = std::fs::read(&file).unwrap();
        let word = |o: usize| (u64::from_le_bytes(b[o..o + 8].try_into().unwrap()) & 0xFFF_FFFF) as usize;
        let at = load(&file, virt) + word(word(0x30));
        let mut words = [0; 10];
        words[0] = at;
        let found = wear::find(&[garment::Piece { words }]);
        let Some(s) = found.iter().filter_map(|f| Shape::read(&f.models)).max_by_key(|s| s.made.len()) else { eprintln!("cannot read {name}"); continue };
        println!("wear {name} {} {} {}", s.made.len(), s.tris.len(), a[1]);
    }
}
