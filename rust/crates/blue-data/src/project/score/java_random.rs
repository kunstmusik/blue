//! Java-compatible random draws used for deterministic score generation.
pub(super) struct JavaRandom(u64);

impl JavaRandom {
    pub(super) fn seeded(seed: i64) -> Self {
        Self::from_state(seed as u64 ^ 0x5deece66d)
    }

    pub(super) fn from_state(state: u64) -> Self {
        Self(state)
    }

    fn bits(&mut self, count: u32) -> u64 {
        self.0 = self.0.wrapping_mul(0x5deece66d).wrapping_add(11) & ((1 << 48) - 1);
        self.0 >> (48 - count)
    }

    pub(super) fn next_double(&mut self) -> f64 {
        ((self.bits(26) << 27) + self.bits(27)) as f64 / (1u64 << 53) as f64
    }
}
