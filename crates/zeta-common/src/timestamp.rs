//! Timestamp wrapper type.

use core::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

/// Timestamp represented as seconds since UNIX epoch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(u64);

impl Timestamp {
    /// Create timestamp from seconds since epoch.
    pub fn from_secs(secs: u64) -> Self {
        Timestamp(secs)
    }

    /// Create timestamp for 'now'.
    pub fn now() -> Self {
        match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(d) => Timestamp(d.as_secs()),
            Err(_) => Timestamp(0),
        }
    }

    /// Create a Timestamp from a SystemTime instance.
    ///
    /// Returns `None` if the provided SystemTime is before the UNIX epoch.
    pub fn from_system_time(t: SystemTime) -> Option<Self> {
        match t.duration_since(UNIX_EPOCH) {
            Ok(d) => Some(Timestamp(d.as_secs())),
            Err(_) => None,
        }
    }

    /// Convert into a SystemTime corresponding to this timestamp.
    pub fn to_system_time(&self) -> SystemTime {
        UNIX_EPOCH + std::time::Duration::from_secs(self.0)
    }

    /// Access the inner seconds value.
    pub fn as_secs(&self) -> u64 {
        self.0
    }

    /// Create a Timestamp from a Duration since UNIX epoch.
    pub fn from_duration_since_epoch(d: std::time::Duration) -> Self {
        Timestamp(d.as_secs())
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamp_now_and_display() {
        let t = Timestamp::now();
        // formatting should match inner seconds value
        assert_eq!(format!("{}", t), t.as_secs().to_string());
    }
}
