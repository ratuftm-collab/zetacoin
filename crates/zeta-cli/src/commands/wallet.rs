use crate::cli::CliContext;
use crate::error::CliResult;
use clap::{Args, Subcommand};
use serde_json::json;
use std::path::Path;
use zeta_wallet::{config::WalletConfig, Wallet};

#[derive(Subcommand, Debug)]
pub enum WalletCommand {
    /// Create a new wallet and keystore.
    Create(CreateWalletArgs),
    /// Import a wallet using an existing mnemonic.
    Import(ImportMnemonicArgs),
    /// Export the mnemonic phrase from the current wallet if available.
    ExportMnemonic(ExportMnemonicArgs),
    /// Export a private key for an account.
    ExportPrivateKey(ExportPrivateKeyArgs),
    /// List wallet accounts and metadata.
    List,
    /// Backup wallet file to a destination path.
    Backup(BackupWalletArgs),
    /// Restore wallet file from a backup path.
    Restore(RestoreWalletArgs),
    /// Change the wallet keystore password.
    ChangePassword(ChangePasswordArgs),
    /// Display wallet metadata and account summary.
    Info(InfoWalletArgs),
}

#[derive(Args, Debug)]
pub struct CreateWalletArgs {
    /// Password used to protect the keystore.
    #[arg(long)]
    pub password: String,
}

#[derive(Args, Debug)]
pub struct ImportMnemonicArgs {
    /// BIP39 mnemonic phrase to import.
    #[arg(long)]
    pub mnemonic: String,

    /// Password used to protect the keystore.
    #[arg(long)]
    pub password: String,
}

#[derive(Args, Debug)]
pub struct ExportMnemonicArgs {
    /// Password used to unlock the wallet.
    #[arg(long)]
    pub password: String,
}

#[derive(Args, Debug)]
pub struct ExportPrivateKeyArgs {
    /// Account identifier to export.
    #[arg(long)]
    pub account_id: String,

    /// Password used to unlock the keystore.
    #[arg(long)]
    pub password: String,
}

#[derive(Args, Debug)]
pub struct BackupWalletArgs {
    /// Destination path for the wallet backup.
    #[arg(long)]
    pub destination: String,
}

#[derive(Args, Debug)]
pub struct RestoreWalletArgs {
    /// Backup source path to restore from.
    #[arg(long)]
    pub source: String,

    /// Password to validate the restored keystore.
    #[arg(long)]
    pub password: String,
}

#[derive(Args, Debug)]
pub struct ChangePasswordArgs {
    /// Current wallet password.
    #[arg(long)]
    pub old_password: String,

    /// New wallet password.
    #[arg(long)]
    pub new_password: String,
}

#[derive(Args, Debug)]
pub struct InfoWalletArgs {
    /// Password used to unlock the wallet.
    #[arg(long)]
    pub password: String,
}

pub async fn run(command: WalletCommand, context: &CliContext) -> CliResult<()> {
    match command {
        WalletCommand::Create(args) => create_wallet(args, context),
        WalletCommand::Import(args) => import_mnemonic(args, context),
        WalletCommand::ExportMnemonic(args) => export_mnemonic(args, context),
        WalletCommand::ExportPrivateKey(args) => export_private_key(args, context),
        WalletCommand::List => list_accounts(context),
        WalletCommand::Backup(args) => backup_wallet(args, context),
        WalletCommand::Restore(args) => restore_wallet(args, context),
        WalletCommand::ChangePassword(args) => change_password(args, context),
        WalletCommand::Info(args) => info_wallet(args, context),
    }
}

fn wallet_config(context: &CliContext) -> WalletConfig {
    let mut config = WalletConfig::default();
    if let Some(wallet_path) = &context.wallet_path {
        config.wallet_path = wallet_path.clone();
    }
    if let Some(network) = &context.network {
        config.network = network.clone();
    }
    if let Some(rpc_endpoint) = &context.rpc_endpoint {
        config.rpc_endpoint = rpc_endpoint.clone();
    }
    if let Some(rpc_token) = &context.rpc_token {
        config.rpc_token = Some(rpc_token.clone());
    }
    config
}

fn ensure_create_allowed(path: &str, yes: bool) -> CliResult<()> {
    if Path::new(path).exists() && !yes {
        return Err(crate::error::CliError::InvalidArgs(format!(
            "wallet file {} already exists; pass --yes to overwrite",
            path
        )));
    }
    Ok(())
}

fn create_wallet(args: CreateWalletArgs, context: &CliContext) -> CliResult<()> {
    let config = wallet_config(context);
    ensure_create_allowed(&config.wallet_path, context.yes)?;
    let mut wallet = Wallet::new(config.clone());
    let account = wallet.create(&args.password)?;
    let output = json!({
        "wallet_path": config.wallet_path,
        "account_id": account.id.to_string(),
        "address": account.address,
        "public_key": hex::encode(account.public_key),
        "default_account": true,
    });
    context.output_format.print_value(&output)
}

fn import_mnemonic(args: ImportMnemonicArgs, context: &CliContext) -> CliResult<()> {
    let config = wallet_config(context);
    let mut wallet = Wallet::new(config.clone());
    let account = wallet.import_mnemonic(&args.mnemonic, &args.password)?;
    let output = json!({
        "wallet_path": config.wallet_path,
        "account_id": account.id.to_string(),
        "address": account.address,
        "public_key": hex::encode(account.public_key),
    });
    context.output_format.print_value(&output)
}

fn export_mnemonic(args: ExportMnemonicArgs, context: &CliContext) -> CliResult<()> {
    let wallet = Wallet::load(&context.wallet_path(), &args.password)?;
    match wallet.export_mnemonic() {
        Some(phrase) => context
            .output_format
            .print_value(&json!({"mnemonic": phrase})),
        None => Err(crate::error::CliError::Other(
            "mnemonic is not available from persisted wallet".to_string(),
        )),
    }
}

fn export_private_key(args: ExportPrivateKeyArgs, context: &CliContext) -> CliResult<()> {
    let wallet = Wallet::load(&context.wallet_path(), &args.password)?;
    let key = wallet.export_private_key(&args.account_id, &args.password)?;
    let hexkey = hex::encode(&*key);
    context
        .output_format
        .print_value(&json!({"account_id": args.account_id, "private_key": hexkey}))
}

fn list_accounts(context: &CliContext) -> CliResult<()> {
    let wallet = Wallet::load(&context.wallet_path(), "").or_else(|_| {
        Wallet::new(wallet_config(context))
            .save(&context.wallet_path())
            .and_then(|_| Wallet::load(&context.wallet_path(), ""))
    })?;
    let accounts = wallet.list_accounts();
    context.output_format.print_value(&accounts)
}

fn backup_wallet(args: BackupWalletArgs, context: &CliContext) -> CliResult<()> {
    let wallet = Wallet::new(wallet_config(context));
    wallet.backup_wallet(&args.destination)?;
    context.output_format.print_value(&json!({
        "wallet_path": context.wallet_path(),
        "backup_destination": args.destination,
        "status": "ok"
    }))
}

fn restore_wallet(args: RestoreWalletArgs, context: &CliContext) -> CliResult<()> {
    let mut wallet = Wallet::new(wallet_config(context));
    wallet.restore_wallet(&args.source, &args.password)?;
    context.output_format.print_value(&json!({
        "wallet_path": context.wallet_path(),
        "source": args.source,
        "status": "restored"
    }))
}

fn change_password(args: ChangePasswordArgs, context: &CliContext) -> CliResult<()> {
    let wallet = Wallet::new(wallet_config(context));
    wallet.change_password(&args.old_password, &args.new_password)?;
    context.output_format.print_value(&json!({
        "wallet_path": context.wallet_path(),
        "status": "password_changed"
    }))
}

fn info_wallet(args: InfoWalletArgs, context: &CliContext) -> CliResult<()> {
    let wallet = Wallet::load(&context.wallet_path(), &args.password)?;
    let accounts: Vec<_> = wallet
        .list_accounts()
        .into_iter()
        .map(|acc| {
            json!({
                "id": acc.id.to_string(),
                "label": acc.label,
                "address": acc.address,
                "account_index": acc.account_index,
                "derivation_path": acc.derivation_path,
                "keystore_entry": acc.keystore_entry,
            })
        })
        .collect();
    let output = json!({
        "wallet_path": context.wallet_path(),
        "default_account": wallet.default_account().map(|acc| acc.id.to_string()),
        "account_count": accounts.len(),
        "accounts": accounts,
    });
    context.output_format.print_value(&output)
}
