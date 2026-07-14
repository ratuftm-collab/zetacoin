//! Strongly-typed amount type.

use core::fmt;
use std::convert::TryFrom;

use crate::constants::{MAX_SUPPLY_UNITS, UNITS_PER_COIN};
use crate::error::ZetaError;
use crate::result::Result;

/// Amount is a wrapper around the smallest base unit (the SMALLEST_UNIT).
/// This type prevents mixing raw integers in public APIs and centralizes
/// unit conversions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Amount(u64);

impl Amount {
    /// Create a new Amount from smallest units.
    ///
    /// Validates that the amount does not exceed MAX_SUPPLY expressed in
    /// smallest units.
    pub fn new(units: u64) -> Result<Self> {
        if (units as u128) > MAX_SUPPLY_UNITS {
            return Err(ZetaError::InvalidAmount("exceeds max supply".into()));
        }
        Ok(Amount(units))
    }

    /// Return the underlying units (smallest indivisible units).
    pub fn as_u64(&self) -> u64 {
        self.0
    }

    /// Create an Amount representing whole coins.
    pub fn from_coins(coins: u64) -> Result<Self> {
        let units = (coins as u128)
            .checked_mul(UNITS_PER_COIN as u128)
            .ok_or_else(|| ZetaError::InvalidAmount("coin multiplication overflow".into()))?;
        // units fits within u64? Keep using u128 for safety when checking above
        if units > u64::MAX as u128 {
            return Err(ZetaError::InvalidAmount("amount overflow".into()));
        }
        Amount::new(units as u64)
    }
}

impl fmt::Display for Amount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} units", self.0)
    }
}

impl TryFrom<u64> for Amount {
    type Error = ZetaError;

    fn try_from(value: u64) -> std::result::Result<Self, Self::Error> {
        Amount::new(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amount_new_and_display() {
        let a = Amount::new(1234).unwrap();
        assert_eq!(a.as_u64(), 1234);
        assert_eq!(format!("{}", a), "1234 units");
    }

    #[test]
    fn amount_from_coins() {
        let a = Amount::from_coins(2).unwrap();
        assert_eq!(a.as_u64(), 2 * crate::constants::UNITS_PER_COIN);
    }
}
