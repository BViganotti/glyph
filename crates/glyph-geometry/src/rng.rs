//! A small deterministic PRNG used by property tests, fuzzing and demos.
//!
//! The algorithm is xorshift64*, chosen because it is compact, deterministic
//! and adequate for generating test inputs. It is not cryptographic and is
//! never used for tokens.

/// Deterministic pseudo-random number generator.
#[derive(Clone, Debug)]
pub struct GlyphRng {
    state: u64,
}

impl GlyphRng {
    /// Create a generator. A zero seed is remapped so the stream never sticks.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x9e37_79b9_7f4a_7c15
            } else {
                seed
            },
        }
    }

    #[must_use]
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    #[must_use]
    pub fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    /// Uniform in `[0, 1)`.
    #[must_use]
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Uniform in `[low, high]`, inclusive. Panics only if `low > high`, which
    /// is a programming error in test code rather than untrusted input.
    #[must_use]
    pub fn range_i32(&mut self, low: i32, high: i32) -> i32 {
        assert!(low <= high, "range requires low <= high");
        let span = (high as i64 - low as i64 + 1) as u64;
        low + (self.next_u64() % span) as i32
    }

    #[must_use]
    pub fn range_usize(&mut self, low: usize, high: usize) -> usize {
        assert!(low <= high, "range requires low <= high");
        let span = (high - low + 1) as u64;
        low + (self.next_u64() % span) as usize
    }

    #[must_use]
    pub fn chance(&mut self, numerator: u32, denominator: u32) -> bool {
        debug_assert!(denominator > 0 && numerator <= denominator);
        self.next_u32() % denominator < numerator
    }

    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        if items.len() < 2 {
            return;
        }
        for i in (1..items.len()).rev() {
            let j = self.next_u64() as usize % (i + 1);
            items.swap(i, j);
        }
    }

    #[must_use]
    pub fn state(&self) -> u64 {
        self.state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_for_same_seed() {
        let mut a = GlyphRng::new(42);
        let mut b = GlyphRng::new(42);
        for _ in 0..100 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }

    #[test]
    fn different_seeds_diverge() {
        let mut a = GlyphRng::new(1);
        let mut b = GlyphRng::new(2);
        assert_ne!(a.next_u64(), b.next_u64());
    }

    #[test]
    fn zero_seed_is_remapped() {
        let mut rng = GlyphRng::new(0);
        assert_ne!(rng.next_u64(), 0);
    }

    #[test]
    fn float_range_is_bounded() {
        let mut rng = GlyphRng::new(7);
        for _ in 0..10_000 {
            let value = rng.next_f64();
            assert!((0.0..1.0).contains(&value));
        }
    }

    #[test]
    fn shuffle_preserves_multiset() {
        let mut rng = GlyphRng::new(9);
        let mut values = [1, 2, 3, 4, 5, 6];
        rng.shuffle(&mut values);
        values.sort_unstable();
        assert_eq!(values, [1, 2, 3, 4, 5, 6]);
    }
}
