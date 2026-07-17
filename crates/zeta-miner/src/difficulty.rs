use std::fmt;
use zeta_common::hash::Hash256;

/// Compact representation of a target threshold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompactTarget(pub u32);

impl CompactTarget {
    /// Convert the compact representation into a 256-bit target.
    pub fn to_target(&self) -> [u8; 32] {
        let exponent = ((self.0 >> 24) & 0xff) as usize;
        let mantissa = self.0 & 0x007fffff;
        let mut target = [0u8; 32];

        if exponent <= 3 {
            let value = mantissa >> (8 * (3 - exponent));
            target[28..32].copy_from_slice(&value.to_be_bytes());
        } else {
            let start = 32usize.saturating_sub(exponent);
            if start < 32 {
                let bytes = mantissa.to_be_bytes();
                let end = (start + 3).min(32);
                target[start..end].copy_from_slice(&bytes[(4 - (end - start))..]);
            }
        }

        target
    }

    /// Check whether a hash satisfies this compact target.
    pub fn is_valid_hash(&self, hash: &Hash256) -> bool {
        let target = self.to_target();
        hash.as_bytes() <= &target
    }

    /// Convert a 256-bit target back into compact form.
    pub fn from_target(target: &[u8; 32]) -> Self {
        let mut exponent = 32;
        while exponent > 0 && target[32 - exponent] == 0 {
            exponent -= 1;
        }
        if exponent == 0 {
            return CompactTarget(0);
        }

        let mut mantissa = [0u8; 4];
        let mut mantissa_bytes = [0u8; 3];
        if exponent <= 3 {
            let start = 3 - exponent;
            mantissa_bytes[start..].copy_from_slice(&target[32 - exponent..]);
        } else {
            let start = 32usize.saturating_sub(exponent);
            let length = std::cmp::min(3, target.len().saturating_sub(start));
            mantissa_bytes[..length].copy_from_slice(&target[start..start + length]);
        }
        mantissa[1..4].copy_from_slice(&mantissa_bytes);

        let mut compact = u32::from_be_bytes(mantissa);
        if compact & 0x00800000 != 0 {
            compact >>= 8;
            exponent += 1;
        }
        CompactTarget(((exponent as u32) << 24) | (compact & 0x007fffff))
    }
}

impl fmt::Display for CompactTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "0x{:08x}", self.0)
    }
}

/// Difficulty adjustment engine.
pub struct DifficultyAdjustment;

impl DifficultyAdjustment {
    /// Create a new target from compact bits.
    pub fn target_from_bits(bits: u32) -> [u8; 32] {
        CompactTarget(bits).to_target()
    }

    /// Compute compact bits from a target.
    pub fn bits_from_target(target: &[u8; 32]) -> u32 {
        CompactTarget::from_target(target).0
    }

    /// Evaluate work represented by the target.
    pub fn work_from_target(target: &[u8; 32]) -> u128 {
        let mut work = 0u128;
        for byte in target.iter().take(16) {
            work = (work << 8) | (*byte as u128);
        }
        work
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zeta_common::hash::Hash256;

    #[test]
    fn compact_target_round_trips_to_equivalent_target() {
        let bits = 0x1d00ffff;
        let target = CompactTarget(bits).to_target();
        let round_trip = CompactTarget::from_target(&target);
        assert_eq!(CompactTarget(round_trip.0).to_target(), target);
    }

    #[test]
    fn compact_target_accepts_zero_hash_for_max_target() {
        let bits = 0x2100ffff;
        let target = CompactTarget(bits);
        let hash = Hash256::from([0u8; 32]);
        assert!(target.is_valid_hash(&hash));
    }
}
