use std::fs;
use std::path::PathBuf;
use zeta_wallet::config::WalletConfig;
use zeta_wallet::keystore::Keystore;
use zeta_wallet::Wallet;

fn tmp_paths(name: &str) -> (String, String) {
    let mut p = std::env::temp_dir();
    p.push(format!("zeta_wallet_test_{}", name));
    let wallet_path = p.with_extension("json");
    let ks_path = p.with_extension("json.keystore");
    (
        wallet_path.to_string_lossy().to_string(),
        ks_path.to_string_lossy().to_string(),
    )
}

#[test]
fn audit_create_save_load_default_account_persistence() {
    let (wallet_path, _ks_path) = tmp_paths("create_save");
    // ensure clean
    let _ = fs::remove_file(&wallet_path);

    let cfg = WalletConfig {
        wallet_path: wallet_path.clone(),
        ..Default::default()
    };
    let mut w = Wallet::new(cfg.clone());
    let acc = w.create("test-password").expect("create");
    // persisted on create()
    assert!(PathBuf::from(&cfg.wallet_path).exists());
    // load
    let loaded = Wallet::load(&cfg.wallet_path, "test-password").expect("load");
    let def = loaded.default_account();
    assert!(def.is_some());
    assert_eq!(def.unwrap().address, acc.address);

    // cleanup
    let _ = fs::remove_file(&cfg.wallet_path);
    let _ = fs::remove_file(format!("{}.keystore", &cfg.wallet_path));
}

#[test]
fn audit_change_password_and_export_key() {
    let (wallet_path, _ks_path) = tmp_paths("change_pw");
    let _ = fs::remove_file(&wallet_path);

    let cfg = WalletConfig {
        wallet_path: wallet_path.clone(),
        ..Default::default()
    };
    let mut w = Wallet::new(cfg.clone());
    let acc = w.create("old-pass").expect("create");
    let acc_id = acc.id.to_string();
    // export private key with old pass
    let pk_old = w
        .export_private_key(&acc_id, "old-pass")
        .expect("export old");
    // change password
    w.change_password("old-pass", "new-pass")
        .expect("change pw");
    // export with new pass
    let pk_new = w
        .export_private_key(&acc_id, "new-pass")
        .expect("export new");
    assert_eq!(&*pk_old, &*pk_new);

    // wrong old password should fail when changing
    let res = w.change_password("wrong", "another");
    assert!(res.is_err());

    // cleanup
    let _ = fs::remove_file(&cfg.wallet_path);
    let _ = fs::remove_file(format!("{}.keystore", &cfg.wallet_path));
}

#[test]
fn audit_backup_restore_keystore_and_wallet() {
    let (wallet_path, ks_path) = tmp_paths("backup_restore");
    let _ = fs::remove_file(&wallet_path);
    let _ = fs::remove_file(&ks_path);

    let cfg = WalletConfig {
        wallet_path: wallet_path.clone(),
        ..Default::default()
    };
    let mut w = Wallet::new(cfg.clone());
    let acc = w.create("pw").expect("create");
    let acc_id = acc.id.to_string();

    // backup wallet and keystore
    let backup_wallet = format!("{}.bak", &cfg.wallet_path);
    let backup_keystore = format!("{}.keystore.bak", &cfg.wallet_path);
    w.backup_wallet(&backup_wallet).expect("backup wallet");
    w.backup_keystore(&backup_keystore).expect("backup ks");

    // ensure backups exist
    println!("backup_wallet path: {}", backup_wallet);
    println!("backup_keystore path: {}", backup_keystore);
    assert!(
        PathBuf::from(&backup_wallet).exists(),
        "backup wallet missing"
    );
    assert!(
        PathBuf::from(&backup_keystore).exists(),
        "backup keystore missing"
    );

    // remove originals
    let _ = fs::remove_file(&cfg.wallet_path);
    let _ = fs::remove_file(format!("{}.keystore", &cfg.wallet_path));
    assert!(!PathBuf::from(&cfg.wallet_path).exists());

    // restore
    w.restore_wallet(&backup_wallet, "pw")
        .expect("restore wallet");
    w.restore_keystore(&backup_keystore, "pw")
        .expect("restore ks");

    // loaded wallet should have account and export key
    let loaded = Wallet::load(&cfg.wallet_path, "pw").expect("load");
    let def = loaded.default_account().expect("default");
    assert_eq!(def.id.to_string(), acc_id);
    let pk = loaded.export_private_key(&acc_id, "pw").expect("export");
    assert!(!pk.is_empty());

    // cleanup
    let _ = fs::remove_file(&cfg.wallet_path);
    let _ = fs::remove_file(format!("{}.keystore", &cfg.wallet_path));
    let _ = fs::remove_file(backup_wallet);
    let _ = fs::remove_file(backup_keystore);
}

#[test]
fn audit_remove_and_rename_account() {
    let (wallet_path, _ks_path) = tmp_paths("remove_rename");
    let _ = fs::remove_file(&wallet_path);

    let cfg = WalletConfig {
        wallet_path: wallet_path.clone(),
        ..Default::default()
    };
    let mut w = Wallet::new(cfg.clone());
    let acc = w.create("pw").expect("create");
    let id = acc.id.to_string();
    // rename
    w.rename_account(&id, "newlabel").expect("rename");
    let a = w.find_account(&id).expect("find");
    assert_eq!(a.label, "newlabel");
    // remove
    w.remove_account(&id, "pw").expect("remove");
    assert!(w.find_account(&id).is_none());

    // cleanup
    let _ = fs::remove_file(&cfg.wallet_path);
    let _ = fs::remove_file(format!("{}.keystore", &cfg.wallet_path));
}

#[test]
fn audit_corrupted_keystore_fails_gracefully() {
    let (wallet_path, ks_path) = tmp_paths("corrupt_ks");
    let _ = fs::remove_file(&wallet_path);
    let _ = fs::remove_file(&ks_path);

    let cfg = WalletConfig {
        wallet_path: wallet_path.clone(),
        ..Default::default()
    };
    let mut w = Wallet::new(cfg.clone());
    let _acc = w.create("pw").expect("create");
    // corrupt keystore file
    let ksfile = format!("{}.keystore", &cfg.wallet_path);
    fs::write(&ksfile, b"not-json-or-encrypted").expect("write corrupt");
    // attempt to load via Keystore API
    let ks = Keystore::new(&ksfile);
    let res = ks.load("pw");
    assert!(res.is_err());

    // cleanup
    let _ = fs::remove_file(&cfg.wallet_path);
    let _ = fs::remove_file(ksfile);
}
