use crate::cli::CliContext;
use crate::error::CliResult;
use clap::{Args, Subcommand};
use reqwest::blocking::Client;
use serde_json::json;
use std::time::Duration;

#[derive(Subcommand, Debug)]
pub enum PeerCommand {
    /// List peers connected to the node.
    List,
    /// Add a peer to the node (not supported).
    Add(AddPeerArgs),
    /// Remove a peer from the node (not supported).
    Remove(RemovePeerArgs),
    /// Ban a peer (not supported).
    Ban(BanPeerArgs),
    /// Unban a peer (not supported).
    Unban(UnbanPeerArgs),
}

#[derive(Args, Debug)]
pub struct AddPeerArgs {
    /// Peer address to add.
    #[arg(long)]
    pub address: String,
}

#[derive(Args, Debug)]
pub struct RemovePeerArgs {
    /// Peer identifier to remove.
    #[arg(long)]
    pub peer_id: String,
}

#[derive(Args, Debug)]
pub struct BanPeerArgs {
    /// Peer identifier to ban.
    #[arg(long)]
    pub peer_id: String,
}

#[derive(Args, Debug)]
pub struct UnbanPeerArgs {
    /// Peer identifier to unban.
    #[arg(long)]
    pub peer_id: String,
}

pub async fn run(command: PeerCommand, context: &CliContext) -> CliResult<()> {
    match command {
        PeerCommand::List => list_peers(context),
        PeerCommand::Add(args) => add_peer(args, context),
        PeerCommand::Remove(args) => remove_peer(args, context),
        PeerCommand::Ban(args) => ban_peer(args, context),
        PeerCommand::Unban(args) => unban_peer(args, context),
    }
}

struct RpcClient {
    endpoint: String,
    token: Option<String>,
    client: Client,
}

impl RpcClient {
    fn new(endpoint: &str, token: Option<String>) -> Self {
        RpcClient {
            endpoint: endpoint.to_string(),
            token,
            client: Client::builder()
                .timeout(Duration::from_secs(15))
                .build()
                .expect("failed to build http client"),
        }
    }

    fn call(&self, method: &str, params: serde_json::Value) -> CliResult<serde_json::Value> {
        let body = json!({"jsonrpc":"2.0","id":"zeta-cli","method":method,"params":params});
        let mut request = self.client.post(&self.endpoint).json(&body);
        if let Some(token) = &self.token {
            request = request.bearer_auth(token);
        }
        let response = request.send()?.error_for_status()?;
        let value: serde_json::Value = response.json()?;
        if let Some(error) = value.get("error") {
            return Err(crate::error::CliError::Rpc(error.to_string()));
        }
        Ok(value.get("result").cloned().unwrap_or_default())
    }
}

fn list_peers(context: &CliContext) -> CliResult<()> {
    let client = RpcClient::new(&context.rpc_endpoint(), context.rpc_token.clone());
    let peers = client.call("getpeerinfo", json!([]))?;
    context.output_format.print_value(&peers)
}

fn add_peer(args: AddPeerArgs, _context: &CliContext) -> CliResult<()> {
    Err(crate::error::CliError::Unsupported(format!(
        "peer add is not supported by the current RPC interface: {}",
        args.address
    )))
}

fn remove_peer(args: RemovePeerArgs, _context: &CliContext) -> CliResult<()> {
    Err(crate::error::CliError::Unsupported(format!(
        "peer remove is not supported by the current RPC interface: {}",
        args.peer_id
    )))
}

fn ban_peer(args: BanPeerArgs, _context: &CliContext) -> CliResult<()> {
    Err(crate::error::CliError::Unsupported(format!(
        "peer ban is not supported by the current RPC interface: {}",
        args.peer_id
    )))
}

fn unban_peer(args: UnbanPeerArgs, _context: &CliContext) -> CliResult<()> {
    Err(crate::error::CliError::Unsupported(format!(
        "peer unban is not supported by the current RPC interface: {}",
        args.peer_id
    )))
}
