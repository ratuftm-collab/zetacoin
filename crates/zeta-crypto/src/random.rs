//! Secure random byte generation using the OS CSPRNG.

use rand::rngs::OsRng;
use rand::RngCore;

/// RandomSource provides secure random bytes from the OS CSPRNG.
pub struct RandomSource;

impl RandomSource {
    /// Fill a new `Vec<u8>` with `len` cryptographically secure random bytes.
    pub fn random_bytes(len: usize) -> Vec<u8> {
        let mut buf = vec![0u8; len];
        let mut rng = OsRng;
        rng.fill_bytes(&mut buf);
        buf
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_length() {
        let b = RandomSource::random_bytes(16);
        assert_eq!(b.len(), 16);
    }

    #[test]
    fn random_uniqueness() {
        let mut seen = std::collections::HashSet::new();
        for _ in 0..128 {
            let b = RandomSource::random_bytes(16);
            assert!(seen.insert(b));
        }
    }
}
