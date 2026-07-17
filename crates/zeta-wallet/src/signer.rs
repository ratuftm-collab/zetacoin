use crate::error::WalletError;
use zeta_block::Transaction;
use zeta_crypto::{hash::Hash as CryptoHash, PrivateKey};

pub struct TransactionSigner {}

impl TransactionSigner {
    pub fn sign(tx: &mut Transaction, privkey: &PrivateKey) -> Result<(), WalletError> {
        // Obtain canonical signing bytes from Transaction (excludes signature)
        let signing_bytes = tx
            .to_signing_bytes()
            .map_err(|e| WalletError::Serialization(e.to_string()))?;

        // Compute canonical digest (use zeta-crypto's BLAKE3)
        let digest = CryptoHash::digest(&signing_bytes);

        // Sign the digest bytes
        let sig = privkey
            .sign(digest.as_bytes())
            .map_err(|e| WalletError::Signing(e.to_string()))?;

        tx.signature = sig.as_bytes().to_vec();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zeta_common::hash::Hash256;
    use zeta_crypto::KeyPair;

    #[test]
    fn sign_and_verify_transaction() {
        // build simple tx
        let inp = zeta_block::TransactionInput {
            prev_tx_hash: Hash256::from_bytes([1u8; 32]),
            prev_output_index: 0,
            script: vec![],
        };
        let out = zeta_block::TransactionOutput {
            value: 1000u64,
            recipient: Hash256::from_bytes([2u8; 32]),
            script: vec![],
        };
        let mut tx = Transaction::new(1, vec![inp], vec![out], 0);

        let kp = KeyPair::generate().expect("keypair");
        let privk = &kp.private;
        let pubk = kp.public;

        TransactionSigner::sign(&mut tx, privk).expect("sign");
        assert!(!tx.signature.is_empty());

        // verify: compute digest and verify using public key
        let signing_bytes = tx.to_signing_bytes().expect("signing bytes");
        let digest = CryptoHash::digest(&signing_bytes);
        let sig = zeta_crypto::Signature::try_from(tx.signature.as_slice()).expect("sig parse");
        pubk.verify(digest.as_bytes(), &sig).expect("verify");
    }
}
