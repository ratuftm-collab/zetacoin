//! Block height wrapper type.

use core::fmt;

/// BlockHeight is a strongly-typed wrapper around a u64.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockHeight(u64);

impl BlockHeight {
    /// Create a new BlockHeight.
    pub fn new(h: u64) -> Self {
        BlockHeight(h)
    }

    /// Access the inner value.
    pub fn as_u64(&self) -> u64 {
        self.0
    }
}

impl fmt::Display for BlockHeight {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn height_display() {
        let h = BlockHeight::new(42);
        assert_eq!(format!("{}", h), "42");
    }
}
