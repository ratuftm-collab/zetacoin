use crate::cli::CliContext;
use crate::error::CliResult;
use clap::{Args, Subcommand};
use reqwest::blocking::Client;
use serde_json::json;
use std::time::Duration;

#[derive(Subcommand, Debug)]
pub enum BlockCommand {
    /// Show the latest block height and hash.
    Latest,
    /// Get block details by hash.
    Get(GetBlockArgs),
    /// Get the current chain height.
    Height,
    /// Get the block hash for a height.
    Hash(HashBlockArgs),
    /// Validate raw block data (not supported).
    Validate(ValidateBlockArgs),
}

#[derive(Args, Debug)]
pub struct GetBlockArgs {
    /// Block hash to retrieve.
    #[arg(long)]
    pub hash: String,
}

#[derive(Args, Debug)]
pub struct HashBlockArgs {
    /// Block height to lookup.
    #[arg(long)]
    pub height: u64,
}

#[derive(Args, Debug)]
pub struct ValidateBlockArgs {
    /// Hex-encoded raw block data.
    #[arg(long)]
    pub raw_block: String,
}

pub async fn run(command: BlockCommand, context: &CliContext) -> CliResult<()> {
    match command {
        BlockCommand::Latest => latest_block(context),
        BlockCommand::Get(args) => get_block(args, context),
        BlockCommand::Height => block_height(context),
        BlockCommand::Hash(args) => block_hash(args, context),
        BlockCommand::Validate(args) => validate_block(args, context),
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

fn latest_block(context: &CliContext) -> CliResult<()> {
    let client = RpcClient::new(&context.rpc_endpoint(), context.rpc_token.clone());
    let count = client.call("getblockcount", json!([]))?;
    let height = count.as_u64().unwrap_or(0);
    let hash = client.call("getblockhash", json!([height]))?;
    context
        .output_format
        .print_value(&json!({"height": height, "hash": hash}))
}

fn get_block(args: GetBlockArgs, context: &CliContext) -> CliResult<()> {
    let client = RpcClient::new(&context.rpc_endpoint(), context.rpc_token.clone());
    let block = client.call("getblock", json!([args.hash]))?;
    context.output_format.print_value(&block)
}

fn block_height(context: &CliContext) -> CliResult<()> {
    let client = RpcClient::new(&context.rpc_endpoint(), context.rpc_token.clone());
    let count = client.call("getblockcount", json!([]))?;
    context.output_format.print_value(&json!({"height": count}))
}

fn block_hash(args: HashBlockArgs, context: &CliContext) -> CliResult<()> {
    let client = RpcClient::new(&context.rpc_endpoint(), context.rpc_token.clone());
    let hash = client.call("getblockhash", json!([args.height]))?;
    context
        .output_format
        .print_value(&json!({"height": args.height, "hash": hash}))
}

fn validate_block(_args: ValidateBlockArgs, _context: &CliContext) -> CliResult<()> {
    Err(crate::error::CliError::Unsupported(
        "block validation is not supported by the current block serialization library".to_string(),
    ))
}
