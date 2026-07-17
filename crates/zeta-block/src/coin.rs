//! Coin represents a single unspent transaction output.
//!
//! A Coin encapsulates all information needed to spend a UTXO:
//! - The amount value
//! - The locking script
//! - The block height where it was created
//! - Whether it's from a coinbase transaction
//! - Whether it has been spent

use zeta_common::amount::Amount;
use zeta_common::height::BlockHeight;
use zeta_common::traits::Serializable;
use zeta_common::ZetaError;

use crate::outpoint::OutPoint;

/// Represents a single unspent transaction output (UTXO).
///
/// # Design
///
/// A Coin stores all the information necessary to validate spending of a UTXO,
/// excluding the signature verification logic itself (which belongs in validation layer).
///
/// # Serialization
///
/// Coins are serialized in deterministic binary format:
/// - outpoint (36 bytes)
/// - amount (8 bytes)
/// - height (8 bytes)
/// - coinbase (1 byte)
/// - spent (1 byte)
/// - script length (4 bytes, big-endian)
/// - script (variable)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Coin {
    /// Reference to this coin (transaction hash + output index)
    pub outpoint: OutPoint,
    /// The amount value in smallest units
    pub amount: Amount,
    /// Block height where this coin was created
    pub height: BlockHeight,
    /// Whether this coin comes from a coinbase transaction
    pub coinbase: bool,
    /// Whether this coin has been spent
    pub spent: bool,
    /// Locking script (authorization/destination)
    pub script: Vec<u8>,
}

impl Coin {
    /// Create a new coin.
    ///
    /// # Arguments
    ///
    /// * `outpoint` - The OutPoint identifying this coin
    /// * `amount` - The value
    /// * `height` - The block height where created
    /// * `coinbase` - Whether from coinbase transaction
    /// * `script` - The locking script
    pub fn new(
        outpoint: OutPoint,
        amount: Amount,
        height: BlockHeight,
        coinbase: bool,
        script: Vec<u8>,
    ) -> Self {
        Self {
            outpoint,
            amount,
            height,
            coinbase,
            spent: false,
            script,
        }
    }

    /// Get the OutPoint reference.
    pub fn outpoint(&self) -> &OutPoint {
        &self.outpoint
    }

    /// Get the amount.
    pub fn amount(&self) -> Amount {
        self.amount
    }

    /// Get the block height.
    pub fn height(&self) -> BlockHeight {
        self.height
    }

    /// Check if this is a coinbase coin.
    pub fn is_coinbase(&self) -> bool {
        self.coinbase
    }

    /// Check if this coin has been spent.
    pub fn is_spent(&self) -> bool {
        self.spent
    }

    /// Mark this coin as spent.
    pub fn mark_spent(&mut self) {
        self.spent = true;
    }

    /// Get the locking script.
    pub fn script(&self) -> &[u8] {
        &self.script
    }

    /// Check if the coin is still unspent.
    pub fn is_unspent(&self) -> bool {
        !self.spent
    }

    /// Get the size in bytes (for weight calculations).
    pub fn size(&self) -> usize {
        let mut size = 0;
        size += 36; // outpoint
        size += 8; // amount
        size += 8; // height
        size += 1; // coinbase flag
        size += 1; // spent flag
        size += 4; // script length
        size += self.script.len();
        size
    }

    /// Validate coin structure.
    ///
    /// This checks basic invariants but does NOT perform:
    /// - Script validation
    /// - Consensus rules
    /// - Signature verification
    pub fn validate(&self) -> Result<(), ZetaError> {
        // Script cannot be empty (must have some authorization rule)
        if self.script.is_empty() {
            return Err(ZetaError::ValidationError(
                "coin script cannot be empty".into(),
            ));
        }

        // Script cannot exceed maximum size (reasonable limit)
        if self.script.len() > 10_000 {
            return Err(ZetaError::ValidationError("coin script too large".into()));
        }

        Ok(())
    }

    /// Convert to canonical bytes representation.
    pub fn to_bytes_internal(&self) -> Result<Vec<u8>, ZetaError> {
        let mut bytes = vec![];

        // Serialize outpoint
        bytes.extend_from_slice(&self.outpoint.to_bytes_internal()?);

        // Serialize amount
        bytes.extend_from_slice(&self.amount.as_u64().to_be_bytes());

        // Serialize height
        bytes.extend_from_slice(&self.height.as_u64().to_be_bytes());

        // Serialize coinbase flag
        bytes.push(if self.coinbase { 1 } else { 0 });

        // Serialize spent flag
        bytes.push(if self.spent { 1 } else { 0 });

        // Serialize script length
        let script_len = self.script.len() as u32;
        bytes.extend_from_slice(&script_len.to_be_bytes());

        // Serialize script
        bytes.extend_from_slice(&self.script);

        Ok(bytes)
    }

    /// Deserialize coin from bytes.
    pub fn from_bytes_internal(bytes: &[u8]) -> Result<Self, ZetaError> {
        if bytes.len() < 58 {
            return Err(ZetaError::SerializationError("coin too short".to_string()));
        }

        let mut offset = 0;

        // Deserialize outpoint
        let outpoint = OutPoint::from_bytes_internal(&bytes[offset..offset + 36])?;
        offset += 36;

        // Deserialize amount
        let amount_bytes: [u8; 8] = bytes[offset..offset + 8]
            .try_into()
            .map_err(|_| ZetaError::SerializationError("invalid amount".to_string()))?;
        let amount = Amount::new(u64::from_be_bytes(amount_bytes))?;
        offset += 8;

        // Deserialize height
        let height_bytes: [u8; 8] = bytes[offset..offset + 8]
            .try_into()
            .map_err(|_| ZetaError::SerializationError("invalid height".to_string()))?;
        let height = BlockHeight::new(u64::from_be_bytes(height_bytes));
        offset += 8;

        // Deserialize coinbase flag
        let coinbase = bytes[offset] != 0;
        offset += 1;

        // Deserialize spent flag
        let spent = bytes[offset] != 0;
        offset += 1;

        // Deserialize script length
        let script_len_bytes: [u8; 4] = bytes[offset..offset + 4]
            .try_into()
            .map_err(|_| ZetaError::SerializationError("invalid script len".to_string()))?;
        let script_len = u32::from_be_bytes(script_len_bytes) as usize;
        offset += 4;

        // Verify total length
        if offset + script_len > bytes.len() {
            return Err(ZetaError::SerializationError(
                "coin data truncated".to_string(),
            ));
        }

        // Deserialize script
        let script = bytes[offset..offset + script_len].to_vec();

        Ok(Self {
            outpoint,
            amount,
            height,
            coinbase,
            spent,
            script,
        })
    }
}

impl Serializable for Coin {
    fn to_bytes(&self) -> Result<Vec<u8>, ZetaError> {
        self.to_bytes_internal()
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self, ZetaError> {
        Self::from_bytes_internal(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coin_creation() {
        let op = OutPoint::new(zeta_common::hash::Hash256::from_bytes([0; 32]), 0);
        let amount = Amount::new(1000).unwrap();
        let height = BlockHeight::new(100);

        let coin = Coin::new(op, amount, height, false, vec![0x51]);
        assert_eq!(coin.amount(), amount);
        assert_eq!(coin.height(), height);
        assert!(!coin.is_coinbase());
        assert!(!coin.is_spent());
        assert!(coin.is_unspent());
    }

    #[test]
    fn coin_mark_spent() {
        let op = OutPoint::new(zeta_common::hash::Hash256::from_bytes([0; 32]), 0);
        let amount = Amount::new(1000).unwrap();
        let height = BlockHeight::new(100);

        let mut coin = Coin::new(op, amount, height, false, vec![0x51]);
        assert!(!coin.is_spent());
        coin.mark_spent();
        assert!(coin.is_spent());
        assert!(!coin.is_unspent());
    }

    #[test]
    fn coin_validate_empty_script() {
        let op = OutPoint::new(zeta_common::hash::Hash256::from_bytes([0; 32]), 0);
        let amount = Amount::new(1000).unwrap();
        let height = BlockHeight::new(100);

        let coin = Coin::new(op, amount, height, false, vec![]);
        assert!(coin.validate().is_err());
    }

    #[test]
    fn coin_validate_script_too_large() {
        let op = OutPoint::new(zeta_common::hash::Hash256::from_bytes([0; 32]), 0);
        let amount = Amount::new(1000).unwrap();
        let height = BlockHeight::new(100);

        let coin = Coin::new(op, amount, height, false, vec![0; 11_000]);
        assert!(coin.validate().is_err());
    }

    #[test]
    fn coin_validate_ok() {
        let op = OutPoint::new(zeta_common::hash::Hash256::from_bytes([0; 32]), 0);
        let amount = Amount::new(1000).unwrap();
        let height = BlockHeight::new(100);

        let coin = Coin::new(op, amount, height, false, vec![0x51]);
        assert!(coin.validate().is_ok());
    }

    #[test]
    fn coin_roundtrip_serialization() {
        let op = OutPoint::new(zeta_common::hash::Hash256::from_bytes([0; 32]), 42);
        let amount = Amount::new(5000).unwrap();
        let height = BlockHeight::new(200);
        let script = vec![0x51, 0x52, 0x53];

        let coin = Coin::new(op, amount, height, true, script);
        let bytes = Serializable::to_bytes(&coin).unwrap();
        let recovered = Coin::from_bytes(&bytes).unwrap();

        assert_eq!(coin, recovered);
    }

    #[test]
    fn coin_size() {
        let op = OutPoint::new(zeta_common::hash::Hash256::from_bytes([0; 32]), 0);
        let amount = Amount::new(1000).unwrap();
        let height = BlockHeight::new(100);
        let script = vec![0x51; 100];

        let coin = Coin::new(op, amount, height, false, script);
        let expected_size = 36 + 8 + 8 + 1 + 1 + 4 + 100;
        assert_eq!(coin.size(), expected_size);
    }
}
