//! Block structure and operations for Zeta Coin.
//!
//! Block ties together a canonical BlockHeader and a list of transaction IDs
//! (TransactionId == Hash256). Provides serialization, hashing, size/weight
//! calculations, validation (including merkle root check), and genesis helpers.

use core::fmt;

use zeta_common::hash::Hash256;
use zeta_common::result::Result;
use zeta_common::traits::{Hashable, Serializable, Validate};
use zeta_common::types::TransactionId;
use zeta_common::ZetaError;

use crate::header::BlockHeader;
use zeta_merkle::merkle_root;

/// Block structure containing header, transactions list and optional metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    /// Canonical header
    pub header: BlockHeader,
    /// Ordered list of transaction ids (merkle leaves)
    pub txs: Vec<TransactionId>,
    /// Optional metadata blob attached to the block (protocol-specific)
    pub metadata: Vec<u8>,
}

impl Block {
    /// Create a new Block. This validates that header.merkle_root equals the
    /// merkle root of `txs` and validates header invariants.
    pub fn new(header: BlockHeader, txs: Vec<TransactionId>, metadata: Vec<u8>) -> Result<Self> {
        // validate merkle root
        let computed = merkle_root(&txs)?;
        if computed != header.merkle_root {
            return Err(ZetaError::ValidationError("merkle root mismatch".into()));
        }
        // header validation done at header creation; but re-validate to be safe
        header.validate()?;
        Ok(Block {
            header,
            txs,
            metadata,
        })
    }

    /// Genesis constructor: ensures header indicates genesis (height 0 and
    /// previous_hash all zeros).
    pub fn genesis(
        header: BlockHeader,
        txs: Vec<TransactionId>,
        metadata: Vec<u8>,
    ) -> Result<Self> {
        if header.height.as_u64() != 0 {
            return Err(ZetaError::ValidationError(
                "genesis header must have height 0".into(),
            ));
        }
        // previous hash should be zeroes
        if header.previous_hash.as_bytes() != &[0u8; 32] {
            return Err(ZetaError::ValidationError(
                "genesis header previous_hash must be zero".into(),
            ));
        }
        Block::new(header, txs, metadata)
    }

    /// Return true if this block is genesis.
    pub fn is_genesis(&self) -> bool {
        self.header.height.as_u64() == 0 && self.header.previous_hash.as_bytes() == &[0u8; 32]
    }

    /// Compute block hash. By design the block hash equals the header hash,
    /// since merkle_root is part of the header and covers txs.
    pub fn block_hash(&self) -> Hash256 {
        self.header.hash()
    }

    /// Compute serialized size in bytes.
    pub fn serialized_size(&self) -> usize {
        match self.to_bytes() {
            Ok(b) => b.len(),
            Err(_) => 0,
        }
    }

    /// Compute block weight. For now weight == serialized_size; may evolve to
    /// Bitcoin-like weight formula later.
    pub fn weight(&self) -> u64 {
        self.serialized_size() as u64
    }
}

impl Serializable for Block {
    /// Serialization layout (canonical):
    /// - header: header.to_bytes() (variable length)
    /// - tx_count: u32 (4)
    /// - txs: each 32 bytes
    /// - metadata_len: u16 (2)
    /// - metadata bytes
    fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        let hdr_bytes = self.header.to_bytes()?;
        out.extend_from_slice(&hdr_bytes);
        let tx_count = self.txs.len() as u32;
        out.extend_from_slice(&tx_count.to_be_bytes());
        for tx in &self.txs {
            out.extend_from_slice(tx.as_bytes());
        }
        if self.metadata.len() > u16::MAX as usize {
            return Err(ZetaError::SerializationError("metadata too large".into()));
        }
        let meta_len = self.metadata.len() as u16;
        out.extend_from_slice(&meta_len.to_be_bytes());
        out.extend_from_slice(&self.metadata);
        Ok(out)
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self>
    where
        Self: Sized,
    {
        // parse header first via BlockHeader::from_bytes; we don't know its
        // exact length ahead of time. However, BlockHeader serializes as a
        // fixed size apart from extra_data. We can parse minimal fields by
        // using BlockHeader::from_bytes which expects the whole header. We
        // must therefore attempt to parse sequentially: first read header
        // fields length = compute by reading header's fixed portions.
        // Simpler approach: call BlockHeader::from_bytes on the slice and it
        // will consume header and the remaining slice corresponds to rest.
        // But BlockHeader::from_bytes expects exact header bytes. To find
        // header length, read header's extra_len field from known offset.

        let header_min = 4 + 32 + 32 + 8 + 4 + 8 + 8 + 1 + 2; // same as in header.rs
        if bytes.len() < header_min {
            return Err(ZetaError::SerializationError(
                "block bytes too short".into(),
            ));
        }
        // read extra_len located at offset (header_min - 2)
        let extra_len_offset = 4 + 32 + 32 + 8 + 4 + 8 + 8 + 1; // up to before extra_len
        let extra_len = bytes
            .get(extra_len_offset..extra_len_offset + 2)
            .and_then(|s| s.try_into().ok())
            .map(u16::from_be_bytes)
            .ok_or_else(|| {
                ZetaError::SerializationError("block bytes too short (extra_len)".into())
            })? as usize;
        let header_len = header_min + extra_len;
        if bytes.len() < header_len {
            return Err(ZetaError::SerializationError(
                "block bytes truncated while reading header".into(),
            ));
        }
        let header = BlockHeader::from_bytes(&bytes[0..header_len])?;
        let mut offset = header_len;
        if bytes.len() < offset + 4 {
            return Err(ZetaError::SerializationError(
                "block bytes truncated reading tx_count".into(),
            ));
        }
        let tx_count = bytes
            .get(offset..offset + 4)
            .and_then(|s| s.try_into().ok())
            .map(u32::from_be_bytes)
            .ok_or_else(|| {
                ZetaError::SerializationError("block bytes truncated reading tx_count".into())
            })? as usize;
        offset += 4;
        let needed = tx_count
            .checked_mul(32)
            .ok_or_else(|| ZetaError::SerializationError("tx_count overflow".into()))?;
        if bytes.len() < offset + needed + 2 {
            return Err(ZetaError::SerializationError(
                "block bytes truncated reading txs".into(),
            ));
        }
        let mut txs = Vec::with_capacity(tx_count);
        for _ in 0..tx_count {
            let mut t = [0u8; 32];
            t.copy_from_slice(&bytes[offset..offset + 32]);
            txs.push(Hash256::from(t));
            offset += 32;
        }
        let meta_len = bytes
            .get(offset..offset + 2)
            .and_then(|s| s.try_into().ok())
            .map(u16::from_be_bytes)
            .ok_or_else(|| {
                ZetaError::SerializationError(
                    "block bytes truncated reading metadata length".into(),
                )
            })? as usize;
        offset += 2;
        if bytes.len() < offset + meta_len {
            return Err(ZetaError::SerializationError(
                "block bytes truncated reading metadata".into(),
            ));
        }
        let metadata = bytes[offset..offset + meta_len].to_vec();
        let blk = Block {
            header,
            txs,
            metadata,
        };
        // validate merkle root
        let computed = merkle_root(&blk.txs)?;
        if computed != blk.header.merkle_root {
            return Err(ZetaError::ValidationError("merkle root mismatch".into()));
        }
        Ok(blk)
    }
}

impl Hashable for Block {
    fn hash(&self) -> zeta_common::hash::Hash256 {
        self.block_hash()
    }
}

impl fmt::Display for Block {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Block {{ hash: {}, height: {}, txs: {}, size: {} }}",
            self.block_hash(),
            self.header.height.as_u64(),
            self.txs.len(),
            self.serialized_size()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::header::BlockHeader;
    use zeta_common::hash::Hash256;
    use zeta_common::height::BlockHeight;
    use zeta_common::network::Network;
    use zeta_common::timestamp::Timestamp;

    #[test]
    fn block_roundtrip_and_validation() {
        let prev = Hash256::from([9u8; 32]);
        let tx1 = Hash256::from([1u8; 32]);
        let tx2 = Hash256::from([2u8; 32]);
        let txs = vec![tx1, tx2];
        let merkle = merkle_root(&txs).unwrap();
        let hdr = BlockHeader::new(
            1,
            prev,
            merkle,
            Timestamp::from_secs(1_600_000_100),
            1,
            0,
            BlockHeight::new(10),
            Network::Mainnet,
            vec![],
        )
        .unwrap();
        let blk = Block::new(hdr.clone(), txs.clone(), b"meta".to_vec()).unwrap();
        assert!(!blk.is_genesis());
        let bytes = blk.to_bytes().unwrap();
        let parsed = Block::from_bytes(&bytes).unwrap();
        assert_eq!(parsed, blk);
    }

    #[test]
    fn block_genesis() {
        let prev = Hash256::from([0u8; 32]);
        let txs = vec![];
        let merkle = merkle_root(&txs).unwrap();
        let hdr = BlockHeader::new(
            1,
            prev,
            merkle,
            Timestamp::from_secs(0),
            1,
            0,
            BlockHeight::new(0),
            Network::Devnet,
            vec![],
        )
        .unwrap();
        let blk = Block::genesis(hdr.clone(), txs.clone(), vec![]).unwrap();
        assert!(blk.is_genesis());
    }

    #[test]
    fn block_size_and_weight() {
        let prev = Hash256::from([7u8; 32]);
        let tx = Hash256::from([8u8; 32]);
        let txs = vec![tx];
        let merkle = merkle_root(&txs).unwrap();
        let hdr = BlockHeader::new(
            1,
            prev,
            merkle,
            Timestamp::from_secs(1_600_000_200),
            1,
            0,
            BlockHeight::new(5),
            Network::Testnet,
            vec![],
        )
        .unwrap();
        let blk = Block::new(hdr, txs, vec![1, 2, 3]).unwrap();
        let size = blk.serialized_size();
        assert!(size > 0);
        assert_eq!(blk.weight(), size as u64);
    }
}
