use clap::{ArgAction, Parser, Subcommand};
use std::path::PathBuf;

use crate::config::CliConfig;
use crate::error::CliResult;
use crate::utils::OutputFormat;

#[derive(Parser, Debug)]
#[command(name = "zeta")]
#[command(about = "ZetaCoin Command Line Interface", long_about = None)]
pub struct Args {
    /// Path to the CLI configuration file.
    #[arg(long, global = true)]
    pub config: Option<PathBuf>,

    /// Network label to use for wallet and node operations.
    #[arg(long, global = true)]
    pub network: Option<String>,

    /// Wallet file path for wallet and account commands.
    #[arg(long, global = true)]
    pub wallet: Option<PathBuf>,

    /// Output JSON instead of human-readable text.
    #[arg(long, global = true)]
    pub json: bool,

    /// Pretty-print JSON output.
    #[arg(long, global = true)]
    pub pretty: bool,

    /// Suppress logs and informational output.
    #[arg(long, global = true)]
    pub quiet: bool,

    /// Increase logging verbosity. Can be supplied multiple times.
    #[arg(long, action = ArgAction::Count, global = true)]
    pub verbose: u8,

    /// Confirm destructive actions without prompting.
    #[arg(long, global = true)]
    pub yes: bool,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Wallet management commands
    #[command(subcommand)]
    Wallet(crate::commands::wallet::WalletCommand),
    /// Account management commands
    #[command(subcommand)]
    Account(crate::commands::account::AccountCommand),
    /// Transaction helpers
    #[command(subcommand)]
    Tx(crate::commands::transaction::TransactionCommand),
    /// Block inspection commands
    #[command(subcommand)]
    Block(crate::commands::block::BlockCommand),
    /// Node control commands
    #[command(subcommand)]
    Node(crate::commands::node::NodeCommand),
    /// Peer inspection and control commands
    #[command(subcommand)]
    Peer(crate::commands::peer::PeerCommand),
    /// CLI configuration commands
    #[command(subcommand)]
    Config(crate::commands::config::ConfigCommand),
    /// Show CLI version
    Version,
}

#[derive(Debug, Clone)]
pub struct CliContext {
    pub config_path: PathBuf,
    pub wallet_path: Option<String>,
    pub network: Option<String>,
    pub rpc_endpoint: Option<String>,
    pub rpc_token: Option<String>,
    pub node_data_dir: Option<String>,
    pub node_rpc_host: Option<String>,
    pub node_rpc_port: Option<u16>,
    pub output_format: OutputFormat,
    pub yes: bool,
}

impl CliContext {
    pub fn rpc_endpoint(&self) -> String {
        self.rpc_endpoint
            .clone()
            .unwrap_or_else(|| "http://127.0.0.1:18443".to_string())
    }

    pub fn wallet_path(&self) -> String {
        self.wallet_path
            .clone()
            .unwrap_or_else(|| "wallet.json".to_string())
    }
}

pub async fn run(args: Args) -> CliResult<()> {
    let config_path = args.config.clone().unwrap_or_else(CliConfig::default_path);
    let file_config = CliConfig::load(&config_path)?;

    let mut merged_config = CliConfig::default();
    merged_config.merge(&file_config);

    if let Some(wallet) = args.wallet.as_ref() {
        merged_config.wallet_path = Some(wallet.to_string_lossy().to_string());
    }
    if let Some(network) = args.network.as_ref() {
        merged_config.network = Some(network.clone());
    }

    let output_format = if args.json {
        if args.pretty {
            OutputFormat::PrettyJson
        } else {
            OutputFormat::Json
        }
    } else {
        OutputFormat::Human
    };

    let context = CliContext {
        config_path,
        wallet_path: merged_config.wallet_path.clone(),
        network: merged_config.network.clone(),
        rpc_endpoint: merged_config.rpc_endpoint.clone(),
        rpc_token: merged_config.rpc_token.clone(),
        node_data_dir: merged_config.node_data_dir.clone(),
        node_rpc_host: merged_config.node_rpc_host.clone(),
        node_rpc_port: merged_config.node_rpc_port,
        output_format,
        yes: args.yes,
    };

    match args.command {
        Some(Command::Wallet(command)) => crate::commands::wallet::run(command, &context).await,
        Some(Command::Account(command)) => crate::commands::account::run(command, &context).await,
        Some(Command::Tx(command)) => crate::commands::transaction::run(command, &context).await,
        Some(Command::Block(command)) => crate::commands::block::run(command, &context).await,
        Some(Command::Node(command)) => crate::commands::node::run(command, &context).await,
        Some(Command::Peer(command)) => crate::commands::peer::run(command, &context).await,
        Some(Command::Config(command)) => crate::commands::config::run(command, &context).await,
        Some(Command::Version) => {
            println!("zeta {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        None => {
            println!("Use --help for available commands");
            Ok(())
        }
    }
}
