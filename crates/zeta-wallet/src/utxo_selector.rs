use crate::error::WalletError;

#[derive(Debug, Clone)]
pub struct Utxo {
    pub txid: zeta_common::hash::Hash256,
    pub index: u32,
    pub value: u64,
    pub script: Vec<u8>,
}

pub trait CoinSelector {
    fn select(&self, utxos: &[Utxo], amount: u64) -> Result<Vec<Utxo>, WalletError>;
}

pub struct SmallestFirst;
impl CoinSelector for SmallestFirst {
    fn select(&self, utxos: &[Utxo], amount: u64) -> Result<Vec<Utxo>, WalletError> {
        let mut v = utxos.to_vec();
        v.sort_by_key(|u| u.value);
        let mut sum = 0u128;
        let mut res = vec![];
        for u in v {
            res.push(u.clone());
            sum += u.value as u128;
            if sum >= amount as u128 {
                break;
            }
        }
        if sum < amount as u128 {
            return Err(WalletError::Validation("insufficient funds".to_string()));
        }
        Ok(res)
    }
}

pub struct LargestFirst;
impl CoinSelector for LargestFirst {
    fn select(&self, utxos: &[Utxo], amount: u64) -> Result<Vec<Utxo>, WalletError> {
        let mut v = utxos.to_vec();
        v.sort_by_key(|u| std::cmp::Reverse(u.value));
        let mut sum = 0u128;
        let mut res = vec![];
        for u in v {
            res.push(u.clone());
            sum += u.value as u128;
            if sum >= amount as u128 {
                break;
            }
        }
        if sum < amount as u128 {
            return Err(WalletError::Validation("insufficient funds".to_string()));
        }
        Ok(res)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zeta_common::hash::Hash256;

    fn make_utxo(val: u64) -> Utxo {
        Utxo {
            txid: Hash256::from_bytes([0u8; 32]),
            index: 0,
            value: val,
            script: vec![],
        }
    }

    #[test]
    fn smallest_first_selects_many() {
        let utxos = vec![make_utxo(100), make_utxo(200), make_utxo(50)];
        let sel = SmallestFirst.select(&utxos, 250).expect("select");
        assert!(sel.iter().map(|u| u.value).sum::<u64>() >= 250);
    }

    #[test]
    fn largest_first_selects() {
        let utxos = vec![make_utxo(100), make_utxo(500), make_utxo(50)];
        let sel = LargestFirst.select(&utxos, 400).expect("select");
        assert!(sel.iter().map(|u| u.value).sum::<u64>() >= 400);
    }

    #[test]
    fn insufficient_funds() {
        let utxos = vec![make_utxo(10), make_utxo(20)];
        assert!(SmallestFirst.select(&utxos, 100).is_err());
    }
}
