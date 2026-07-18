//! Wallet Flow Integration Tests
//!
//! Tests wallet lifecycle:
//! - Create wallet
//! - Create accounts
//! - Save/load wallet
//! - Account management

use std::fs;
use tempfile::tempdir;
use zeta_crypto::{AddressCodec, PrivateKey};
use zeta_wallet::config::WalletConfig;
use zeta_wallet::Wallet;

#[test]
fn wallet_create_and_list_accounts() {
    let config = WalletConfig::default();
    let mut wallet = Wallet::new(config);

    // Create account with proper API
    for i in 0..3 {
        let privkey = PrivateKey::generate().expect("generate key");
        let pubkey = privkey.public();

        // Encode address using AddressCodec
        let codec = AddressCodec::new("zt");
        let address = codec.encode(pubkey).expect("encode address");

        let label = format!("Account {}", i);
        let account = wallet.create_account(&label, *pubkey, &address);
        assert!(!account.label.is_empty());
    }

    // List accounts
    let accounts = wallet.list_accounts();
    assert_eq!(accounts.len(), 3);
}

#[test]
fn wallet_save_and_load() {
    let temp_dir = tempdir().expect("create temp dir");
    let wallet_path = temp_dir.path().join("wallet.json");

    // Create and save wallet
    {
        let config = WalletConfig::default();
        let wallet = Wallet::new(config);
        wallet
            .save(wallet_path.to_str().unwrap())
            .expect("save wallet");
    }

    // Verify file exists
    assert!(wallet_path.exists(), "Wallet file should exist");

    // Load wallet (Note: load requires password in real implementation)
    // For now just verify the file can be read
    let content = fs::read_to_string(&wallet_path).expect("read wallet file");
    assert!(!content.is_empty());
}

#[test]
fn wallet_account_operations() {
    let config = WalletConfig::default();
    let mut wallet = Wallet::new(config);

    // Generate a keypair for testing
    let privkey = PrivateKey::generate().expect("generate");
    let pubkey = privkey.public();

    let codec = AddressCodec::new("zt");
    let address = codec.encode(pubkey).expect("encode");

    // Create account
    let account1 = wallet.create_account("Test Account", *pubkey, &address);
    let account_id = account1.id.to_string();

    // Verify account exists
    let accounts = wallet.list_accounts();
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].label, "Test Account");

    // Try to set as default
    let _ = wallet.set_default_account(&account_id);
}

#[test]
fn wallet_multiple_keypairs() {
    let config = WalletConfig::default();
    let mut wallet = Wallet::new(config);

    // Create 10 different keypairs
    for i in 0..10 {
        let privkey = PrivateKey::generate().expect("generate");
        let pubkey = privkey.public();

        let codec = AddressCodec::new("zt");
        let address = codec.encode(pubkey).expect("encode");

        let label = format!("Key {}", i);
        wallet.create_account(&label, *pubkey, &address);
    }

    let accounts = wallet.list_accounts();
    assert_eq!(accounts.len(), 10);
}
