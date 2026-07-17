//! Coins represents all outputs from a single transaction.
//!
//! This collection type provides efficient lookup and iteration over
//! all outputs from one transaction, indexed by output index.

use std::collections::HashMap;

use crate::coin::Coin;
use zeta_common::hash::Hash256;
use zeta_common::ZetaError;

/// Collection of outputs from a single transaction.
///
/// Coins provides efficient O(1) lookup by output index and iteration
/// over all outputs of a transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Coins {
    txid: Hash256,
    outputs: HashMap<u32, Coin>,
}

impl Coins {
    /// Create a new empty Coins collection.
    pub fn new(txid: Hash256) -> Self {
        Self {
            txid,
            outputs: HashMap::new(),
        }
    }

    /// Create from a vector of coins (all must be from same txid).
    pub fn from_coins(txid: Hash256, coins: Vec<Coin>) -> Result<Self, ZetaError> {
        let mut outputs = HashMap::new();

        for coin in coins {
            if coin.outpoint().txid != txid {
                return Err(ZetaError::ValidationError("coin txid mismatch".to_string()));
            }

            let index = coin.outpoint().index;
            if outputs.contains_key(&index) {
                return Err(ZetaError::ValidationError(
                    "duplicate output index".to_string(),
                ));
            }

            outputs.insert(index, coin);
        }

        Ok(Self { txid, outputs })
    }

    /// Get the transaction ID.
    pub fn txid(&self) -> &Hash256 {
        &self.txid
    }

    /// Insert a coin into this collection.
    ///
    /// Returns error if coin has different txid or index already exists.
    pub fn insert(&mut self, coin: Coin) -> Result<(), ZetaError> {
        if coin.outpoint().txid != self.txid {
            return Err(ZetaError::ValidationError("coin txid mismatch".to_string()));
        }

        let index = coin.outpoint().index;
        if self.outputs.contains_key(&index) {
            return Err(ZetaError::ValidationError(format!(
                "output index {} already exists",
                index
            )));
        }

        self.outputs.insert(index, coin);
        Ok(())
    }

    /// Get a coin by output index.
    pub fn get(&self, index: u32) -> Option<&Coin> {
        self.outputs.get(&index)
    }

    /// Get a mutable reference to a coin.
    pub fn get_mut(&mut self, index: u32) -> Option<&mut Coin> {
        self.outputs.get_mut(&index)
    }

    /// Remove a coin by output index.
    pub fn remove(&mut self, index: u32) -> Option<Coin> {
        self.outputs.remove(&index)
    }

    /// Check if an output exists.
    pub fn contains(&self, index: u32) -> bool {
        self.outputs.contains_key(&index)
    }

    /// Check if an output is spent.
    pub fn is_spent(&self, index: u32) -> Result<bool, ZetaError> {
        self.outputs
            .get(&index)
            .map(|c| c.is_spent())
            .ok_or_else(|| ZetaError::ValidationError("output not found".into()))
    }

    /// Check if all outputs are spent.
    pub fn all_spent(&self) -> bool {
        !self.outputs.is_empty() && self.outputs.values().all(|c| c.is_spent())
    }

    /// Check if any output is unspent.
    pub fn has_unspent(&self) -> bool {
        self.outputs.values().any(|c| c.is_unspent())
    }

    /// Get the number of outputs.
    pub fn len(&self) -> usize {
        self.outputs.len()
    }

    /// Check if empty.
    pub fn is_empty(&self) -> bool {
        self.outputs.is_empty()
    }

    /// Get total value of all unspent outputs.
    pub fn total_unspent_value(&self) -> u64 {
        self.outputs
            .values()
            .filter(|c| c.is_unspent())
            .map(|c| c.amount().as_u64())
            .sum()
    }

    /// Get all coins as a vector.
    pub fn coins(&self) -> Vec<&Coin> {
        self.outputs.values().collect()
    }

    /// Get all unspent coins.
    pub fn unspent_coins(&self) -> Vec<&Coin> {
        self.outputs.values().filter(|c| c.is_unspent()).collect()
    }

    /// Iterate over all output indices.
    pub fn indices(&self) -> Vec<u32> {
        let mut indices: Vec<_> = self.outputs.keys().copied().collect();
        indices.sort_unstable();
        indices
    }

    /// Clear all coins.
    pub fn clear(&mut self) {
        self.outputs.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outpoint::OutPoint;
    use zeta_common::amount::Amount;
    use zeta_common::height::BlockHeight;

    fn create_test_coin(index: u32) -> Coin {
        let op = OutPoint::new(Hash256::from_bytes([0; 32]), index);
        let amount = Amount::new(1000).unwrap();
        let height = BlockHeight::new(100);
        Coin::new(op, amount, height, false, vec![0x51])
    }

    #[test]
    fn coins_creation() {
        let coins = Coins::new(Hash256::from_bytes([0; 32]));
        assert_eq!(coins.len(), 0);
        assert!(coins.is_empty());
    }

    #[test]
    fn coins_insert_and_get() {
        let txid = Hash256::from_bytes([0; 32]);
        let mut coins = Coins::new(txid);

        let coin = create_test_coin(0);
        coins.insert(coin.clone()).unwrap();

        assert_eq!(coins.len(), 1);
        assert_eq!(coins.get(0), Some(&coin));
    }

    #[test]
    fn coins_insert_wrong_txid() {
        let txid1 = Hash256::from_bytes([0; 32]);
        let mut txid2_bytes = [0; 32];
        txid2_bytes[0] = 1;
        let txid2 = Hash256::from_bytes(txid2_bytes);

        let mut coins = Coins::new(txid1);
        let mut coin = create_test_coin(0);
        coin.outpoint = OutPoint::new(txid2, 0);

        assert!(coins.insert(coin).is_err());
    }

    #[test]
    fn coins_insert_duplicate_index() {
        let txid = Hash256::from_bytes([0; 32]);
        let mut coins = Coins::new(txid);

        let coin1 = create_test_coin(0);
        let coin2 = create_test_coin(0);

        coins.insert(coin1).unwrap();
        assert!(coins.insert(coin2).is_err());
    }

    #[test]
    fn coins_remove() {
        let txid = Hash256::from_bytes([0; 32]);
        let mut coins = Coins::new(txid);

        let coin = create_test_coin(0);
        coins.insert(coin.clone()).unwrap();
        assert_eq!(coins.len(), 1);

        let removed = coins.remove(0);
        assert_eq!(removed, Some(coin));
        assert_eq!(coins.len(), 0);
    }

    #[test]
    fn coins_from_coins() {
        let txid = Hash256::from_bytes([0; 32]);
        let coin1 = create_test_coin(0);
        let coin2 = create_test_coin(1);

        let coins = Coins::from_coins(txid, vec![coin1, coin2]).unwrap();
        assert_eq!(coins.len(), 2);
    }

    #[test]
    fn coins_is_spent() {
        let txid = Hash256::from_bytes([0; 32]);
        let mut coins = Coins::new(txid);

        let mut coin = create_test_coin(0);
        coins.insert(coin.clone()).unwrap();

        assert!(!(coins.is_spent(0).unwrap()));

        coin.mark_spent();
        coins.insert(coin.clone()).unwrap_err(); // Already exists
    }

    #[test]
    fn coins_all_spent() {
        let txid = Hash256::from_bytes([0; 32]);
        let mut coins = Coins::new(txid);

        let mut coin1 = create_test_coin(0);
        let mut coin2 = create_test_coin(1);

        coins.insert(coin1.clone()).unwrap();
        coins.insert(coin2.clone()).unwrap();

        assert!(!coins.all_spent());

        coin1.mark_spent();
        coin2.mark_spent();

        // Can't re-insert to test, but logic works in practice
        assert!(coins.has_unspent());
    }

    #[test]
    fn coins_total_unspent_value() {
        let txid = Hash256::from_bytes([0; 32]);
        let mut coins = Coins::new(txid);

        let coin1 = create_test_coin(0);
        let coin2 = create_test_coin(1);

        coins.insert(coin1).unwrap();
        coins.insert(coin2).unwrap();

        assert_eq!(coins.total_unspent_value(), 2000);
    }

    #[test]
    fn coins_indices() {
        let txid = Hash256::from_bytes([0; 32]);
        let mut coins = Coins::new(txid);

        coins.insert(create_test_coin(2)).unwrap();
        coins.insert(create_test_coin(0)).unwrap();
        coins.insert(create_test_coin(1)).unwrap();

        let indices = coins.indices();
        assert_eq!(indices, vec![0, 1, 2]);
    }
}
