//! OutPoint represents a reference to a specific transaction output.
//!
//! An OutPoint identifies a UTXO by combining a transaction hash with an output index.
//! This is fundamental to UTXO-based blockchains.

use std::cmp::Ordering;
use std::fmt;
use zeta_common::hash::Hash256;
use zeta_common::traits::Serializable;
use zeta_common::ZetaError;

/// Represents a specific output of a transaction.
///
/// An OutPoint is the combination of:
/// - `txid`: The hash of the transaction containing the output
/// - `index`: The index of the output within that transaction
///
/// # Canonical Encoding
///
/// OutPoints are serialized as: `txid (32 bytes) || index (4 bytes)` in big-endian.
/// This ensures deterministic serialization across all nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OutPoint {
    /// Transaction hash
    pub txid: Hash256,
    /// Output index in the transaction
    pub index: u32,
}

impl OutPoint {
    /// Create a new OutPoint.
    pub fn new(txid: Hash256, index: u32) -> Self {
        Self { txid, index }
    }

    /// Get the transaction hash.
    pub fn txid(&self) -> &Hash256 {
        &self.txid
    }

    /// Get the output index.
    pub fn index(&self) -> u32 {
        self.index
    }

    /// Convert to canonical bytes representation.
    ///
    /// Returns: `txid || index` (36 bytes total)
    pub fn to_bytes_internal(&self) -> Result<Vec<u8>, ZetaError> {
        let mut bytes = vec![];
        bytes.extend_from_slice(self.txid.as_bytes());
        bytes.extend_from_slice(&self.index.to_be_bytes());
        Ok(bytes)
    }

    /// Attempt to deserialize an OutPoint from bytes.
    pub fn from_bytes_internal(bytes: &[u8]) -> Result<Self, ZetaError> {
        if bytes.len() != 36 {
            return Err(ZetaError::SerializationError(
                "outpoint must be 36 bytes".to_string(),
            ));
        }

        let hash_array: [u8; 32] = bytes[0..32]
            .try_into()
            .map_err(|_| ZetaError::SerializationError("invalid txid".to_string()))?;
        let txid = Hash256::from_bytes(hash_array);

        let index_bytes: [u8; 4] = bytes[32..36]
            .try_into()
            .map_err(|_| ZetaError::SerializationError("invalid index".to_string()))?;
        let index = u32::from_be_bytes(index_bytes);

        Ok(Self { txid, index })
    }
}

impl Ord for OutPoint {
    fn cmp(&self, other: &Self) -> Ordering {
        self.txid
            .cmp(&other.txid)
            .then_with(|| self.index.cmp(&other.index))
    }
}

impl PartialOrd for OutPoint {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for OutPoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.txid, self.index)
    }
}

impl Serializable for OutPoint {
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
    fn outpoint_creation() {
        let txid = Hash256::from_bytes([0; 32]);
        let op = OutPoint::new(txid, 42);
        assert_eq!(op.index(), 42);
        assert_eq!(op.txid(), &txid);
    }

    #[test]
    fn outpoint_to_bytes() {
        let txid = Hash256::from_bytes([0; 32]);
        let op = OutPoint::new(txid, 0x12345678);
        let bytes = op.to_bytes_internal().unwrap();
        assert_eq!(bytes.len(), 36);
        assert_eq!(&bytes[32..36], &[0x12, 0x34, 0x56, 0x78]);
    }

    #[test]
    fn outpoint_roundtrip() {
        let txid = Hash256::from_bytes([0; 32]);
        let op = OutPoint::new(txid, 100);
        let bytes = op.to_bytes_internal().unwrap();
        let recovered = OutPoint::from_bytes_internal(&bytes).unwrap();
        assert_eq!(op, recovered);
    }

    #[test]
    fn outpoint_serialization_roundtrip() {
        let txid = Hash256::from_bytes([0; 32]);
        let op = OutPoint::new(txid, 255);
        let bytes = Serializable::to_bytes(&op).unwrap();
        let recovered = OutPoint::from_bytes(&bytes).unwrap();
        assert_eq!(op, recovered);
    }

    #[test]
    fn outpoint_ordering() {
        let txid1 = Hash256::from_bytes([0; 32]);

        let op1 = OutPoint::new(txid1, 1);
        let op2 = OutPoint::new(txid1, 2);

        assert!(op1 < op2);
        assert_eq!(op1.partial_cmp(&op2), Some(Ordering::Less));
    }

    #[test]
    fn outpoint_display() {
        let txid = Hash256::from_bytes([0; 32]);
        let op = OutPoint::new(txid, 42);
        let s = format!("{}", op);
        assert!(s.contains(":42"));
    }
}
