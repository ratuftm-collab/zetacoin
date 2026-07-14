//! Protocol version type.

use core::fmt;

/// ProtocolVersion is a small wrapper around u32 to avoid leaking primitives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProtocolVersion(u32);

impl ProtocolVersion {
    /// Create a new ProtocolVersion.
    pub fn new(v: u32) -> Self {
        ProtocolVersion(v)
    }

    /// Access the inner value.
    pub fn value(&self) -> u32 {
        self.0
    }
}

impl fmt::Display for ProtocolVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "v{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_display() {
        let v = ProtocolVersion::new(1);
        assert_eq!(format!("{}", v), "v1");
    }
}
