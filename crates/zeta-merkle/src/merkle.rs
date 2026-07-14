//! Merkle tree utilities for Zeta Coin.
//!
//! Provides deterministic merkle root calculation using BLAKE3 as the
//! underlying hash function. Leaves are expected to be 32-byte hashes
//! (zeta-common::Hash256). If the number of leaves is zero, the merkle root
//! is defined as the hash of an empty string.

use zeta_common::hash::Hash256;
use zeta_common::result::Result;
use zeta_crypto::hash::Hash as BlakeHash;

/// Compute the merkle root from a slice of 32-byte leaf hashes.
#[allow(clippy::manual_div_ceil)]
///
/// Algorithm:
/// - If leaves is empty: return BLAKE3("") as Hash256.
/// - If one leaf: return that leaf.
/// - Otherwise: pairwise-concatenate sibling hashes (left||right), hash with
///   BLAKE3, repeat until root.
pub fn merkle_root(leaves: &[Hash256]) -> Result<Hash256> {
    if leaves.is_empty() {
        // Hash of empty input
        let h = BlakeHash::digest(&[]);
        return Ok(h.to_zeta_hash());
    }
    // Convert to Vec<[u8;32]> for manipulation
    let mut level: Vec<[u8; 32]> = leaves.iter().map(|h| *h.as_bytes()).collect();
    while level.len() > 1 {
        let mut next = Vec::with_capacity((level.len() + 1) / 2);
        let mut i = 0usize;
        while i < level.len() {
            if i + 1 < level.len() {
                // hash concat(level[i] || level[i+1])
                let mut buf = Vec::with_capacity(64);
                buf.extend_from_slice(&level[i]);
                buf.extend_from_slice(&level[i + 1]);
                let h = BlakeHash::digest(&buf);
                next.push(*h.as_bytes());
                i += 2;
            } else {
                // duplicate last
                let mut buf = Vec::with_capacity(64);
                buf.extend_from_slice(&level[i]);
                buf.extend_from_slice(&level[i]);
                let h = BlakeHash::digest(&buf);
                next.push(*h.as_bytes());
                i += 1;
            }
        }
        level = next;
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&level[0]);
    Ok(Hash256::from(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use zeta_common::hash::Hash256;

    #[test]
    fn merkle_empty() {
        let root = merkle_root(&[]).unwrap();
        assert_eq!(root.as_bytes().len(), 32);
    }

    #[test]
    fn merkle_single() {
        let leaf = Hash256::from([1u8; 32]);
        let root = merkle_root(&[leaf]).unwrap();
        assert_eq!(root, leaf);
    }

    #[test]
    fn merkle_even_count() {
        let leaves: Vec<Hash256> = (0..4).map(|i| Hash256::from([i as u8; 32])).collect();
        let root = merkle_root(&leaves).unwrap();
        assert_eq!(root.as_bytes().len(), 32);
    }

    #[test]
    fn merkle_odd_count() {
        let leaves: Vec<Hash256> = (0..3).map(|i| Hash256::from([i as u8; 32])).collect();
        let root = merkle_root(&leaves).unwrap();
        assert_eq!(root.as_bytes().len(), 32);
    }
}
