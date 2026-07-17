use crate::cli::CliContext;
use crate::config::CliConfig;
use crate::error::CliResult;
use clap::{Args, Subcommand};
use serde_json::json;
use std::path::PathBuf;

#[derive(Subcommand, Debug)]
pub enum ConfigCommand {
    /// Show CLI configuration.
    Show,
    /// Set a configuration value.
    Set(SetConfigArgs),
    /// Reset configuration to defaults.
    Reset,
}

#[derive(Args, Debug)]
pub struct SetConfigArgs {
    /// Configuration key to set.
    #[arg(long)]
    pub key: String,

    /// Configuration value.
    #[arg(long)]
    pub value: String,
}

pub async fn run(command: ConfigCommand, context: &CliContext) -> CliResult<()> {
    match command {
        ConfigCommand::Show => show_config(context),
        ConfigCommand::Set(args) => set_config(args, context),
        ConfigCommand::Reset => reset_config(context),
    }
}

fn config_path(context: &CliContext) -> PathBuf {
    context.config_path.clone()
}

fn show_config(context: &CliContext) -> CliResult<()> {
    let config = CliConfig::load(&config_path(context))?;
    context.output_format.print_value(&config)
}

fn set_config(args: SetConfigArgs, context: &CliContext) -> CliResult<()> {
    let mut config = CliConfig::load(&config_path(context))?;
    match args.key.as_str() {
        "wallet_path" => config.wallet_path = Some(args.value),
        "network" => config.network = Some(args.value),
        "rpc_endpoint" => config.rpc_endpoint = Some(args.value),
        "rpc_token" => config.rpc_token = Some(args.value),
        "node_data_dir" => config.node_data_dir = Some(args.value),
        "node_rpc_host" => config.node_rpc_host = Some(args.value),
        _ => {
            return Err(crate::error::CliError::InvalidArgs(format!(
                "unsupported config key: {}",
                args.key
            )))
        }
    }
    config.save(&config_path(context))?;
    context
        .output_format
        .print_value(&json!({"status": "saved", "path": config_path(context)}))
}

fn reset_config(context: &CliContext) -> CliResult<()> {
    let path = config_path(context);
    if path.exists() {
        std::fs::remove_file(&path)?;
    }
    context
        .output_format
        .print_value(&json!({"status": "reset", "path": path}))
}
