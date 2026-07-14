//! Global protocol constants for Zeta Coin.
//!
//! Notes:
//! - MAX_SUPPLY is expressed in whole coins (not smallest units) to make the
//!   supply policy explicit and human-readable. Internal checks that operate
//!   on the smallest indivisible units should multiply by UNITS_PER_COIN.
//! - SMALLEST_UNIT represents the indivisible currency unit and is defined as
//!   an integer. This allows future protocol changes without introducing
//!   floating-point arithmetic.

/// Smallest indivisible currency unit.
///
/// This value represents one indivisible unit of currency (the atom). It is
/// intentionally set to 1 as a semantic constant — the numerical scaling
/// between coins and this unit is provided by `UNITS_PER_COIN`.
pub const SMALLEST_UNIT: u64 = 1;

/// Number of smallest units that make up one Zeta Coin.
///
/// Chosen to allow fractional coins down to 8 decimal places, facilitating
/// microtransactions and bookkeeping precision. This choice balances
/// user-facing precision and integer-only arithmetic. Future protocol
/// revisions can change this value; public APIs use `Amount` to avoid
/// exposing raw integers.
pub const UNITS_PER_COIN: u64 = 100_000_000;

/// Maximum total supply expressed in whole coins (not smallest units).
///
/// Official Zeta Coin protocol maximum supply.
pub const MAX_SUPPLY: u64 = 10_000_000;

/// Convenience: maximum supply expressed in smallest units. Use this when
/// comparing against Amount's inner unit representation.
pub const MAX_SUPPLY_UNITS: u128 = (MAX_SUPPLY as u128) * (UNITS_PER_COIN as u128);

/// Network magic value for mainnet
pub const NETWORK_MAGIC_MAINNET: u32 = 0x5E7A_0001;

/// Network magic value for testnet
pub const NETWORK_MAGIC_TESTNET: u32 = 0x5E7A_0002;

/// Network magic value for devnet
pub const NETWORK_MAGIC_DEVNET: u32 = 0x5E7A_0003;

/// Genesis block height
pub const GENESIS_HEIGHT: u64 = 0;

/// Maximum block size in bytes (protocol limit)
pub const MAX_BLOCK_SIZE: usize = 2 * 1024 * 1024; // 2 MiB

/// Maximum transaction size in bytes (protocol limit)
pub const MAX_TRANSACTION_SIZE: usize = 100 * 1024; // 100 KiB
