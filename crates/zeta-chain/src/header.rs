//! Block header definition and canonical serialization for Zeta Coin.
//!
//! This module provides a deterministic, versioned BlockHeader structure with
//! canonical serialization, hashing (BLAKE3), and invariant validation. It is
//! intentionally self-contained and does not perform chain-context validation
//! (e.g., timestamp vs parent) — that belongs to the Chain validation layer.

use core::fmt;

use zeta_common::hash::Hash256;
use zeta_common::height::BlockHeight;
use zeta_common::network::Network;
use zeta_common::result::Result;
use zeta_common::timestamp::Timestamp;
use zeta_common::traits::{Hashable, Serializable, Validate, Versioned};
use zeta_common::version::ProtocolVersion;
use zeta_common::ZetaError;

use zeta_crypto::hash::Hash as BlakeHash;

/// Maximum allowed extra data size in bytes for a header.
pub const MAX_EXTRA_DATA: usize = 1024;

/// BlockHeader represents the canonical header for a block in Zeta Coin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockHeader {
    /// Block version (application-level, u32).
    pub version: u32,
    /// Hash of the previous block header (32 bytes).
    pub previous_hash: Hash256,
    /// Merkle root of the block's transactions (32 bytes).
    pub merkle_root: Hash256,
    /// Block timestamp (seconds since UNIX epoch).
    pub timestamp: Timestamp,
    /// Compact difficulty target representation.
    pub difficulty_target: u32,
    /// Nonce used for proof-of-work or consensus (u64).
    pub nonce: u64,
    /// Height of this block in the chain.
    pub height: BlockHeight,
    /// Network identifier.
    pub chain_id: Network,
    /// Extra arbitrary data associated with the header (protocol-specific).
    pub extra_data: Vec<u8>,
}

impl BlockHeader {
    /// Create a new header with the given fields. Performs light-weight
    /// validation on sizes (e.g., extra_data length).
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        version: u32,
        previous_hash: Hash256,
        merkle_root: Hash256,
        timestamp: Timestamp,
        difficulty_target: u32,
        nonce: u64,
        height: BlockHeight,
        chain_id: Network,
        extra_data: Vec<u8>,
    ) -> Result<Self> {
        let h = BlockHeader {
            version,
            previous_hash,
            merkle_root,
            timestamp,
            difficulty_target,
            nonce,
            height,
            chain_id,
            extra_data,
        };
        h.validate()?;
        Ok(h)
    }
}

impl Validate for BlockHeader {
    fn validate(&self) -> Result<()> {
        if self.version == 0 {
            return Err(ZetaError::ValidationError(
                "version must be non-zero".into(),
            ));
        }
        if self.difficulty_target == 0 {
            return Err(ZetaError::ValidationError(
                "difficulty_target must be non-zero".into(),
            ));
        }
        if self.extra_data.len() > MAX_EXTRA_DATA {
            return Err(ZetaError::ValidationError("extra_data too large".into()));
        }
        Ok(())
    }
}

impl Hashable for BlockHeader {
    fn hash(&self) -> Hash256 {
        // Prefer the canonical bytes; fall back to manual serialization if
        // canonical serialization unexpectedly fails. Avoid panics in
        // production code.
        let bytes = match self.to_bytes() {
            Ok(b) => b,
            Err(_) => {
                // Manual serialization mirroring to_bytes() but cannot fail
                let mut out =
                    Vec::with_capacity(4 + 32 + 32 + 8 + 4 + 8 + 8 + 1 + 2 + self.extra_data.len());
                out.extend_from_slice(&self.version.to_be_bytes());
                out.extend_from_slice(self.previous_hash.as_bytes());
                out.extend_from_slice(self.merkle_root.as_bytes());
                out.extend_from_slice(&self.timestamp.as_secs().to_be_bytes());
                out.extend_from_slice(&self.difficulty_target.to_be_bytes());
                out.extend_from_slice(&self.nonce.to_be_bytes());
                out.extend_from_slice(&self.height.as_u64().to_be_bytes());
                let cid = match self.chain_id {
                    Network::Mainnet => 0u8,
                    Network::Testnet => 1u8,
                    Network::Devnet => 2u8,
                };
                out.push(cid);
                let extra_len = (self.extra_data.len() as u16).to_be_bytes();
                out.extend_from_slice(&extra_len);
                out.extend_from_slice(&self.extra_data);
                out
            }
        };
        let h = BlakeHash::digest(&bytes);
        h.to_zeta_hash()
    }
}

impl Serializable for BlockHeader {
    /// Canonical serialization format (big-endian):
    /// - version: u32 (4)
    /// - previous_hash: 32 bytes
    /// - merkle_root: 32 bytes
    /// - timestamp: u64 (8)
    /// - difficulty_target: u32 (4)
    /// - nonce: u64 (8)
    /// - height: u64 (8)
    /// - chain_id: u8 (1)
    /// - extra_len: u16 (2)
    /// - extra_data: `extra_len` bytes
    fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut out =
            Vec::with_capacity(4 + 32 + 32 + 8 + 4 + 8 + 8 + 1 + 2 + self.extra_data.len());
        out.extend_from_slice(&self.version.to_be_bytes());
        out.extend_from_slice(self.previous_hash.as_bytes());
        out.extend_from_slice(self.merkle_root.as_bytes());
        out.extend_from_slice(&self.timestamp.as_secs().to_be_bytes());
        out.extend_from_slice(&self.difficulty_target.to_be_bytes());
        out.extend_from_slice(&self.nonce.to_be_bytes());
        out.extend_from_slice(&self.height.as_u64().to_be_bytes());
        // chain id to u8
        let cid = match self.chain_id {
            Network::Mainnet => 0u8,
            Network::Testnet => 1u8,
            Network::Devnet => 2u8,
        };
        out.push(cid);
        if self.extra_data.len() > u16::MAX as usize {
            return Err(ZetaError::SerializationError(
                "extra_data too large to serialize".into(),
            ));
        }
        let extra_len = self.extra_data.len() as u16;
        out.extend_from_slice(&extra_len.to_be_bytes());
        out.extend_from_slice(&self.extra_data);
        Ok(out)
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self>
    where
        Self: Sized,
    {
        let minimum = 4 + 32 + 32 + 8 + 4 + 8 + 8 + 1 + 2; // without extra
        if bytes.len() < minimum {
            return Err(ZetaError::SerializationError(
                "header bytes too short".into(),
            ));
        }
        let mut offset = 0usize;
        // Helper to read a fixed-size array
        fn read_array<const N: usize>(bytes: &[u8], offset: usize) -> Option<[u8; N]> {
            bytes
                .get(offset..offset + N)
                .and_then(|s| s.try_into().ok())
        }

        let version = read_array::<4>(bytes, offset)
            .map(u32::from_be_bytes)
            .ok_or_else(|| {
                ZetaError::SerializationError("header bytes too short (version)".into())
            })?;
        offset += 4;
        let prev = read_array::<32>(bytes, offset).ok_or_else(|| {
            ZetaError::SerializationError("header bytes too short (previous_hash)".into())
        })?;
        let previous_hash = Hash256::from(prev);
        offset += 32;
        let mr = read_array::<32>(bytes, offset).ok_or_else(|| {
            ZetaError::SerializationError("header bytes too short (merkle_root)".into())
        })?;
        let merkle_root = Hash256::from(mr);
        offset += 32;
        let ts = read_array::<8>(bytes, offset)
            .map(u64::from_be_bytes)
            .ok_or_else(|| {
                ZetaError::SerializationError("header bytes too short (timestamp)".into())
            })?;
        let timestamp = Timestamp::from_secs(ts);
        offset += 8;
        let difficulty_target = read_array::<4>(bytes, offset)
            .map(u32::from_be_bytes)
            .ok_or_else(|| {
                ZetaError::SerializationError("header bytes too short (difficulty)".into())
            })?;
        offset += 4;
        let nonce = read_array::<8>(bytes, offset)
            .map(u64::from_be_bytes)
            .ok_or_else(|| {
                ZetaError::SerializationError("header bytes too short (nonce)".into())
            })?;
        offset += 8;
        let height_u64 = read_array::<8>(bytes, offset)
            .map(u64::from_be_bytes)
            .ok_or_else(|| {
                ZetaError::SerializationError("header bytes too short (height)".into())
            })?;
        let height = BlockHeight::new(height_u64);
        offset += 8;
        let cid = *bytes.get(offset).ok_or_else(|| {
            ZetaError::SerializationError("header bytes too short (chain id)".into())
        })?;
        let chain_id = match cid {
            0 => Network::Mainnet,
            1 => Network::Testnet,
            2 => Network::Devnet,
            other => {
                return Err(ZetaError::SerializationError(format!(
                    "unknown chain id: {}",
                    other
                )));
            }
        };
        offset += 1;
        let extra_len = read_array::<2>(bytes, offset)
            .map(|a| u16::from_be_bytes(a) as usize)
            .ok_or_else(|| {
                ZetaError::SerializationError("header bytes too short (extra_len)".into())
            })?;
        offset += 2;
        if bytes.len() < offset + extra_len {
            return Err(ZetaError::SerializationError(
                "header bytes truncated for extra_data".into(),
            ));
        }
        let extra_data = bytes[offset..offset + extra_len].to_vec();
        let hdr = BlockHeader {
            version,
            previous_hash,
            merkle_root,
            timestamp,
            difficulty_target,
            nonce,
            height,
            chain_id,
            extra_data,
        };
        hdr.validate()?;
        Ok(hdr)
    }
}

impl Versioned for BlockHeader {
    fn version(&self) -> ProtocolVersion {
        // BlockHeader carries its own version field; Versioned trait is used for
        // protocol-level versioning — return a matching protocol version for now.
        ProtocolVersion::new(1)
    }
}

impl fmt::Display for BlockHeader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "BlockHeader {{ version: {}, height: {}, prev: {}, merkle: {}, ts: {}, nonce: {}, target: {}, chain: {}, extra_len: {} }}",
            self.version,
            self.height.as_u64(),
            self.previous_hash,
            self.merkle_root,
            self.timestamp.as_secs(),
            self.nonce,
            self.difficulty_target,
            self.chain_id,
            self.extra_data.len()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zeta_common::hash::Hash256;

    #[test]
    fn header_roundtrip_serialization() {
        let prev = Hash256::from([1u8; 32]);
        let merkle = Hash256::from([2u8; 32]);
        let h = BlockHeader::new(
            1,
            prev,
            merkle,
            Timestamp::from_secs(1_600_000_000),
            0x1d00ffff,
            42,
            BlockHeight::new(100),
            Network::Mainnet,
            b"hello".to_vec(),
        )
        .unwrap();
        let bytes = h.to_bytes().unwrap();
        let parsed = BlockHeader::from_bytes(&bytes).unwrap();
        assert_eq!(h, parsed);
    }

    #[test]
    fn header_hash_stable() {
        let prev = Hash256::from([3u8; 32]);
        let merkle = Hash256::from([4u8; 32]);
        let h = BlockHeader::new(
            2,
            prev,
            merkle,
            Timestamp::from_secs(1_600_000_001),
            0x1b00aaaa,
            999,
            BlockHeight::new(200),
            Network::Testnet,
            vec![],
        )
        .unwrap();
        let hash1 = h.hash();
        let hash2 = h.hash();
        assert_eq!(hash1, hash2);
    }

    #[test]
    fn header_validation_extra_too_large() {
        let prev = Hash256::from([0u8; 32]);
        let merkle = Hash256::from([0u8; 32]);
        let extra = vec![0u8; MAX_EXTRA_DATA + 1];
        let r = BlockHeader::new(
            1,
            prev,
            merkle,
            Timestamp::from_secs(1_600_000_002),
            1,
            0,
            BlockHeight::new(0),
            Network::Devnet,
            extra,
        );
        assert!(r.is_err());
    }

    #[test]
    fn header_validation_zero_fields() {
        let prev = Hash256::from([0u8; 32]);
        let merkle = Hash256::from([0u8; 32]);
        let r = BlockHeader::new(
            0,
            prev,
            merkle,
            Timestamp::from_secs(0),
            0,
            0,
            BlockHeight::new(0),
            Network::Devnet,
            vec![],
        );
        assert!(r.is_err());
    }
}
