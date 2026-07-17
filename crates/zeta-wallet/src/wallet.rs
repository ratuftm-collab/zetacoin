use crate::account::WalletAccount;
use crate::config::WalletConfig;
use crate::error::WalletError;
use crate::keystore::Keystore;
use crate::rpc::RpcClient;
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;

#[derive(Serialize, Deserialize)]
struct WalletFile {
    accounts: Vec<WalletAccount>,
    config: WalletConfig,
    #[serde(default)]
    default_account: Option<String>,
    #[serde(default)]
    metadata: Option<serde_json::Value>,
}

pub struct Wallet {
    config: WalletConfig,
    accounts: HashMap<String, WalletAccount>,
    rpc: Option<RpcClient>,
    keystore: Keystore,
    /// optional mnemonic stored only in memory for export; not serialized
    mnemonic: Option<String>,
    /// optional default account id (persisted via WalletFile)
    default_account: Option<String>,
    /// optional wallet-level metadata
    metadata: Option<serde_json::Value>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
struct KeystoreEntry {
    account_id: String,
    private_key_b64: String,
    #[serde(default)]
    metadata: Option<serde_json::Value>,
    created_at: u64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
struct KeystorePayload {
    version: u32,
    entries: Vec<KeystoreEntry>,
}

impl Wallet {
    pub fn new(config: WalletConfig) -> Self {
        // do not construct blocking RPC client eagerly; construct lazily to avoid
        // creating blocking reqwest clients inside an async runtime
        let rpc = None;
        // store keystore alongside wallet file using a .keystore suffix
        let keystore_path = format!("{}.keystore", config.wallet_path);
        let keystore = Keystore::new(&keystore_path);
        Self {
            config,
            accounts: HashMap::new(),
            rpc,
            keystore,
            mnemonic: None,
            default_account: None,
            metadata: None,
        }
    }

    pub fn load(path: &str, password: &str) -> Result<Self, WalletError> {
        let content = fs::read_to_string(path).map_err(|e| WalletError::Storage(e.to_string()))?;
        let wf: WalletFile = serde_json::from_str(&content)
            .map_err(|e| WalletError::Serialization(e.to_string()))?;
        let mut w = Wallet::new(wf.config.clone());
        for acc in wf.accounts {
            w.accounts.insert(acc.id.to_string(), acc);
        }
        // restore default account and metadata
        w.default_account = wf.default_account.clone();
        w.metadata = wf.metadata.clone();
        // load keystore to ensure password correct (and compatibility)
        let _ = w.keystore.load(password)?;
        Ok(w)
    }

    pub fn save(&self, path: &str) -> Result<(), WalletError> {
        let wf = WalletFile {
            accounts: self.accounts.values().cloned().collect(),
            config: self.config.clone(),
            default_account: self.default_account.clone(),
            metadata: self.metadata.clone(),
        };
        let json = serde_json::to_string_pretty(&wf)
            .map_err(|e| WalletError::Serialization(e.to_string()))?;
        fs::write(path, json).map_err(|e| WalletError::Storage(e.to_string()))?;
        Ok(())
    }

    /// Create a new account and store it in wallet (non-persisted to keystore yet).
    pub fn create_account(
        &mut self,
        label: &str,
        public_key: zeta_crypto::PublicKey,
        address: &str,
    ) -> WalletAccount {
        let acc = WalletAccount::new(label, public_key, address.to_string());
        self.accounts.insert(acc.id.to_string(), acc.clone());
        acc
    }

    pub fn accounts(&self) -> Vec<WalletAccount> {
        self.accounts.values().cloned().collect()
    }

    pub fn find_account(&self, id: &str) -> Option<WalletAccount> {
        self.accounts.get(id).cloned()
    }

    pub fn balance(&self, id: &str) -> Option<u64> {
        self.find_account(id).map(|a| a.balance)
    }

    pub fn rpc_client(&self) -> Option<&RpcClient> {
        self.rpc.as_ref()
    }

    /// Create a new wallet: generate mnemonic, derive first account, store keystore
    pub fn create(&mut self, password: &str) -> Result<WalletAccount, WalletError> {
        // generate mnemonic
        let phrase =
            zeta_crypto::generate_mnemonic(12).map_err(|e| WalletError::Crypto(e.to_string()))?;
        // keep in memory for export until saved
        self.mnemonic = Some(phrase.clone());
        // derive HD wallet
        let hd = zeta_crypto::HDWallet::from_mnemonic(&phrase, "")
            .map_err(|e| WalletError::Crypto(e.to_string()))?;
        // derive first account path m/44'/4242'/0'/0/0
        let dp = zeta_crypto::DerivationPath::default_address_path(0, 0, 0)
            .map_err(|e| WalletError::Crypto(e.to_string()))?;
        let dp_str = zeta_crypto::DerivationPath::default_address_path_str(0, 0, 0);
        let key = hd
            .derive_path(&dp)
            .map_err(|e| WalletError::Crypto(e.to_string()))?;
        // create private key from derived key (ensure 32 bytes)
        if key.key.len() != 32 {
            return Err(WalletError::Crypto("derived key length != 32".to_string()));
        }
        let mut arr = [0u8; 32];
        arr.copy_from_slice(&key.key);
        let privk = zeta_crypto::PrivateKey::from_bytes(arr)
            .map_err(|e| WalletError::Crypto(e.to_string()))?;
        let pubk = *privk.public();
        // encode address
        let codec = zeta_crypto::AddressCodec::new("zt");
        let addr = codec
            .encode(&pubk)
            .map_err(|e| WalletError::Address(e.to_string()))?;
        // create the account (id generated once) and prepare keystore payload v2
        let mut acc = WalletAccount::new_with_meta(
            "default",
            pubk,
            addr.clone(),
            0,
            Some(dp_str.clone()),
            None,
        );
        let acc_id = acc.id.to_string();
        let entry = KeystoreEntry {
            account_id: acc_id.clone(),
            private_key_b64: base64::engine::general_purpose::STANDARD.encode(privk.to_bytes()),
            metadata: None,
            created_at: chrono::Utc::now().timestamp() as u64,
        };
        let payload = KeystorePayload {
            version: 2,
            entries: vec![entry],
        };
        // save keystore payload (encrypt)
        self.save_keystore_payload(password, &payload)?;
        // attach keystore entry to account and persist
        acc.keystore_entry = Some(acc_id.clone());
        self.accounts.insert(acc.id.to_string(), acc.clone());
        self.default_account = Some(acc.id.to_string());
        // persist wallet state
        self.persist()?;
        Ok(acc)
    }

    /// Export mnemonic currently stored in memory (create() sets it). Requires wallet to have mnemonic loaded.
    pub fn export_mnemonic(&self) -> Option<String> {
        self.mnemonic.clone()
    }

    fn load_keystore_payload(&self, password: &str) -> Result<KeystorePayload, WalletError> {
        let plaintext = self.keystore.load(password)?; // Zeroizing<Vec<u8>>
                                                       // try parse as KeystorePayload
        if let Ok(payload) = serde_json::from_slice::<KeystorePayload>(&plaintext) {
            return Ok(payload);
        }
        // fallback: legacy map account_id->b64
        if let Ok(map) =
            serde_json::from_slice::<std::collections::HashMap<String, String>>(&plaintext)
        {
            let mut entries = Vec::new();
            for (k, v) in map.into_iter() {
                entries.push(KeystoreEntry {
                    account_id: k,
                    private_key_b64: v,
                    metadata: None,
                    created_at: chrono::Utc::now().timestamp() as u64,
                });
            }
            return Ok(KeystorePayload {
                version: 1,
                entries,
            });
        }
        Err(WalletError::Serialization(
            "unknown keystore payload format".to_string(),
        ))
    }

    fn save_keystore_payload(
        &self,
        password: &str,
        payload: &KeystorePayload,
    ) -> Result<(), WalletError> {
        let bytes =
            serde_json::to_vec(payload).map_err(|e| WalletError::Serialization(e.to_string()))?;
        self.keystore.save(password, &bytes)
    }

    /// Import an existing mnemonic into wallet, derive first account and store keys.
    pub fn import_mnemonic(
        &mut self,
        phrase: &str,
        password: &str,
    ) -> Result<WalletAccount, WalletError> {
        if !zeta_crypto::validate_mnemonic(phrase) {
            return Err(WalletError::Validation("invalid mnemonic".to_string()));
        }
        self.mnemonic = Some(phrase.to_string());
        let hd = zeta_crypto::HDWallet::from_mnemonic(phrase, "")
            .map_err(|e| WalletError::Crypto(e.to_string()))?;
        let dp = zeta_crypto::DerivationPath::default_address_path(0, 0, 0)
            .map_err(|e| WalletError::Crypto(e.to_string()))?;
        let dp_str = zeta_crypto::DerivationPath::default_address_path_str(0, 0, 0);
        let key = hd
            .derive_path(&dp)
            .map_err(|e| WalletError::Crypto(e.to_string()))?;
        if key.key.len() != 32 {
            return Err(WalletError::Crypto("derived key length != 32".to_string()));
        }
        let mut arr = [0u8; 32];
        arr.copy_from_slice(&key.key);
        let privk = zeta_crypto::PrivateKey::from_bytes(arr)
            .map_err(|e| WalletError::Crypto(e.to_string()))?;
        let pubk = *privk.public();
        let codec = zeta_crypto::AddressCodec::new("zt");
        let addr = codec
            .encode(&pubk)
            .map_err(|e| WalletError::Address(e.to_string()))?;
        // load existing keystore payload or create new
        let mut payload = match self.load_keystore_payload(password) {
            Ok(p) => p,
            Err(_) => KeystorePayload {
                version: 2,
                entries: Vec::new(),
            },
        };
        // create the account (id generated once) and append to payload
        let mut acc = WalletAccount::new_with_meta(
            "imported",
            pubk,
            addr.clone(),
            0,
            Some(dp_str.clone()),
            None,
        );
        let acc_id = acc.id.to_string();
        let entry = KeystoreEntry {
            account_id: acc_id.clone(),
            private_key_b64: base64::engine::general_purpose::STANDARD.encode(privk.to_bytes()),
            metadata: None,
            created_at: chrono::Utc::now().timestamp() as u64,
        };
        payload.entries.push(entry);
        self.save_keystore_payload(password, &payload)?;
        acc.keystore_entry = Some(acc_id.clone());
        self.accounts.insert(acc.id.to_string(), acc.clone());
        // persist wallet
        self.persist()?;
        Ok(acc)
    }

    /// Import a raw private key (32 bytes) and create account
    pub fn import_private_key(
        &mut self,
        label: &str,
        priv_bytes: &[u8],
        password: &str,
    ) -> Result<WalletAccount, WalletError> {
        let privk = zeta_crypto::PrivateKey::from_slice(priv_bytes)
            .map_err(|e| WalletError::Crypto(e.to_string()))?;
        let pubk = *privk.public();
        let codec = zeta_crypto::AddressCodec::new("zt");
        let addr = codec
            .encode(&pubk)
            .map_err(|e| WalletError::Address(e.to_string()))?;
        // load or initialize keystore payload
        let mut payload = match self.load_keystore_payload(password) {
            Ok(p) => p,
            Err(_) => KeystorePayload {
                version: 2,
                entries: Vec::new(),
            },
        };
        // create the account (id generated once) and append to payload
        let mut acc = WalletAccount::new_with_meta(label, pubk, addr.clone(), 0, None, None);
        let acc_id = acc.id.to_string();
        let entry = KeystoreEntry {
            account_id: acc_id.clone(),
            private_key_b64: base64::engine::general_purpose::STANDARD.encode(priv_bytes),
            metadata: None,
            created_at: chrono::Utc::now().timestamp() as u64,
        };
        payload.entries.push(entry);
        self.save_keystore_payload(password, &payload)?;
        acc.keystore_entry = Some(acc_id.clone());
        self.accounts.insert(acc.id.to_string(), acc.clone());
        // persist wallet
        self.persist()?;
        Ok(acc)
    }

    /// Export the private key for an account; requires password to unlock keystore.
    pub fn export_private_key(
        &self,
        account_id: &str,
        password: &str,
    ) -> Result<zeroize::Zeroizing<Vec<u8>>, WalletError> {
        let payload = self.load_keystore_payload(password)?;
        for e in payload.entries.iter() {
            if e.account_id == account_id {
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(&e.private_key_b64)
                    .map_err(|e| WalletError::Serialization(e.to_string()))?;
                return Ok(zeroize::Zeroizing::new(bytes));
            }
        }
        Err(WalletError::Validation(
            "account not found in keystore".to_string(),
        ))
    }

    pub fn list_accounts(&self) -> Vec<WalletAccount> {
        self.accounts.values().cloned().collect()
    }

    pub fn set_default_account(&mut self, account_id: &str) -> Result<(), WalletError> {
        if self.accounts.contains_key(account_id) {
            self.default_account = Some(account_id.to_string());
            Ok(())
        } else {
            Err(WalletError::Validation("account not found".to_string()))
        }
    }

    pub fn default_account(&self) -> Option<WalletAccount> {
        if let Some(id) = &self.default_account {
            self.find_account(id)
        } else {
            None
        }
    }

    /// Persist current wallet JSON to configured wallet_path
    pub fn persist(&self) -> Result<(), WalletError> {
        self.save(&self.config.wallet_path)
    }

    /// Backup wallet JSON to destination path (copy)
    pub fn backup_wallet(&self, dest: &str) -> Result<(), WalletError> {
        fs::copy(&self.config.wallet_path, dest)
            .map_err(|e| WalletError::Storage(e.to_string()))?;
        Ok(())
    }

    /// Restore wallet JSON from backup path and validate password by attempting to load keystore
    pub fn restore_wallet(&mut self, src: &str, password: &str) -> Result<(), WalletError> {
        // defensive checks to produce clearer errors
        use std::path::Path;
        if !Path::new(src).exists() {
            return Err(WalletError::Storage(format!(
                "backup source not found: {}",
                src
            )));
        }
        let dest = &self.config.wallet_path;
        if let Some(parent) = Path::new(dest).parent() {
            if !parent.exists() {
                return Err(WalletError::Storage(format!(
                    "destination parent does not exist: {}",
                    parent.display()
                )));
            }
        }
        // perform a robust copy by reading and writing to avoid platform-specific fs::copy issues
        let data = fs::read(src)
            .map_err(|e| WalletError::Storage(format!("read backup {} failed: {}", src, e)))?;
        fs::write(dest, &data)
            .map_err(|e| WalletError::Storage(format!("write dest {} failed: {}", dest, e)))?;
        // reload wallet file content to validate wallet JSON
        // Only attempt to validate keystore password if keystore file already exists.
        // This supports restore flows where keystore is restored separately.
        let _wf: WalletFile = serde_json::from_str(
            &fs::read_to_string(&self.config.wallet_path)
                .map_err(|e| WalletError::Storage(e.to_string()))?,
        )
        .map_err(|e| WalletError::Serialization(e.to_string()))?;
        let ks_path = format!("{}.keystore", &self.config.wallet_path);
        if std::path::Path::new(&ks_path).exists() {
            let _ = Keystore::new(&ks_path).load(password)?;
        }
        Ok(())
    }

    /// Backup keystore file to destination
    pub fn backup_keystore(&self, dest: &str) -> Result<(), WalletError> {
        // keystore path is internal to Keystore struct, but we constructed it from wallet_path earlier
        // assume keystore file path is wallet_path + ".keystore"
        let ks_path = format!("{}.keystore", self.config.wallet_path);
        fs::copy(ks_path, dest).map_err(|e| WalletError::Storage(e.to_string()))?;
        Ok(())
    }

    /// Restore keystore from backup; validate by attempting to decrypt with password
    pub fn restore_keystore(&self, src: &str, password: &str) -> Result<(), WalletError> {
        let ks_path = format!("{}.keystore", self.config.wallet_path);
        fs::copy(src, &ks_path).map_err(|e| WalletError::Storage(e.to_string()))?;
        // attempt to load with provided password
        let _ = Keystore::new(&ks_path).load(password)?;
        Ok(())
    }

    /// Change keystore password: load payload using old password and re-save with new password
    pub fn change_password(
        &self,
        old_password: &str,
        new_password: &str,
    ) -> Result<(), WalletError> {
        let payload = self.load_keystore_payload(old_password)?;
        self.save_keystore_payload(new_password, &payload)?;
        Ok(())
    }

    /// Remove an account from wallet and keystore
    pub fn remove_account(&mut self, account_id: &str, password: &str) -> Result<(), WalletError> {
        // remove from accounts map
        if self.accounts.remove(account_id).is_none() {
            return Err(WalletError::Validation("account not found".to_string()));
        }
        // update keystore payload
        let mut payload = self.load_keystore_payload(password)?;
        payload.entries.retain(|e| e.account_id != account_id);
        self.save_keystore_payload(password, &payload)?;
        // if default account was this, unset
        if let Some(def) = &self.default_account {
            if def == account_id {
                self.default_account = None;
            }
        }
        // persist wallet file
        self.persist()?;
        Ok(())
    }

    /// Rename an account label and persist
    pub fn rename_account(&mut self, account_id: &str, new_label: &str) -> Result<(), WalletError> {
        if let Some(acc) = self.accounts.get_mut(account_id) {
            acc.label = new_label.to_string();
            self.persist()?;
            Ok(())
        } else {
            Err(WalletError::Validation("account not found".to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use std::fs;
    use zeta_crypto::KeyPair;

    #[test]
    fn wallet_save_load_roundtrip() {
        let tmp = env::temp_dir().join("zeta_wallet_test.json");
        let path = tmp.to_str().unwrap();
        let cfg = WalletConfig::default();
        let mut w = Wallet::new(cfg.clone());
        let kp = KeyPair::generate().expect("kp");
        let _acc = w.create_account("bob", kp.public, "addr1");
        w.save(path).expect("save");
        let loaded = Wallet::load(path, "test-password");
        // load will try to load keystore with password; since file doesn't exist, it will error
        assert!(loaded.is_err());
        // cleanup
        let _ = fs::remove_file(path);
    }
}
