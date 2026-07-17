use crate::cli::CliContext;
use crate::error::CliResult;
use clap::{Args, Subcommand};
use reqwest::blocking::Client;
use serde_json::json;
use std::path::PathBuf;
use std::time::Duration;
use tokio::sync::oneshot;
use zeta_node::{builder::NodeBuilder, config::NodeConfig};

#[derive(Subcommand, Debug)]
pub enum NodeCommand {
    /// Start a local ZetaCoin node in the current process.
    Start(StartNodeArgs),
    /// Stop the node via RPC.
    Stop,
    /// Query node status via RPC.
    Status,
    /// Query node sync status via RPC.
    Sync,
    /// List peers known to the node via RPC.
    Peers,
}

#[derive(Args, Debug)]
pub struct StartNodeArgs {
    /// Run the node in development mode with lower resource requirements.
    #[arg(long)]
    pub dev: bool,
}

pub async fn run(command: NodeCommand, context: &CliContext) -> CliResult<()> {
    match command {
        NodeCommand::Start(args) => start_node(args, context).await,
        NodeCommand::Stop => stop_node(context),
        NodeCommand::Status => node_status(context),
        NodeCommand::Sync => node_sync(context),
        NodeCommand::Peers => node_peers(context),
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

fn build_node_config(context: &CliContext) -> NodeConfig {
    let mut config = NodeConfig::default();
    if let Some(data_dir) = &context.node_data_dir {
        config.data_dir = PathBuf::from(data_dir);
    }
    if let Some(host) = &context.node_rpc_host {
        config.rpc.host = host.clone();
    }
    if let Some(port) = context.node_rpc_port {
        config.rpc.port = port;
    }
    if let Some(network) = &context.network {
        if network != "mainnet" {
            config.data_dir = PathBuf::from(format!("./zeta-node-{}", network));
        }
    }
    config
}

async fn start_node(_args: StartNodeArgs, context: &CliContext) -> CliResult<()> {
    let config = build_node_config(context);
    let node = NodeBuilder::new().with_config(config).build()?;
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let handle = tokio::spawn(async move { node.run(shutdown_rx).await });

    println!("Node started. Press Ctrl+C to stop.");
    tokio::signal::ctrl_c()
        .await
        .map_err(|e| crate::error::CliError::Other(e.to_string()))?;
    let _ = shutdown_tx.send(());
    let res = handle
        .await
        .map_err(|e| crate::error::CliError::Other(e.to_string()))?;
    res.map_err(Into::into)
}

fn stop_node(context: &CliContext) -> CliResult<()> {
    let client = RpcClient::new(&context.rpc_endpoint(), context.rpc_token.clone());
    let result = client.call("stop", json!([]))?;
    context
        .output_format
        .print_value(&json!({"stopped": result}))
}

fn node_status(context: &CliContext) -> CliResult<()> {
    let client = RpcClient::new(&context.rpc_endpoint(), context.rpc_token.clone());
    let info = client.call("getinfo", json!([]))?;
    let uptime = client.call("getuptime", json!([]))?;
    context
        .output_format
        .print_value(&json!({"info": info, "uptime": uptime}))
}

fn node_sync(context: &CliContext) -> CliResult<()> {
    let client = RpcClient::new(&context.rpc_endpoint(), context.rpc_token.clone());
    let tips = client.call("getchaintips", json!([]))?;
    context
        .output_format
        .print_value(&json!({"chaintips": tips}))
}

fn node_peers(context: &CliContext) -> CliResult<()> {
    let client = RpcClient::new(&context.rpc_endpoint(), context.rpc_token.clone());
    let peers = client.call("getpeerinfo", json!([]))?;
    context.output_format.print_value(&peers)
}
