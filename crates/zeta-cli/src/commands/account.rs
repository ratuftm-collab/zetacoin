use crate::cli::CliContext;
use crate::error::CliResult;
use clap::{Args, Subcommand};
use serde_json::json;
use std::fs;
use zeta_wallet::Wallet;

#[derive(Subcommand, Debug)]
pub enum AccountCommand {
    /// Create a new account from an existing private key.
    Create(CreateAccountArgs),
    /// List wallet accounts.
    List,
    /// Rename an existing account.
    Rename(RenameAccountArgs),
    /// Remove an account from the wallet.
    Remove(RemoveAccountArgs),
    /// Set the default account.
    Default(DefaultAccountArgs),
    /// Show detailed account information.
    Info(InfoAccountArgs),
}

#[derive(Args, Debug)]
pub struct CreateAccountArgs {
    /// Label for the new account.
    #[arg(long)]
    pub label: String,

    /// Hex-encoded private key used to derive the account.
    #[arg(long)]
    pub private_key: String,

    /// Keystore password.
    #[arg(long)]
    pub password: String,
}

#[derive(Args, Debug)]
pub struct RenameAccountArgs {
    /// Account identifier.
    #[arg(long)]
    pub account_id: String,

    /// New label for the account.
    #[arg(long)]
    pub label: String,

    /// Keystore password.
    #[arg(long)]
    pub password: String,
}

#[derive(Args, Debug)]
pub struct RemoveAccountArgs {
    /// Account identifier.
    #[arg(long)]
    pub account_id: String,

    /// Keystore password.
    #[arg(long)]
    pub password: String,
}

#[derive(Args, Debug)]
pub struct DefaultAccountArgs {
    /// Account identifier to set as default.
    #[arg(long)]
    pub account_id: String,

    /// Keystore password.
    #[arg(long)]
    pub password: String,
}

#[derive(Args, Debug)]
pub struct InfoAccountArgs {
    /// Account identifier.
    #[arg(long)]
    pub account_id: Option<String>,
}

pub async fn run(command: AccountCommand, context: &CliContext) -> CliResult<()> {
    match command {
        AccountCommand::Create(args) => create_account(args, context),
        AccountCommand::List => list_accounts(context),
        AccountCommand::Rename(args) => rename_account(args, context),
        AccountCommand::Remove(args) => remove_account(args, context),
        AccountCommand::Default(args) => set_default_account(args, context),
        AccountCommand::Info(args) => account_info(args, context),
    }
}

fn create_account(args: CreateAccountArgs, context: &CliContext) -> CliResult<()> {
    let mut wallet = Wallet::load(&context.wallet_path(), &args.password)?;
    let bytes = hex::decode(args.private_key)?;
    let account = wallet.import_private_key(&args.label, &bytes, &args.password)?;
    context.output_format.print_value(&json!({
        "account_id": account.id.to_string(),
        "label": account.label,
        "address": account.address,
        "public_key": hex::encode(account.public_key),
    }))
}

fn list_accounts(context: &CliContext) -> CliResult<()> {
    let wallet_file = fs::read_to_string(context.wallet_path())?;
    let value: serde_json::Value = serde_json::from_str(&wallet_file)?;
    let accounts = value
        .get("accounts")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    context.output_format.print_value(&accounts)
}

fn rename_account(args: RenameAccountArgs, context: &CliContext) -> CliResult<()> {
    let mut wallet = Wallet::load(&context.wallet_path(), &args.password)?;
    wallet.rename_account(&args.account_id, &args.label)?;
    context.output_format.print_value(&json!({
        "account_id": args.account_id,
        "label": args.label,
        "status": "renamed",
    }))
}

fn remove_account(args: RemoveAccountArgs, context: &CliContext) -> CliResult<()> {
    let mut wallet = Wallet::load(&context.wallet_path(), &args.password)?;
    wallet.remove_account(&args.account_id, &args.password)?;
    context.output_format.print_value(&json!({
        "account_id": args.account_id,
        "status": "removed",
    }))
}

fn set_default_account(args: DefaultAccountArgs, context: &CliContext) -> CliResult<()> {
    let mut wallet = Wallet::load(&context.wallet_path(), &args.password)?;
    wallet.set_default_account(&args.account_id)?;
    wallet.persist()?;
    context.output_format.print_value(&json!({
        "account_id": args.account_id,
        "status": "default_set",
    }))
}

fn account_info(args: InfoAccountArgs, context: &CliContext) -> CliResult<()> {
    let wallet_file = fs::read_to_string(context.wallet_path())?;
    let value: serde_json::Value = serde_json::from_str(&wallet_file)?;
    let accounts = value
        .get("accounts")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let account_id = args.account_id.or_else(|| {
        value
            .get("default_account")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
    });
    let result = if let Some(id) = account_id {
        accounts
            .into_iter()
            .find(|item| item.get("id").and_then(|v| v.as_str()) == Some(id.as_str()))
    } else {
        accounts.into_iter().next()
    };
    if let Some(account) = result {
        context.output_format.print_value(&account)
    } else {
        Err(crate::error::CliError::InvalidArgs(
            "account not found".to_string(),
        ))
    }
}
