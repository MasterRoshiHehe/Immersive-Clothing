//! Finds the runner's own function that takes a changed range of a vertex buffer to the graphics card.
//!
//! The renderer draws a head from its own copy of the points. When the game has filled such a buffer, the runner's
//! callback tells the renderer which bytes are new: `filled({window A, size, window B}, memory, count * stride)`. The
//! face sliders need the same call for the head they changed. Where it sits, and which registers carry what, differs
//! from one runner build to the next; what it does does not. So this follows the callback's instructions with names in
//! place of numbers, on the way it takes when there is a buffer, until it meets the call that is handed exactly these
//! three things. An instruction, a call or a value without a name ends the search, and nothing is ever called.
//!
//! A port of Modmee's `core/renderer_call.hpp` (GPL-3.0-or-later).

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Name {
    #[default]
    Unknown,
    Zero,
    Stack,
    // owner+32 -> copy, copy+32 -> buffer
    Owner,
    Copy,
    Buffer,
    // buffer: count +8, kind +12 (the stride is its low 12 bits), memory +24
    Count,
    Kind,
    Stride,
    Length,
    Memory,
    // the runner's pointers to the game's three window globals, and what these hold
    SlotA,
    SlotSize,
    SlotB,
    WindowA,
    WindowSize,
    WindowB,
    Windows,
}

/// `at` is for `Stack` only: bytes from where the stack pointer was at the start.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Value {
    name: Name,
    at: i64,
}

impl From<Name> for Value {
    fn from(name: Name) -> Self {
        Value { name, at: 0 }
    }
}

/// `note` is set only where `filled` takes just memory and length: then it takes the windows first.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct Found {
    pub filled: usize,
    pub note: Option<usize>,
}

#[derive(PartialEq, Eq)]
enum Step {
    Next,
    Call(i64),
    CallThrough,
    Return,
}

#[derive(Default)]
struct Operand {
    is_reg: bool,
    rip: bool,
    indexed: bool,
    reg: usize,
    rm: usize,
    disp: i64,
}

const RCX: usize = 1;
const RDX: usize = 2;
const RSP: usize = 4;
const R8: usize = 8;

struct Walk<'a, S: Fn(usize) -> Name> {
    code: &'a [u8],
    at: usize,
    slot: S,
    pc: usize,
    reg: [Value; 16],
    kept: Vec<(i64, Value)>,
    looked: Name,
    memory_checked: bool,
    length_checked: bool,
    one_exit: bool,
    leaves: Option<i64>,
}

impl<'a, S: Fn(usize) -> Name> Walk<'a, S> {
    fn new(code: &'a [u8], at: usize, slot: S) -> Self {
        let mut reg = [Value::default(); 16];
        reg[RSP] = Name::Stack.into();
        Walk {
            code, at, slot, pc: 0, reg, kept: Vec::new(), looked: Name::Unknown, memory_checked: false,
            length_checked: false, one_exit: true, leaves: None,
        }
    }

    fn on_stack(&self, at: i64) -> Value {
        self.kept.iter().find(|k| k.0 == at).map_or(Value::default(), |k| k.1)
    }

    fn keep(&mut self, at: i64, v: Value, bytes: i64) {
        self.kept.retain(|k| k.0 + 8 <= at || at + bytes <= k.0);
        if bytes == 8 && v.name != Name::Unknown && self.kept.len() < 32 {
            self.kept.push((at, v));
        }
    }

    /// A write anywhere but to its own stack is not the callback this looks for.
    fn store(&mut self, o: &Operand, v: Value, bytes: i64) -> Option<()> {
        if o.indexed || o.rip || self.reg[o.rm].name != Name::Stack {
            return None;
        }
        self.keep(self.reg[o.rm].at + o.disp, v, bytes);
        Some(())
    }

    fn load(&self, o: &Operand, bytes: i64, next: usize) -> Value {
        if o.indexed {
            return Value::default();
        }
        if o.rip {
            let to = next.wrapping_add_signed(o.disp as isize);
            return if bytes == 8 { (self.slot)(self.at.wrapping_add(to)).into() } else { Value::default() };
        }
        let from = self.reg[o.rm];
        match (from.name, o.disp, bytes) {
            (Name::Stack, d, 8) => self.on_stack(from.at + d),
            (Name::Owner, 32, 8) => Name::Copy.into(),
            (Name::Copy, 32, 8) => Name::Buffer.into(),
            (Name::Buffer, 24, 8) => Name::Memory.into(),
            (Name::Buffer, 8, 4) => Name::Count.into(),
            (Name::Buffer, 12, 2 | 4) => Name::Kind.into(),
            (Name::SlotA, 0, 8) => Name::WindowA.into(),
            (Name::SlotSize, 0, 8) => Name::WindowSize.into(),
            (Name::SlotB, 0, 8) => Name::WindowB.into(),
            _ => Value::default(),
        }
    }

    fn byte(&self, p: &mut usize) -> Option<u8> {
        let b = *self.code.get(*p)?;
        *p += 1;
        Some(b)
    }

    fn number(&self, p: &mut usize, bytes: usize) -> Option<i64> {
        let b = self.code.get(*p..*p + bytes)?;
        *p += bytes;
        Some(match bytes {
            0 => 0,
            1 => i64::from(b[0] as i8),
            _ => i64::from(i32::from_le_bytes(b.try_into().ok()?)),
        })
    }

    fn operand(&self, p: &mut usize, rex: u8) -> Option<Operand> {
        let m = self.byte(p)?;
        let mode = m >> 6;
        let mut o = Operand {
            reg: usize::from((m >> 3 & 7) | (rex & 4) << 1),
            rm: usize::from((m & 7) | (rex & 1) << 3),
            ..Operand::default()
        };
        if mode == 3 {
            o.is_reg = true;
            return Some(o);
        }
        if m & 7 == 4 {
            let s = self.byte(p)?;
            if s & 7 == 5 && mode == 0 {
                return None;
            }
            o.rm = usize::from((s & 7) | (rex & 1) << 3);
            o.indexed = ((s >> 3 & 7) | (rex & 2) << 2) != 4;
        } else if m & 7 == 5 && mode == 0 {
            o.rip = true;
        }
        let bytes = if mode == 1 { 1 } else if mode == 2 || o.rip { 4 } else { 0 };
        o.disp = self.number(p, bytes)?;
        Some(o)
    }

    fn go(&mut self, p: usize) -> Option<Step> {
        self.pc = p;
        (self.reg[RSP].name == Name::Stack).then_some(Step::Next)
    }

    /// Forward only, so this always ends.
    fn leave(&mut self, p: usize, by: i64) -> Option<Step> {
        let to = p.checked_add(usize::try_from(by).ok()?)?;
        if to >= self.code.len() { None } else { self.go(to) }
    }

    /// A branch on "is it zero": this follows the way where there is a buffer with something in it.
    fn branch(&mut self, p: usize, by: i64, if_zero: bool) -> Option<Step> {
        match self.looked {
            Name::Copy | Name::Buffer => {}
            Name::Memory | Name::Length => {
                let to = if if_zero { p as i64 + by } else { p as i64 };
                if self.leaves.is_some_and(|l| l != to) {
                    self.one_exit = false;
                }
                self.leaves = Some(to);
                if self.looked == Name::Memory {
                    self.memory_checked = true;
                } else {
                    self.length_checked = true;
                }
            }
            _ => return None,
        }
        if if_zero { self.go(p) } else { self.leave(p, by) }
    }

    fn step(&mut self) -> Option<Step> {
        /// What is left of a value in the low half of a register: the ones that fit there.
        fn low(v: Value) -> Value {
            if matches!(v.name, Name::Zero | Name::Count | Name::Kind | Name::Stride) { v } else { Value::default() }
        }
        fn masked(v: Value, with: i64) -> Value {
            if v.name == Name::Kind && with == 0xFFF { Name::Stride.into() } else { Value::default() }
        }

        let mut p = self.pc;
        let word = self.code.get(p) == Some(&0x66);
        p += usize::from(word);
        let mut rex = 0;
        if self.code.get(p).is_some_and(|b| b & 0xF0 == 0x40) {
            rex = self.byte(&mut p)?;
        }
        let wide = rex & 8 != 0;
        let size = if wide { 8 } else { 4 };
        let op = self.byte(&mut p)?;
        if op == 0x0F {
            let second = self.byte(&mut p)?;
            if second == 0x1F {
                self.operand(&mut p, rex)?;
                return self.go(p);
            }
            if word {
                return None;
            }
            match second {
                0x84 | 0x85 => {
                    let by = self.number(&mut p, 4)?;
                    return self.branch(p, by, second == 0x84);
                }
                0xB7 => {
                    let o = self.operand(&mut p, rex)?;
                    self.reg[o.reg] = if !o.is_reg {
                        self.load(&o, 2, p)
                    } else if self.reg[o.rm].name == Name::Kind {
                        self.reg[o.rm]
                    } else {
                        Value::default()
                    };
                }
                0xAF => {
                    let o = self.operand(&mut p, rex)?;
                    let a = self.reg[o.reg].name;
                    let b = if o.is_reg { self.reg[o.rm].name } else { Name::Unknown };
                    let both = matches!((a, b), (Name::Count, Name::Stride) | (Name::Stride, Name::Count));
                    self.reg[o.reg] = if wide && both { Name::Length.into() } else { Value::default() };
                    self.looked = Name::Unknown;
                }
                0x10 | 0x28 => {
                    self.operand(&mut p, rex)?;
                }
                0x11 | 0x29 => {
                    let o = self.operand(&mut p, rex)?;
                    if !o.is_reg {
                        self.store(&o, Value::default(), 16)?;
                    }
                }
                _ => return None,
            }
            return self.go(p);
        }
        if op == 0x90 {
            return self.go(p);
        }
        if word {
            return None;
        }
        match op {
            0x50..=0x5F => {
                let r = usize::from((op & 7) | (rex & 1) << 3);
                if r == RSP {
                    return None;
                }
                if op < 0x58 {
                    self.reg[RSP].at -= 8;
                    self.keep(self.reg[RSP].at, self.reg[r], 8);
                } else {
                    self.reg[r] = self.on_stack(self.reg[RSP].at);
                    self.reg[RSP].at += 8;
                }
            }
            0xB8..=0xBF => {
                self.reg[usize::from((op & 7) | (rex & 1) << 3)] = Value::default();
                p += if wide { 8 } else { 4 };
                if p > self.code.len() {
                    return None;
                }
            }
            0x89 => {
                let o = self.operand(&mut p, rex)?;
                let v = self.reg[o.reg];
                if o.is_reg {
                    self.reg[o.rm] = if wide { v } else { low(v) };
                } else {
                    self.store(&o, v, size)?;
                }
            }
            0x8B => {
                let o = self.operand(&mut p, rex)?;
                self.reg[o.reg] = if !o.is_reg {
                    self.load(&o, size, p)
                } else if wide {
                    self.reg[o.rm]
                } else {
                    low(self.reg[o.rm])
                };
            }
            0x8D => {
                let o = self.operand(&mut p, rex)?;
                if o.is_reg {
                    return None;
                }
                let from = if o.rip || o.indexed || !wide { Value::default() } else { self.reg[o.rm] };
                self.reg[o.reg] = if from.name == Name::Stack {
                    Value { name: Name::Stack, at: from.at + o.disp }
                } else {
                    Value::default()
                };
            }
            0x85 => {
                let o = self.operand(&mut p, rex)?;
                self.looked = if o.is_reg && o.rm == o.reg && wide { self.reg[o.rm].name } else { Name::Unknown };
            }
            0x31 | 0x33 => {
                let o = self.operand(&mut p, rex)?;
                if !o.is_reg {
                    return None;
                }
                let to = if op == 0x31 { o.rm } else { o.reg };
                self.reg[to] = if o.rm == o.reg { Name::Zero.into() } else { Value::default() };
                self.looked = Name::Unknown;
            }
            0x25 => {
                let by = self.number(&mut p, 4)?;
                self.reg[0] = masked(self.reg[0], by);
                self.looked = Name::Unknown;
            }
            0x81 | 0x83 => {
                let o = self.operand(&mut p, rex)?;
                let by = self.number(&mut p, if op == 0x81 { 4 } else { 1 })?;
                self.looked = Name::Unknown;
                let what = o.reg & 7;
                if what != 7 {
                    if !o.is_reg || !matches!(what, 0 | 4 | 5) {
                        return None;
                    }
                    let v = self.reg[o.rm];
                    self.reg[o.rm] = if what == 4 {
                        masked(v, by)
                    } else if wide && v.name == Name::Stack && (0..=0x1_0000).contains(&by) {
                        Value { name: Name::Stack, at: if what == 5 { v.at - by } else { v.at + by } }
                    } else {
                        Value::default()
                    };
                }
            }
            0xC7 => {
                let o = self.operand(&mut p, rex)?;
                if o.reg & 7 != 0 {
                    return None;
                }
                let v = self.number(&mut p, 4)?;
                if o.is_reg {
                    self.reg[o.rm] = if v == 0 { Name::Zero.into() } else { Value::default() };
                } else {
                    self.store(&o, Value::default(), size)?;
                }
            }
            0x74 | 0x75 => {
                let by = self.number(&mut p, 1)?;
                return self.branch(p, by, op == 0x74);
            }
            0xEB | 0xE9 => {
                let by = self.number(&mut p, if op == 0xEB { 1 } else { 4 })?;
                return self.leave(p, by);
            }
            0xE8 => {
                let by = self.number(&mut p, 4)?;
                self.go(p)?;
                return Some(Step::Call(p as i64 + by));
            }
            0xFF => {
                let o = self.operand(&mut p, rex)?;
                if o.reg & 7 != 2 {
                    return None;
                }
                self.go(p)?;
                return Some(Step::CallThrough);
            }
            0xC3 => return (self.reg[RSP] == Name::Stack.into()).then_some(Step::Return),
            _ => return None,
        }
        self.go(p)
    }

    /// What a function it called may change.
    fn called(&mut self) {
        for r in [0, 1, 2, 8, 9, 10, 11] {
            self.reg[r] = Value::default();
        }
        self.looked = Name::Unknown;
    }

    fn windows(&self, v: Value) -> bool {
        v.name == Name::Stack
            && self.on_stack(v.at).name == Name::WindowA
            && self.on_stack(v.at + 8).name == Name::WindowSize
            && self.on_stack(v.at + 16).name == Name::WindowB
    }
}

/// The callback's `code`, as it is at `at`. `slot(address)` says which window global the pointer there names.
pub(crate) fn follow_callback(code: &[u8], at: usize, slot: impl Fn(usize) -> Name) -> Option<Found> {
    let mut w = Walk::new(code, at, slot);
    w.reg[RCX] = Name::Owner.into();
    let mut filled_by_game = false;
    let mut filled = None;
    let mut note = None;
    for _ in 0..128 {
        let (a, b, c) = (w.reg[RCX], w.reg[RDX].name, w.reg[R8].name);
        match w.step()? {
            Step::Next => {}
            // The game's own function comes first, with what the game handed in.
            Step::CallThrough => {
                if filled_by_game || a.name != Name::Owner {
                    return None;
                }
                filled_by_game = true;
                w.called();
            }
            Step::Call(to) => {
                if !filled_by_game || filled.is_some() {
                    return None;
                }
                let to = Some(at.wrapping_add_signed(to as isize));
                if w.windows(a) && note.is_none() {
                    if b == Name::Memory && c == Name::Length {
                        filled = to;
                    } else {
                        note = to;
                    }
                } else if note.is_some()
                    && a.name == Name::Memory
                    && b == Name::Length
                    && w.memory_checked
                    && w.length_checked
                {
                    filled = to;
                } else {
                    return None;
                }
                w.called();
            }
            Step::Return => return filled.map(|filled| Found { filled, note }),
        }
    }
    None
}

/// The function found: it does nothing before it has left for an empty range. `with_windows`: all three are handed to
/// it, and both checks leave to the same place.
pub(crate) fn leaves_for_nothing(code: &[u8], with_windows: bool) -> bool {
    let mut w = Walk::new(code, 0, |_| Name::Unknown);
    let given: &[Name] =
        if with_windows { &[Name::Windows, Name::Memory, Name::Length] } else { &[Name::Memory, Name::Length] };
    for (r, n) in [RCX, RDX, R8].into_iter().zip(given) {
        w.reg[r] = (*n).into();
    }
    for _ in 0..64 {
        if w.step() != Some(Step::Next) {
            return false;
        }
        if w.length_checked && (w.memory_checked || !with_windows) {
            return w.one_exit;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a runner's callback compiles to: the game's function, the three window globals onto the stack, the call.
    fn callback() -> Vec<u8> {
        let mut c: Vec<u8> = vec![
            0x56, 0x57, 0x48, 0x83, 0xEC, 0x48, // push rsi, rdi; sub rsp, 0x48
            0x48, 0x89, 0xCF, // mov rdi, rcx
            0x48, 0x8B, 0x05, 0, 0, 0, 0, 0xFF, 0xD0, // mov rax, [rip]; call rax
            0x48, 0x89, 0xC6, // mov rsi, rax
            0x48, 0x8B, 0x47, 0x20, 0x48, 0x85, 0xC0, 0x74, 0x22, // rax = owner+32, leave if none
            0x48, 0x8B, 0x40, 0x20, 0x48, 0x85, 0xC0, 0x74, 0x19, // rax = copy+32, leave if none
            0x8B, 0x48, 0x08, 0x44, 0x0F, 0xB7, 0x40, 0x0C, // ecx = count, r8d = kind
            0x41, 0x81, 0xE0, 0xFF, 0x0F, 0, 0, // and r8d, 0xfff
            0x4C, 0x0F, 0xAF, 0xC1, 0x48, 0x8B, 0x50, 0x18, // imul r8, rcx; rdx = memory
            0xEB, 0x05, 0x45, 0x31, 0xC0, 0x31, 0xD2, // jmp over; r8 = rdx = 0
        ];
        for (n, reg) in [(0u32, 0x05u8), (1, 0x0D), (2, 0x15)] {
            // rax, rcx = [rip+slot]; rax, rcx = [it]; to the stack. The third goes through r9.
            let rex = if n == 2 { 0x4C } else { 0x48 };
            let modrm = if n == 2 { 0x0D } else { reg };
            let from = c.len() as u32 + 7;
            c.extend([rex, 0x8B, modrm]);
            c.extend((0x1000 + 8 * n - from).to_le_bytes());
            c.extend(match n {
                0 => [0x48, 0x8B, 0x00, 0x48, 0x89, 0x44, 0x24, 0x28],
                1 => [0x48, 0x8B, 0x09, 0x48, 0x89, 0x4C, 0x24, 0x30],
                _ => [0x4D, 0x8B, 0x09, 0x4C, 0x89, 0x4C, 0x24, 0x38],
            });
        }
        c.extend([0x48, 0x8D, 0x4C, 0x24, 0x28, 0xE8]); // lea rcx, [rsp+0x28]; call filled
        let from = c.len() as u32 + 4;
        c.extend((0x2000 - from).to_le_bytes());
        c.extend([0x90, 0x48, 0x89, 0xF0, 0x48, 0x83, 0xC4, 0x48, 0x5F, 0x5E, 0xC3]);
        c
    }

    fn slot(at: usize) -> Name {
        match at {
            0x41000 => Name::SlotA,
            0x41008 => Name::SlotSize,
            0x41010 => Name::SlotB,
            _ => Name::Unknown,
        }
    }

    #[test]
    fn finds_the_call_that_gets_the_range() {
        assert_eq!(follow_callback(&callback(), 0x40000, slot), Some(Found { filled: 0x42000, note: None }));
    }

    #[test]
    fn anything_else_ends_the_search() {
        let good = callback();
        assert_eq!(follow_callback(&good, 0x40000, |_| Name::Unknown), None);
        assert_eq!(follow_callback(&good[..good.len() - 1], 0x40000, slot), None);
        // Another field than the buffer's memory, another mask than the stride's, a write outside its stack.
        for (at, byte) in [(58, 0x10), (48, 0xFE)] {
            let mut bad = good.clone();
            assert_ne!(bad[at], byte);
            bad[at] = byte;
            assert_eq!(follow_callback(&bad, 0x40000, slot), None, "byte {at}");
        }
        for at in 0..good.len() {
            let mut bad = good.clone();
            bad[at] = 0xCC;
            follow_callback(&bad, 0x40000, slot);
        }
    }

    #[test]
    fn the_function_must_leave_for_nothing_first() {
        // test rdx, rdx; jz +0x10; test r8, r8; jz +0x0b
        let ok = [0x48, 0x85, 0xD2, 0x74, 0x10, 0x4D, 0x85, 0xC0, 0x74, 0x0B];
        assert!(leaves_for_nothing(&ok, true));
        let mut two_exits = ok;
        two_exits[9] = 0x0C;
        assert!(!leaves_for_nothing(&two_exits, true));
        assert!(!leaves_for_nothing(&[0x89, 0x11, 0x48, 0x85, 0xD2], true));
    }
}
