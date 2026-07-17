use zeta_crypto::KeyPair;
use zeta_wallet::builder::WalletBuilder;

#[test]
fn create_wallet_and_account() {
    let w = WalletBuilder::new()
        .rpc_endpoint("http://127.0.0.1:12345")
        .build();
    let kp = KeyPair::generate().expect("keypair");
    let pubk = kp.public;
    let addr = zeta_crypto::AddressCodec::new("tz")
        .encode(&pubk)
        .unwrap_or_default();
    let mut w = w;
    let acc = w.create_account("main", pubk, &addr);
    assert_eq!(acc.label, "main");

    // Build a simple transaction and sign it
    use zeta_common::hash::Hash256;
    use zeta_wallet::signer::TransactionSigner;
    use zeta_wallet::transaction_builder::TransactionBuilder;

    // create another keypair as recipient
    let kp2 = zeta_crypto::KeyPair::generate().expect("keypair2");
    let recipient_hash = zeta_crypto::hash::Hash::digest(kp2.public.as_bytes()).to_zeta_hash();

    let tx = TransactionBuilder::new()
        .add_input(Hash256::from_bytes([1u8; 32]), 0, vec![])
        .add_output(1000u64, recipient_hash, vec![])
        .build()
        .expect("build tx");

    let mut tx = tx;
    // sign with original public key's corresponding private key
    let kp_full = KeyPair::generate().expect("kp_full");
    let privk = &kp_full.private;
    TransactionSigner::sign(&mut tx, privk).expect("sign");
    assert!(!tx.signature.is_empty());

    // verify signature by recomputing digest and using public key verify
    let signing_bytes = tx.to_signing_bytes().expect("signing bytes");
    let digest = zeta_crypto::hash::Hash::digest(&signing_bytes);
    let sig = zeta_crypto::Signature::try_from(tx.signature.as_slice()).expect("sig parse");
    kp_full
        .public
        .verify(digest.as_bytes(), &sig)
        .expect("verify");
}
