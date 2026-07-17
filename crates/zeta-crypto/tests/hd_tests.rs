use zeta_crypto::{
    generate_mnemonic, seed_from_mnemonic, validate_mnemonic, DerivationPath, HDWallet,
};

#[test]
fn test_mnemonic_generate_and_validate() {
    let phrase = generate_mnemonic(12).expect("generate");
    assert!(validate_mnemonic(&phrase));
}

#[test]
fn test_mnemonic_to_seed_length() {
    let phrase = generate_mnemonic(12).expect("generate");
    let seed = seed_from_mnemonic(&phrase, "").expect("seed");
    assert_eq!(seed.len(), 64);
}

#[test]
fn test_derivation_path_parse_valid() {
    let p = DerivationPath::parse("m/44'/1337'/0'/0/0").expect("parse");
    // inner path should be accessible
    let _inner = p.as_inner();
}

#[test]
fn test_derivation_path_parse_invalid() {
    let bad = DerivationPath::parse("not/a/path");
    assert!(bad.is_err());
}

#[test]
fn test_hardened_derivation_and_child() {
    // Use the same vector from slip10 tests to check hardened child derivation
    let seed_hex = "000102030405060708090a0b0c0d0e0f";
    let seed = hex::decode(seed_hex).unwrap();
    let wallet = HDWallet::from_seed(seed);
    // hardened parts use H suffix
    let dk = wallet.derive_path_str("m/0H/1H/2H").expect("derive");
    assert_eq!(dk.key.len(), 32);
}

#[test]
fn test_invalid_mnemonic() {
    assert!(!validate_mnemonic("abandon abandon abandon"));
}
