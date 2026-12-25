//! Tiny deterministic generator for tests and demos.
use crate::math::{V3, v3};

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn u(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 32) as u32
    }
    pub fn f(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * (self.u() as f32 / u32::MAX as f32)
    }
    pub fn v3(&mut self, r: f32) -> V3 {
        v3(self.f(-r, r), self.f(-r, r), self.f(-r, r))
    }
}
