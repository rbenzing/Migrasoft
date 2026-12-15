//! The Windows calls behind the app: drives, the signed-in account, network
//! addresses, system settings, restarting as administrator, and snapshots.
#![deny(unsafe_op_in_unsafe_fn)]

#[cfg(windows)]
pub mod attributes;
pub mod drives;
pub mod elevate;
pub mod local_time;
pub mod snapshot;

#[cfg(windows)]
pub mod network;
#[cfg(windows)]
mod token;
#[cfg(windows)]
pub use token::{CurrentIdentity, current_identity};
#[cfg(windows)]
pub mod user_preferences;

/// Deterministic generator for the parser robustness tests: no dependency, and the same inputs on every run.
/// The parsers it tests read what Windows returns, so it is only built there.
#[cfg(all(test, windows))]
mod fuzz {
    pub struct Rng(u64);
    impl Rng {
        pub fn new(seed: u64) -> Self {
            Rng(seed | 1)
        }
        pub fn next_u64(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }
        pub fn below(&mut self, n: usize) -> usize {
            (self.next_u64() % n as u64) as usize
        }
        pub fn bytes(&mut self, len: usize) -> Vec<u8> {
            (0..len).map(|_| self.next_u64() as u8).collect()
        }
        /// A few random edits of a valid input: bit flip, overwrite, insert, delete, truncate or an extreme 32-bit field.
        pub fn mutate(&mut self, valid: &[u8]) -> Vec<u8> {
            let mut v = valid.to_vec();
            for _ in 0..=self.below(4) {
                if v.is_empty() {
                    v.push(self.next_u64() as u8);
                    continue;
                }
                let at = self.below(v.len());
                match self.below(6) {
                    0 => v[at] ^= 1u8 << self.below(8),
                    1 => v[at] = self.next_u64() as u8,
                    2 => v.insert(at, self.next_u64() as u8),
                    3 => {
                        v.remove(at);
                    }
                    4 => v.truncate(at),
                    _ => {
                        let word = [0u32, 1, 7, 8, 0xffff, i32::MAX as u32, u32::MAX]
                            [self.below(7)]
                        .to_le_bytes();
                        for (k, byte) in word.iter().enumerate() {
                            if let Some(slot) = v.get_mut(at + k) {
                                *slot = *byte;
                            }
                        }
                    }
                }
            }
            v
        }
    }
}
