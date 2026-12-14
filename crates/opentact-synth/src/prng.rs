//! Lightweight deterministic `xorshift32` PRNG for procedural surface grain synthesis.

/// Deterministic 32-bit Xorshift pseudo-random number generator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Xorshift32 {
    state: u32,
}

impl Xorshift32 {
    /// Default non-zero seed (`"TACT"` in ASCII).
    pub const DEFAULT_SEED: u32 = 0x5441_4354;

    /// Creates a new `Xorshift32` generator. Zero seeds fall back to [`Self::DEFAULT_SEED`].
    #[inline]
    pub const fn new(seed: u32) -> Self {
        Self {
            state: if seed == 0 { Self::DEFAULT_SEED } else { seed },
        }
    }

    /// Returns the internal 32-bit PRNG state word for deterministic snapshots.
    #[inline]
    pub const fn state(&self) -> u32 {
        self.state
    }

    /// Generates the next pseudo-random `u32` sample.
    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        x
    }

    /// Generates a uniform `f32` in `[0.0, 1.0)`.
    #[inline]
    pub fn next_unit_f32(&mut self) -> f32 {
        // Use top 24 bits to match IEEE-754 f32 mantissa precision cleanly.
        let top24 = self.next_u32() >> 8;
        (top24 as f32) / 16_777_216.0
    }

    /// Generates a zero-mean bipolar `f32` in `[-1.0, 1.0]`.
    #[inline]
    pub fn next_bipolar_f32(&mut self) -> f32 {
        self.next_unit_f32() * 2.0 - 1.0
    }
}
