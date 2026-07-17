use zeta_block::Transaction;
use zeta_common::hash::Hash256;
use zeta_crypto::hash::Hash as BlakeHash;

/// Merkle tree node representation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MerkleNode {
    pub hash: Hash256,
}

impl MerkleNode {
    /// Create a node from a hash.
    pub fn new(hash: Hash256) -> Self {
        Self { hash }
    }
}

/// Proof for a single transaction inclusion in a Merkle tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MerkleProof {
    pub leaf: Hash256,
    pub path: Vec<Hash256>,
    pub indices: Vec<bool>,
}

/// Builder for Merkle trees.
pub struct MerkleTree {
    pub layers: Vec<Vec<Hash256>>,
    pub witness_root: Option<Hash256>,
}

impl MerkleTree {
    /// Build a Merkle tree from a list of transactions.
    pub fn from_transactions(transactions: &[Transaction]) -> Self {
        let hashes: Vec<Hash256> = transactions.iter().map(Self::transaction_hash).collect();
        Self::from_hashes(&hashes)
    }

    /// Build a Merkle tree from transactions with optional witness hashes.
    pub fn from_transactions_with_witness(
        transactions: &[Transaction],
        witness_hashes: &[Hash256],
    ) -> Self {
        let mut tree = Self::from_transactions(transactions);
        if !witness_hashes.is_empty() {
            tree.witness_root = Some(Self::from_hashes(witness_hashes).root());
        }
        tree
    }

    /// Build a Merkle tree from a list of transaction hashes.
    pub fn from_hashes(hashes: &[Hash256]) -> Self {
        let mut layers: Vec<Vec<Hash256>> = Vec::new();
        if hashes.is_empty() {
            layers.push(vec![Hash256::from([0u8; 32])]);
            return Self {
                layers,
                witness_root: None,
            };
        }

        let mut current = hashes.to_vec();
        layers.push(current.clone());

        while current.len() > 1 {
            if current.len() % 2 == 1 {
                current.push(*current.last().unwrap());
            }
            let mut next = Vec::with_capacity(current.len().div_ceil(2));
            for chunk in current.chunks(2) {
                let mut buffer = Vec::new();
                buffer.extend_from_slice(chunk[0].as_bytes());
                buffer.extend_from_slice(chunk[1].as_bytes());
                let hash = BlakeHash::digest(&buffer).to_zeta_hash();
                next.push(hash);
            }
            current = next;
            layers.push(current.clone());
        }

        Self {
            layers,
            witness_root: None,
        }
    }

    /// Return the Merkle root hash.
    pub fn root(&self) -> Hash256 {
        self.layers
            .last()
            .and_then(|layer| layer.first())
            .copied()
            .unwrap_or_else(|| Hash256::from([0u8; 32]))
    }

    /// Return the witness merkle root if available.
    pub fn witness_root(&self) -> Option<Hash256> {
        self.witness_root
    }

    /// Build a Merkle proof for the transaction at the given index.
    pub fn proof(&self, index: usize) -> Option<MerkleProof> {
        if self.layers.is_empty() || self.layers[0].get(index).is_none() {
            return None;
        }

        let mut path = Vec::new();
        let mut indices = Vec::new();
        let mut current_index = index;

        for layer in &self.layers[..self.layers.len() - 1] {
            let sibling_index = if current_index.is_multiple_of(2) {
                current_index + 1
            } else {
                current_index - 1
            };
            let sibling = layer
                .get(sibling_index)
                .copied()
                .unwrap_or_else(|| *layer.get(current_index).unwrap());
            path.push(sibling);
            indices.push(current_index % 2 == 1);
            current_index /= 2;
        }

        Some(MerkleProof {
            leaf: self.layers[0][index],
            path,
            indices,
        })
    }

    /// Verify a Merkle proof against the expected root.
    pub fn verify_proof(proof: &MerkleProof, root: &Hash256) -> bool {
        let mut hash = proof.leaf;

        for (sibling, is_right) in proof.path.iter().zip(proof.indices.iter()) {
            let mut buffer = Vec::new();
            if *is_right {
                buffer.extend_from_slice(sibling.as_bytes());
                buffer.extend_from_slice(hash.as_bytes());
            } else {
                buffer.extend_from_slice(hash.as_bytes());
                buffer.extend_from_slice(sibling.as_bytes());
            }
            hash = BlakeHash::digest(&buffer).to_zeta_hash();
        }

        &hash == root
    }

    fn transaction_hash(transaction: &Transaction) -> Hash256 {
        let mut buffer = Vec::new();
        buffer.extend_from_slice(&transaction.version.to_be_bytes());
        buffer.extend_from_slice(&transaction.lock_time.to_be_bytes());
        buffer.extend_from_slice(&transaction.nonce.to_be_bytes());
        buffer.extend_from_slice(&transaction.signature);
        buffer.extend_from_slice(&(transaction.inputs.len() as u32).to_be_bytes());
        for input in &transaction.inputs {
            buffer.extend_from_slice(input.prev_tx_hash.as_bytes());
            buffer.extend_from_slice(&input.prev_output_index.to_be_bytes());
            buffer.extend_from_slice(&(input.script.len() as u32).to_be_bytes());
            buffer.extend_from_slice(&input.script);
        }
        buffer.extend_from_slice(&(transaction.outputs.len() as u32).to_be_bytes());
        for output in &transaction.outputs {
            buffer.extend_from_slice(&output.value.to_be_bytes());
            buffer.extend_from_slice(output.recipient.as_bytes());
            buffer.extend_from_slice(&(output.script.len() as u32).to_be_bytes());
            buffer.extend_from_slice(&output.script);
        }
        BlakeHash::digest(&buffer).to_zeta_hash()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zeta_block::{Transaction, TransactionInput, TransactionOutput};
    use zeta_common::hash::Hash256;

    fn test_transaction(seed: u8) -> Transaction {
        let input = TransactionInput {
            prev_tx_hash: Hash256::from([seed; 32]),
            prev_output_index: 0,
            script: vec![seed],
        };
        let output = TransactionOutput {
            value: 1,
            recipient: Hash256::from([seed.wrapping_add(1); 32]),
            script: vec![seed.wrapping_add(2)],
        };
        Transaction::new(1, vec![input], vec![output], 0)
    }

    #[test]
    fn merkle_root_for_single_transaction_matches_transaction_hash() {
        let tx = test_transaction(0x01);
        let tree = MerkleTree::from_transactions(std::slice::from_ref(&tx));
        let expected = MerkleTree::transaction_hash(&tx);
        assert_eq!(tree.root(), expected);
    }

    #[test]
    fn merkle_root_handles_odd_number_of_hashes() {
        let tx1 = test_transaction(0x01);
        let tx2 = test_transaction(0x02);
        let tx3 = test_transaction(0x03);
        let tree = MerkleTree::from_transactions(&[tx1, tx2, tx3]);
        assert!(tree.layers.len() >= 2);
        assert_eq!(tree.layers.last().unwrap().len(), 1);
    }

    #[test]
    fn merkle_proof_verification_succeeds() {
        let tx1 = test_transaction(0x01);
        let tx2 = test_transaction(0x02);
        let tree = MerkleTree::from_transactions(&[tx1.clone(), tx2.clone()]);
        let proof = tree.proof(1).expect("proof should be available");
        let root = tree.root();
        assert!(MerkleTree::verify_proof(&proof, &root));
        assert_eq!(proof.leaf, MerkleTree::transaction_hash(&tx2));
        assert_eq!(proof.indices.len(), 1);
    }
}
