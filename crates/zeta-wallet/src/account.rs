use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;
use zeta_crypto::PublicKey;

/// WalletAccount represents a single account derived from the HD wallet.
///
/// New fields are optional and have defaults to preserve backward
/// compatibility with older wallet files.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WalletAccount {
    pub id: Uuid,
    pub label: String,
    pub public_key: [u8; 32],
    pub address: String,
    #[serde(default)]
    pub account_index: u32,
    #[serde(default)]
    pub derivation_path: Option<String>,
    #[serde(default)]
    pub keystore_entry: Option<String>,
    #[serde(default)]
    pub balance: u64,
    #[serde(default)]
    pub nonce: u64,
    #[serde(default)]
    pub metadata: Option<Value>,
}

impl WalletAccount {
    /// Create a new WalletAccount with derivation metadata.
    pub fn new_with_meta(
        label: &str,
        public_key: PublicKey,
        address: String,
        account_index: u32,
        derivation_path: Option<String>,
        keystore_entry: Option<String>,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            label: label.to_string(),
            public_key: *public_key.as_bytes(),
            address,
            account_index,
            derivation_path,
            keystore_entry,
            balance: 0,
            nonce: 0,
            metadata: None,
        }
    }

    /// Backwards compatible constructor
    pub fn new(label: &str, public_key: PublicKey, address: String) -> Self {
        Self::new_with_meta(label, public_key, address, 0, None, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zeta_crypto::KeyPair;

    #[test]
    fn wallet_account_new() {
        let kp = KeyPair::generate().expect("keypair");
        let addr = "zeta1testaddress".to_string();
        let acc = WalletAccount::new("alice", kp.public, addr.clone());
        assert_eq!(acc.label, "alice");
        assert_eq!(acc.address, addr);
        assert_eq!(acc.balance, 0);
    }
}
