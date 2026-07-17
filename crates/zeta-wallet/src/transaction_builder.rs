use crate::error::WalletError;
use zeta_block::{Transaction, TransactionInput, TransactionOutput};

pub struct TransactionBuilder {
    version: u32,
    inputs: Vec<TransactionInput>,
    outputs: Vec<TransactionOutput>,
    lock_time: u32,
}

impl TransactionBuilder {
    pub fn new() -> Self {
        Self {
            version: 1,
            inputs: vec![],
            outputs: vec![],
            lock_time: 0,
        }
    }
}

impl Default for TransactionBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl TransactionBuilder {
    pub fn add_input(
        mut self,
        prev_tx: zeta_common::hash::Hash256,
        index: u32,
        script: Vec<u8>,
    ) -> Self {
        self.inputs.push(TransactionInput {
            prev_tx_hash: prev_tx,
            prev_output_index: index,
            script,
        });
        self
    }

    pub fn add_output(
        mut self,
        value: u64,
        recipient: zeta_common::hash::Hash256,
        script: Vec<u8>,
    ) -> Self {
        self.outputs.push(TransactionOutput {
            value,
            recipient,
            script,
        });
        self
    }

    pub fn calculate_fee(&self, _fee_per_byte: u64) -> u64 {
        // Placeholder simple fee: fixed small fee
        1000
    }

    pub fn build(self) -> Result<Transaction, WalletError> {
        Ok(Transaction::new(
            self.version,
            self.inputs,
            self.outputs,
            self.lock_time,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zeta_common::hash::Hash256;

    #[test]
    fn tx_builder_adds_inputs_outputs() {
        let t = TransactionBuilder::new()
            .add_input(Hash256::from_bytes([1u8; 32]), 0, vec![0x51])
            .add_output(1000, Hash256::from_bytes([2u8; 32]), vec![0x51])
            .build()
            .expect("build");
        assert_eq!(t.inputs.len(), 1);
        assert_eq!(t.outputs.len(), 1);
    }

    #[test]
    fn fee_is_nonzero() {
        let b = TransactionBuilder::new();
        assert!(b.calculate_fee(1) > 0);
    }
}
