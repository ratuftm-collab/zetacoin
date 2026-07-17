use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use std::path::PathBuf;
use tempfile::TempDir;
use zeta_wallet::{config::WalletConfig, Wallet};

fn binary_path() -> PathBuf {
    // workspace root is two levels up from this crate's manifest dir
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace = manifest
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root");
    let mut bin = workspace.join("target").join("debug").join("zeta-cli");
    if cfg!(windows) {
        bin.set_extension("exe");
    }
    bin
}

#[test]
fn cli_wallet_create_and_export_mnemonic() {
    // create temp dir for wallet
    let td = TempDir::new().expect("tempdir");
    let wallet_path = td.path().join("wallet.json");
    let wallet_path_str = wallet_path.to_string_lossy().to_string();
    let password = "test-password-123";

    // 1) create wallet
    let mut cmd = Command::new(binary_path());
    cmd.arg("--wallet")
        .arg(&wallet_path_str)
        .arg("wallet")
        .arg("create")
        .arg("--password")
        .arg(password);
    cmd.assert()
        .success()
        .stdout(predicate::str::contains("wallet_path"));

    // read wallet file exists
    assert!(wallet_path.exists(), "wallet file missing");
}

#[test]
fn cli_wallet_import_mnemonic_and_list() {
    let td = TempDir::new().expect("tempdir");
    let wallet_path = td.path().join("wallet2.json");
    let wallet_path_str = wallet_path.to_string_lossy().to_string();
    let password = "import-pass-456";

    // Create wallet programmatically to extract mnemonic
    let cfg = WalletConfig {
        wallet_path: wallet_path_str.clone(),
        ..WalletConfig::default()
    };
    let mut w = Wallet::new(cfg);
    let _acc = w.create(password).expect("create wallet");
    let mnemonic = w.export_mnemonic().expect("mnemonic in memory");

    // Remove wallet file to simulate import into new file
    fs::remove_file(&wallet_path).ok();

    // Import mnemonic into new wallet file using CLI
    let mut cmd_c = Command::new(binary_path());
    cmd_c
        .arg("--wallet")
        .arg(&wallet_path_str)
        .arg("wallet")
        .arg("import")
        .arg("--mnemonic")
        .arg(&mnemonic)
        .arg("--password")
        .arg(password);
    cmd_c
        .assert()
        .success()
        .stdout(predicate::str::contains("address"));

    // list accounts
    let mut cmd_list = Command::new(binary_path());
    cmd_list
        .arg("--wallet")
        .arg(&wallet_path_str)
        .arg("account")
        .arg("list");
    let assert_list = cmd_list.assert().success();
    let out_list = String::from_utf8_lossy(&assert_list.get_output().stdout).to_string();
    // should show accounts array
    assert!(
        out_list.trim().starts_with("["),
        "list output not array: {}",
        out_list
    );
}

#[test]
fn cli_missing_parameter_errors() {
    // running wallet create without password should error
    let mut cmd = Command::new(binary_path());
    cmd.arg("wallet").arg("create");
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("error"));
}
