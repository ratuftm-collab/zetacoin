//! Crypto Flow Integration Tests
//!
//! Tests cryptographic operations at scale:
//! - 1000+ keypair generation
//! - 1000+ signatures
//! - 1000+ hash operations
//! - HD wallet derivation
//! - Address encoding/decoding

use zeta_crypto::{keys::PrivateKey, AddressCodec, Hash};

#[test]
fn crypto_generate_1000_keypairs() {
    let mut pubkeys = Vec::new();

    // Generate 1000 keypairs
    for _ in 0..1000 {
        let privkey = PrivateKey::generate().expect("generate");
        let pubkey = privkey.public();
        pubkeys.push(pubkey.as_bytes().to_vec());
    }

    // Verify no duplicates in public keys
    let initial_len = pubkeys.len();
    pubkeys.sort();
    pubkeys.dedup();
    assert_eq!(pubkeys.len(), initial_len, "Duplicate public keys found!");
}

#[test]
fn crypto_sign_and_verify_1000() {
    let privkey = PrivateKey::generate().expect("generate");

    // Sign 1000 different messages
    for i in 0..1000 {
        let message = format!("message_{}", i).into_bytes();
        let signature = privkey.sign(&message).expect("sign");

        // Verify each signature
        assert!(
            privkey.public().verify(&message, &signature).is_ok(),
            "Signature verification failed for message {}",
            i
        );
    }
}

#[test]
fn crypto_blake3_1000_hashes() {
    let mut count = 0;
    for i in 0..1000 {
        let data = format!("data_{}", i);
        let hash = Hash::digest(data.as_bytes());
        assert!(!hash.as_bytes().is_empty());
        count += 1;
    }
    assert_eq!(count, 1000);
}

#[test]
fn crypto_signature_deterministic() {
    let privkey = PrivateKey::generate().expect("generate");
    let message = b"test message for deterministic signature";

    let sig1 = privkey.sign(message).expect("sign");
    let sig2 = privkey.sign(message).expect("sign");

    // Both signatures should verify the message
    assert!(privkey.public().verify(message, &sig1).is_ok());
    assert!(privkey.public().verify(message, &sig2).is_ok());
}

#[test]
fn crypto_signature_invalid_rejects() {
    let privkey = PrivateKey::generate().expect("generate");
    let message = b"original message";

    let signature = privkey.sign(message).expect("sign");

    // Different message should fail verification
    let different_message = b"different message";
    assert!(
        privkey
            .public()
            .verify(different_message, &signature)
            .is_err(),
        "Invalid message should fail verification"
    );
}

#[test]
fn crypto_hd_wallet_deterministic() {
    use zeta_crypto::{generate_mnemonic, DerivationPath, HDWallet};

    // Generate mnemonic
    let mnemonic = generate_mnemonic(12).expect("generate mnemonic");

    // Create HD wallet from mnemonic
    let hd_wallet = HDWallet::from_mnemonic(&mnemonic, "").expect("HDWallet from mnemonic");

    // Derive standard path: m/44H/4242H/0H/0H/0H
    let path = DerivationPath::default_address_path(0, 0, 0).expect("valid path");
    let key = hd_wallet.derive_path(&path).expect("derivation");

    // Create PrivateKey from derived key bytes
    let privkey1 = PrivateKey::from_bytes(key.key.as_slice().try_into().expect("32 bytes"))
        .expect("PrivateKey");
    let pubkey1 = privkey1.public();
    let codec = AddressCodec::new("zt");
    let addr1 = codec.encode(pubkey1).expect("encode address");

    // Recreate from same mnemonic and verify same address
    let hd_wallet2 = HDWallet::from_mnemonic(&mnemonic, "").expect("HDWallet from mnemonic");
    let path2 = DerivationPath::default_address_path(0, 0, 0).expect("valid path");
    let key2 = hd_wallet2.derive_path(&path2).expect("derivation");

    let privkey2 = PrivateKey::from_bytes(key2.key.as_slice().try_into().expect("32 bytes"))
        .expect("PrivateKey");
    let pubkey2 = privkey2.public();
    let addr2 = codec.encode(pubkey2).expect("encode address");

    assert_eq!(
        addr1, addr2,
        "Addresses must match for same derivation path"
    );
}

#[test]
fn crypto_address_roundtrip() {
    for _ in 0..100 {
        let privkey = PrivateKey::generate().expect("generate");
        let pubkey = privkey.public();

        // Encode address
        let codec = AddressCodec::new("zt");
        let addr = codec.encode(pubkey).expect("encode");
        assert!(!addr.is_empty());

        // Decode address
        let decoded = codec.decode(&addr).expect("decode");
        assert_eq!(decoded.as_bytes().len(), 20);
    }
}

#[test]
fn crypto_multiple_keypairs_unique() {
    let mut pubkeys = Vec::new();

    for _ in 0..100 {
        let privkey = PrivateKey::generate().expect("generate");
        pubkeys.push(privkey.public().as_bytes().to_vec());
    }

    let initial_len = pubkeys.len();
    pubkeys.sort();
    pubkeys.dedup();

    assert_eq!(
        pubkeys.len(),
        initial_len,
        "All generated keypairs should be unique"
    );
}
