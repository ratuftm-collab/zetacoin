//! Ed25519 key management for Zeta Coin.
//!
//! Security notes:
//! - Private key material is stored in a zeroizing wrapper to avoid leaving
//!   secret bytes in memory after drop. Private keys do not implement
//!   Debug/Display to avoid accidental leakage.

use core::fmt;
use ed25519_dalek::{
    Keypair, PublicKey as DalekPublicKey, SecretKey as DalekSecretKey, Signature as DalekSignature,
    Signer, Verifier,
};
use rand::rngs::OsRng;
use zeroize::Zeroizing;
use zeta_common::ZetaError;

/// PrivateKey wraps the secret 32-byte Ed25519 secret scalar.
pub struct PrivateKey {
    secret: Zeroizing<[u8; 32]>,
    public: PublicKey,
}

impl PrivateKey {
    /// Generate a new private key using the OS CSPRNG.
    pub fn generate() -> Result<Self, ZetaError> {
        let mut csprng = OsRng;
        let kp = Keypair::generate(&mut csprng);
        let secret_bytes = kp.secret.to_bytes();
        let public = PublicKey::from_bytes(kp.public.to_bytes());
        Ok(PrivateKey {
            secret: Zeroizing::new(secret_bytes),
            public,
        })
    }

    /// Create a PrivateKey from raw 32-byte secret.
    pub fn from_bytes(bytes: [u8; 32]) -> Result<Self, ZetaError> {
        // derive public key
        let secret = DalekSecretKey::from_bytes(&bytes)
            .map_err(|e| ZetaError::InvalidPrivateKey(e.to_string()))?;
        let public_dalek = DalekPublicKey::from(&secret);
        let public = PublicKey::from_bytes(public_dalek.to_bytes());
        Ok(PrivateKey {
            secret: Zeroizing::new(bytes),
            public,
        })
    }

    /// Create a PrivateKey from a byte slice with validation.
    pub fn from_slice(s: &[u8]) -> Result<Self, ZetaError> {
        if s.len() != 32 {
            return Err(ZetaError::InvalidPrivateKey(
                "private key must be 32 bytes".into(),
            ));
        }
        let mut arr = [0u8; 32];
        arr.copy_from_slice(s);
        PrivateKey::from_bytes(arr)
    }

    /// Sign a message and return a Signature.
    pub fn sign(&self, msg: &[u8]) -> Result<crate::signature::Signature, ZetaError> {
        // Reconstruct Keypair temporarily for signing
        let mut kp_bytes = [0u8; 64];
        kp_bytes[..32].copy_from_slice(&*self.secret);
        kp_bytes[32..].copy_from_slice(self.public.as_bytes());
        let kp = Keypair::from_bytes(&kp_bytes)
            .map_err(|e| ZetaError::InvalidPrivateKey(e.to_string()))?;
        let sig: DalekSignature = kp.sign(msg);
        Ok(crate::signature::Signature::from_bytes(sig.to_bytes()))
    }

    /// Access public key corresponding to this private key.
    pub fn public(&self) -> &PublicKey {
        &self.public
    }

    /// Get raw secret bytes (careful: returns a copy). Prefer using sign().
    pub fn to_bytes(&self) -> [u8; 32] {
        *self.secret
    }
}

impl fmt::Debug for PrivateKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PrivateKey")
            .field("secret", &"<redacted>")
            .finish()
    }
}

/// PublicKey wrapper for Ed25519 public keys.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PublicKey([u8; 32]);

impl PublicKey {
    /// Create from raw bytes
    pub fn from_bytes(b: [u8; 32]) -> Self {
        PublicKey(b)
    }

    /// Create a PublicKey from a byte slice with validation.
    pub fn from_slice(s: &[u8]) -> Result<Self, ZetaError> {
        if s.len() != 32 {
            return Err(ZetaError::InvalidPublicKey(
                "public key must be 32 bytes".into(),
            ));
        }
        let mut arr = [0u8; 32];
        arr.copy_from_slice(s);
        // validate via dalek
        DalekPublicKey::from_bytes(&arr).map_err(|e| ZetaError::InvalidPublicKey(e.to_string()))?;
        Ok(PublicKey(arr))
    }

    /// Borrow bytes as a reference to avoid copies.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Verify a signature against a message
    pub fn verify(&self, msg: &[u8], sig: &crate::signature::Signature) -> Result<(), ZetaError> {
        let pk = DalekPublicKey::from_bytes(&self.0)
            .map_err(|e| ZetaError::InvalidPublicKey(e.to_string()))?;
        let dalek_sig = DalekSignature::from_bytes(&sig.as_bytes())
            .map_err(|e| ZetaError::InvalidSignature(e.to_string()))?;
        pk.verify(msg, &dalek_sig)
            .map_err(|_| ZetaError::InvalidSignature("signature verification failed".into()))
    }
}

impl fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PublicKey({})", hex::encode(self.0))
    }
}

/// KeyPair convenience object.
pub struct KeyPair {
    /// The private key for signing. Kept secret.
    pub private: PrivateKey,
    /// The public key corresponding to the private key.
    pub public: PublicKey,
}

impl KeyPair {
    /// Generate a new keypair.
    pub fn generate() -> Result<Self, ZetaError> {
        let privk = PrivateKey::generate()?;
        let pubk = *privk.public();
        Ok(KeyPair {
            private: privk,
            public: pubk,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generate_and_sign() {
        let kp = KeyPair::generate().unwrap();
        let msg = b"hello";
        let sig = kp.private.sign(msg).unwrap();
        kp.public.verify(msg, &sig).unwrap();
    }

    #[test]
    fn invalid_private_key_bytes() {
        let short = [0u8; 10];
        let res = PrivateKey::from_slice(&short);
        assert!(res.is_err());
    }

    #[test]
    fn invalid_public_key_bytes() {
        let short = [0u8; 10];
        let res = PublicKey::from_slice(&short);
        assert!(res.is_err());
    }

    #[test]
    fn empty_and_large_message_signing() {
        let kp = KeyPair::generate().unwrap();
        // empty
        let sig = kp.private.sign(&[]).unwrap();
        assert!(kp.public.verify(&[], &sig).is_ok());
        // large message (~1MB)
        let large = vec![0u8; 1_000_000];
        let sig2 = kp.private.sign(&large).unwrap();
        assert!(kp.public.verify(&large, &sig2).is_ok());
    }

    #[test]
    fn signature_verification_failure() {
        let kp = KeyPair::generate().unwrap();
        let sig = kp.private.sign(b"one").unwrap();
        // verify against different message
        let res = kp.public.verify(b"two", &sig);
        assert!(res.is_err());
    }
}
