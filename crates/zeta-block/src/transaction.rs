//! Transaction structures

use zeta_common::hash::Hash256;
use zeta_common::traits::{Hashable, Serializable};
use zeta_common::ZetaError;

/// Transaction input
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransactionInput {
    pub prev_tx_hash: Hash256,
    pub prev_output_index: u32,
    pub script: Vec<u8>,
}

/// Transaction output
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransactionOutput {
    pub value: u64,
    pub recipient: Hash256,
    pub script: Vec<u8>,
}

/// Transaction
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transaction {
    pub version: u32,
    pub inputs: Vec<TransactionInput>,
    pub outputs: Vec<TransactionOutput>,
    pub lock_time: u32,
    pub nonce: u64,
    pub signature: Vec<u8>,
}

impl Transaction {
    /// Create a new transaction
    pub fn new(
        version: u32,
        inputs: Vec<TransactionInput>,
        outputs: Vec<TransactionOutput>,
        lock_time: u32,
    ) -> Self {
        Self {
            version,
            inputs,
            outputs,
            lock_time,
            nonce: 0,
            signature: vec![],
        }
    }

    /// Produce canonical bytes used for signing (excludes the signature field).
    pub fn to_signing_bytes(&self) -> Result<Vec<u8>, ZetaError> {
        let mut bytes = vec![];
        bytes.extend_from_slice(&self.version.to_be_bytes());

        // inputs count
        let in_count = self.inputs.len() as u32;
        bytes.extend_from_slice(&in_count.to_be_bytes());
        for inp in &self.inputs {
            // prev tx hash
            bytes.extend_from_slice(inp.prev_tx_hash.as_bytes());
            // prev output index
            bytes.extend_from_slice(&inp.prev_output_index.to_be_bytes());
            // script length and script
            let script_len = inp.script.len() as u32;
            bytes.extend_from_slice(&script_len.to_be_bytes());
            bytes.extend_from_slice(&inp.script);
        }

        // outputs count
        let out_count = self.outputs.len() as u32;
        bytes.extend_from_slice(&out_count.to_be_bytes());
        for out in &self.outputs {
            // value
            bytes.extend_from_slice(&out.value.to_be_bytes());
            // recipient (hash)
            bytes.extend_from_slice(out.recipient.as_bytes());
            // script length and script
            let script_len = out.script.len() as u32;
            bytes.extend_from_slice(&script_len.to_be_bytes());
            bytes.extend_from_slice(&out.script);
        }

        // lock_time
        bytes.extend_from_slice(&self.lock_time.to_be_bytes());
        // nonce
        bytes.extend_from_slice(&self.nonce.to_be_bytes());

        Ok(bytes)
    }

    /// Full canonical serialization including signature.
    pub fn to_bytes_internal(&self) -> Result<Vec<u8>, ZetaError> {
        let mut bytes = self.to_signing_bytes()?;
        // serialize signature length and signature
        let sig_len = self.signature.len() as u32;
        bytes.extend_from_slice(&sig_len.to_be_bytes());
        bytes.extend_from_slice(&self.signature);
        Ok(bytes)
    }

    /// Deserialize from full canonical bytes (including signature)
    pub fn from_bytes_internal(bytes: &[u8]) -> Result<Self, ZetaError> {
        let mut offset = 0usize;
        if bytes.len() < 4 + 4 + 4 + 8 + 4 {
            return Err(ZetaError::SerializationError(
                "transaction too short".to_string(),
            ));
        }

        // version
        let ver_bytes: [u8; 4] = bytes[offset..offset + 4]
            .try_into()
            .map_err(|_| ZetaError::SerializationError("invalid version".to_string()))?;
        let version = u32::from_be_bytes(ver_bytes);
        offset += 4;

        // inputs count
        let in_count_bytes: [u8; 4] = bytes[offset..offset + 4]
            .try_into()
            .map_err(|_| ZetaError::SerializationError("invalid input count".to_string()))?;
        let in_count = u32::from_be_bytes(in_count_bytes) as usize;
        offset += 4;

        let mut inputs = Vec::with_capacity(in_count);
        for _ in 0..in_count {
            // prev tx hash
            let hash_arr: [u8; 32] = bytes[offset..offset + 32]
                .try_into()
                .map_err(|_| ZetaError::SerializationError("invalid prev_tx_hash".to_string()))?;
            let prev_tx_hash = Hash256::from_bytes(hash_arr);
            offset += 32;
            // prev output index
            let idx_bytes: [u8; 4] = bytes[offset..offset + 4].try_into().map_err(|_| {
                ZetaError::SerializationError("invalid prev_output_index".to_string())
            })?;
            let prev_output_index = u32::from_be_bytes(idx_bytes);
            offset += 4;
            // script len
            let script_len_bytes: [u8; 4] = bytes[offset..offset + 4]
                .try_into()
                .map_err(|_| ZetaError::SerializationError("invalid script len".to_string()))?;
            let script_len = u32::from_be_bytes(script_len_bytes) as usize;
            offset += 4;
            if offset + script_len > bytes.len() {
                return Err(ZetaError::SerializationError(
                    "transaction truncated (input script)".to_string(),
                ));
            }
            let script = bytes[offset..offset + script_len].to_vec();
            offset += script_len;

            inputs.push(TransactionInput {
                prev_tx_hash,
                prev_output_index,
                script,
            });
        }

        // outputs count
        let out_count_bytes: [u8; 4] = bytes[offset..offset + 4]
            .try_into()
            .map_err(|_| ZetaError::SerializationError("invalid output count".to_string()))?;
        let out_count = u32::from_be_bytes(out_count_bytes) as usize;
        offset += 4;

        let mut outputs = Vec::with_capacity(out_count);
        for _ in 0..out_count {
            // value
            let val_bytes: [u8; 8] = bytes[offset..offset + 8]
                .try_into()
                .map_err(|_| ZetaError::SerializationError("invalid value".to_string()))?;
            let value = u64::from_be_bytes(val_bytes);
            offset += 8;
            // recipient
            let rec_arr: [u8; 32] = bytes[offset..offset + 32]
                .try_into()
                .map_err(|_| ZetaError::SerializationError("invalid recipient".to_string()))?;
            let recipient = Hash256::from_bytes(rec_arr);
            offset += 32;
            // script len
            let script_len_bytes: [u8; 4] = bytes[offset..offset + 4]
                .try_into()
                .map_err(|_| ZetaError::SerializationError("invalid script len".to_string()))?;
            let script_len = u32::from_be_bytes(script_len_bytes) as usize;
            offset += 4;
            if offset + script_len > bytes.len() {
                return Err(ZetaError::SerializationError(
                    "transaction truncated (output script)".to_string(),
                ));
            }
            let script = bytes[offset..offset + script_len].to_vec();
            offset += script_len;

            outputs.push(TransactionOutput {
                value,
                recipient,
                script,
            });
        }

        // lock_time
        let lock_bytes: [u8; 4] = bytes[offset..offset + 4]
            .try_into()
            .map_err(|_| ZetaError::SerializationError("invalid lock_time".to_string()))?;
        let lock_time = u32::from_be_bytes(lock_bytes);
        offset += 4;

        // nonce
        let nonce_bytes: [u8; 8] = bytes[offset..offset + 8]
            .try_into()
            .map_err(|_| ZetaError::SerializationError("invalid nonce".to_string()))?;
        let nonce = u64::from_be_bytes(nonce_bytes);
        offset += 8;

        // signature len
        if offset + 4 > bytes.len() {
            return Err(ZetaError::SerializationError(
                "transaction truncated (sig len)".to_string(),
            ));
        }
        let sig_len_bytes: [u8; 4] = bytes[offset..offset + 4]
            .try_into()
            .map_err(|_| ZetaError::SerializationError("invalid sig len".to_string()))?;
        let sig_len = u32::from_be_bytes(sig_len_bytes) as usize;
        offset += 4;
        if offset + sig_len > bytes.len() {
            return Err(ZetaError::SerializationError(
                "transaction truncated (sig)".to_string(),
            ));
        }
        let signature = bytes[offset..offset + sig_len].to_vec();

        Ok(Transaction {
            version,
            inputs,
            outputs,
            lock_time,
            nonce,
            signature,
        })
    }
}

impl Serializable for Transaction {
    fn to_bytes(&self) -> Result<Vec<u8>, ZetaError> {
        self.to_bytes_internal()
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self, ZetaError> {
        Self::from_bytes_internal(bytes)
    }
}

impl Hashable for Transaction {
    fn hash(&self) -> zeta_common::hash::Hash256 {
        // Use zeta-crypto's BLAKE3 for canonical transaction hash
        let signing = match self.to_signing_bytes() {
            Ok(b) => b,
            Err(_) => return zeta_common::hash::Hash256::from_bytes([0u8; 32]),
        };
        let h = zeta_crypto::hash::Hash::digest(&signing);
        h.to_zeta_hash()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zeta_common::hash::Hash256;

    #[test]
    fn tx_roundtrip_serialization() {
        let inp = TransactionInput {
            prev_tx_hash: Hash256::from_bytes([1u8; 32]),
            prev_output_index: 0,
            script: vec![0x51, 0x52],
        };
        let out = TransactionOutput {
            value: 1000u64,
            recipient: Hash256::from_bytes([2u8; 32]),
            script: vec![0x51],
        };
        let tx = Transaction::new(1, vec![inp], vec![out], 0);
        // no signature yet
        let bytes = tx.to_bytes_internal().unwrap();
        let recovered = Transaction::from_bytes_internal(&bytes).unwrap();
        assert_eq!(tx, recovered);
    }

    #[test]
    fn tx_hash_length() {
        let inp = TransactionInput {
            prev_tx_hash: Hash256::from_bytes([1u8; 32]),
            prev_output_index: 1,
            script: vec![],
        };
        let out = TransactionOutput {
            value: 500u64,
            recipient: Hash256::from_bytes([3u8; 32]),
            script: vec![],
        };
        let tx = Transaction::new(1, vec![inp], vec![out], 0);
        let h = tx.hash();
        assert_eq!(h.as_bytes().len(), 32);
    }
}
