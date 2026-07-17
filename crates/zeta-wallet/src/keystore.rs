use crate::error::WalletError;
use argon2::{password_hash::SaltString, Argon2, PasswordHasher};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Write;
use zeroize::Zeroizing;

#[derive(Serialize, Deserialize)]
struct KeystoreFile {
    pub accounts: Vec<String>,
    pub salt: String,
    pub nonce: String,
    pub ciphertext: String,
    pub created_at: u64,
    pub version: u32,
}

pub struct Keystore {
    path: String,
}

impl Keystore {
    pub fn new(path: &str) -> Self {
        Self {
            path: path.to_string(),
        }
    }

    /// Encrypt and save private blob
    pub fn save(&self, password: &str, accounts: &[u8]) -> Result<(), WalletError> {
        // derive a salt and argon2 hash
        let salt = SaltString::generate(&mut rand::thread_rng());
        let argon2 = Argon2::default();
        let pw_hash = argon2
            .hash_password(password.as_bytes(), &salt)
            .map_err(|e| WalletError::Crypto(e.to_string()))?;
        let binding = pw_hash
            .hash
            .ok_or_else(|| WalletError::Crypto("argon2 returned no hash".to_string()))?;
        let hash_bytes = binding.as_bytes();

        let key = blake3::hash(hash_bytes).as_bytes()[..32].to_vec();
        let cipher = ChaCha20Poly1305::new_from_slice(&key)
            .map_err(|e| WalletError::Crypto(e.to_string()))?;
        let mut nonce_bytes = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);

        let ciphertext = cipher
            .encrypt(nonce, accounts)
            .map_err(|e| WalletError::Crypto(e.to_string()))?;

        let file = KeystoreFile {
            accounts: vec![],
            salt: salt.as_str().to_string(),
            nonce: base64::Engine::encode(&base64::engine::general_purpose::STANDARD, nonce_bytes),
            ciphertext: base64::Engine::encode(
                &base64::engine::general_purpose::STANDARD,
                ciphertext.as_slice(),
            ),
            created_at: chrono::Utc::now().timestamp() as u64,
            version: 1,
        };

        let json = serde_json::to_vec_pretty(&file)
            .map_err(|e| WalletError::Serialization(e.to_string()))?;
        let mut f = File::create(&self.path).map_err(|e| WalletError::Storage(e.to_string()))?;
        f.write_all(&json)
            .map_err(|e| WalletError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn load(&self, password: &str) -> Result<Zeroizing<Vec<u8>>, WalletError> {
        let data =
            fs::read_to_string(&self.path).map_err(|e| WalletError::Storage(e.to_string()))?;
        let file: KeystoreFile =
            serde_json::from_str(&data).map_err(|e| WalletError::Serialization(e.to_string()))?;
        let salt_str = file.salt;
        let nonce_bytes =
            base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &file.nonce)
                .map_err(|e| WalletError::Serialization(e.to_string()))?;
        let ciphertext =
            base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &file.ciphertext)
                .map_err(|e| WalletError::Serialization(e.to_string()))?;

        let salt =
            SaltString::new(&salt_str).map_err(|e| WalletError::Serialization(e.to_string()))?;
        let argon2 = Argon2::default();
        let pw_hash = argon2
            .hash_password(password.as_bytes(), &salt)
            .map_err(|e| WalletError::Crypto(e.to_string()))?;
        let binding = pw_hash
            .hash
            .ok_or_else(|| WalletError::Crypto("argon2 returned no hash".to_string()))?;
        let hash_bytes = binding.as_bytes();

        let key = blake3::hash(hash_bytes).as_bytes()[..32].to_vec();
        let cipher = ChaCha20Poly1305::new_from_slice(&key)
            .map_err(|e| WalletError::Crypto(e.to_string()))?;
        let nonce = Nonce::from_slice(&nonce_bytes);
        let plaintext = cipher
            .decrypt(nonce, ciphertext.as_ref())
            .map_err(|e| WalletError::Crypto(e.to_string()))?;
        Ok(Zeroizing::new(plaintext))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use std::fs;

    #[test]
    fn keystore_save_load_roundtrip() {
        let tmp = env::temp_dir().join("zeta_wallet_keystore_test.json");
        let path = tmp.to_str().unwrap();
        let ks = Keystore::new(path);
        let password = "test-password";
        let secret = b"this is a secret blob".to_vec();

        // save
        ks.save(password, &secret).expect("save");
        // load
        let recovered = ks.load(password).expect("load");
        assert_eq!(&*recovered, &secret);

        // wrong password fails
        let bad = ks.load("wrong-password");
        assert!(bad.is_err());

        // cleanup
        let _ = fs::remove_file(path);
    }
}
