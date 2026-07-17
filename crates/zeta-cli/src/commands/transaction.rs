use crate::cli::CliContext;
use crate::error::CliResult;
use clap::{Args, Subcommand};
use reqwest::blocking::Client;
use serde_json::json;
use std::convert::TryFrom;
use std::time::Duration;
use zeta_block::Transaction;
use zeta_crypto::{hash::Hash as CryptoHash, PrivateKey, PublicKey, Signature};
use zeta_wallet::Wallet;

#[derive(Subcommand, Debug)]
pub enum TransactionCommand {
    /// Send a raw transaction to a running node.
    Send(SendTransactionArgs),
    /// Sign a transaction with a wallet account.
    Sign(SignTransactionArgs),
    /// Verify a signed transaction.
    Verify(VerifyTransactionArgs),
    /// Decode a raw transaction hex.
    Decode(DecodeTransactionArgs),
    /// Show transaction history (not supported).
    History,
    /// Show pending transactions (not supported).
    Pending,
    /// Broadcast a raw transaction to the network.
    Broadcast(BroadcastTransactionArgs),
}

#[derive(Args, Debug)]
pub struct SendTransactionArgs {
    /// Hex-encoded raw transaction.
    #[arg(long)]
    pub raw_tx: String,
}

#[derive(Args, Debug)]
pub struct BroadcastTransactionArgs {
    /// Hex-encoded raw transaction.
    #[arg(long)]
    pub raw_tx: String,
}

#[derive(Args, Debug)]
pub struct SignTransactionArgs {
    /// Account identifier in the wallet.
    #[arg(long)]
    pub account_id: String,

    /// Keystore password.
    #[arg(long)]
    pub password: String,

    /// Hex-encoded unsigned transaction.
    #[arg(long)]
    pub raw_tx: String,
}

#[derive(Args, Debug)]
pub struct VerifyTransactionArgs {
    /// Hex-encoded signed transaction.
    #[arg(long)]
    pub raw_tx: String,

    /// Hex-encoded public key to verify with.
    #[arg(long)]
    pub public_key: Option<String>,

    /// Wallet account identifier to obtain the public key from.
    #[arg(long)]
    pub account_id: Option<String>,
}

#[derive(Args, Debug)]
pub struct DecodeTransactionArgs {
    /// Hex-encoded raw transaction.
    #[arg(long)]
    pub raw_tx: String,
}

pub async fn run(command: TransactionCommand, context: &CliContext) -> CliResult<()> {
    match command {
        TransactionCommand::Send(args) => send_transaction(args, context),
        TransactionCommand::Broadcast(args) => broadcast_transaction(args, context),
        TransactionCommand::Sign(args) => sign_transaction(args, context),
        TransactionCommand::Verify(args) => verify_transaction(args, context),
        TransactionCommand::Decode(args) => decode_transaction(args, context),
        TransactionCommand::History => Err(crate::error::CliError::Unsupported(
            "transaction history is not supported by the current RPC interface".to_string(),
        )),
        TransactionCommand::Pending => Err(crate::error::CliError::Unsupported(
            "pending transaction listing is not supported by the current RPC interface".to_string(),
        )),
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
                .expect("failed to create http client"),
        }
    }

    fn call(&self, method: &str, params: serde_json::Value) -> CliResult<serde_json::Value> {
        let body = json!({"jsonrpc": "2.0", "id": "zeta-cli", "method": method, "params": params});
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

fn send_transaction(args: SendTransactionArgs, context: &CliContext) -> CliResult<()> {
    let client = RpcClient::new(&context.rpc_endpoint(), context.rpc_token.clone());
    let result = client.call("sendrawtransaction", json!([args.raw_tx]))?;
    context
        .output_format
        .print_value(&json!({"result": result}))
}

fn broadcast_transaction(args: BroadcastTransactionArgs, context: &CliContext) -> CliResult<()> {
    send_transaction(
        SendTransactionArgs {
            raw_tx: args.raw_tx,
        },
        context,
    )
}

fn sign_transaction(args: SignTransactionArgs, context: &CliContext) -> CliResult<()> {
    let wallet = Wallet::load(&context.wallet_path(), &args.password)?;
    let key = wallet.export_private_key(&args.account_id, &args.password)?;
    let privk = PrivateKey::from_slice(&key)?;
    let tx_bytes = hex::decode(&args.raw_tx)?;
    let mut tx = Transaction::from_bytes_internal(&tx_bytes)
        .map_err(|e: zeta_common::ZetaError| crate::error::CliError::Other(e.to_string()))?;
    zeta_wallet::signer::TransactionSigner::sign(&mut tx, &privk)?;
    let signed = tx
        .to_bytes_internal()
        .map_err(|e: zeta_common::ZetaError| crate::error::CliError::Other(e.to_string()))?;
    let hex_tx = hex::encode(signed);
    context
        .output_format
        .print_value(&json!({"signed_transaction": hex_tx}))
}

fn verify_transaction(args: VerifyTransactionArgs, context: &CliContext) -> CliResult<()> {
    let tx_bytes = hex::decode(&args.raw_tx)?;
    let tx = Transaction::from_bytes_internal(&tx_bytes)
        .map_err(|e: zeta_common::ZetaError| crate::error::CliError::Other(e.to_string()))?;

    let pubkey = if let Some(pubkey_hex) = args.public_key {
        let bytes = hex::decode(pubkey_hex)?;
        let array: [u8; 32] = bytes.as_slice().try_into().map_err(|_| {
            crate::error::CliError::InvalidArgs("public key must be 32 bytes".to_string())
        })?;
        PublicKey::from_bytes(array)
    } else if let Some(account_id) = args.account_id {
        let wallet = Wallet::load(&context.wallet_path(), "")?;
        let account = wallet
            .find_account(&account_id)
            .ok_or_else(|| crate::error::CliError::InvalidArgs("account not found".to_string()))?;
        PublicKey::from_bytes(account.public_key)
    } else {
        return Err(crate::error::CliError::InvalidArgs(
            "either --public-key or --account-id is required".to_string(),
        ));
    };

    let signing_bytes = tx
        .to_signing_bytes()
        .map_err(|e| crate::error::CliError::Other(e.to_string()))?;
    let digest = CryptoHash::digest(&signing_bytes);
    let signature = Signature::try_from(tx.signature.as_slice())
        .map_err(|e| crate::error::CliError::Other(e.to_string()))?;
    let verified = pubkey.verify(digest.as_bytes(), &signature).is_ok();
    context
        .output_format
        .print_value(&json!({"verified": verified}))
}

fn decode_transaction(args: DecodeTransactionArgs, context: &CliContext) -> CliResult<()> {
    let tx_bytes = hex::decode(&args.raw_tx)?;
    let tx = Transaction::from_bytes_internal(&tx_bytes)
        .map_err(|e| crate::error::CliError::Other(e.to_string()))?;
    let output = json!({
        "version": tx.version,
        "lock_time": tx.lock_time,
        "nonce": tx.nonce,
        "inputs": tx.inputs.iter().map(|inp| json!({
            "prev_tx_hash": hex::encode(inp.prev_tx_hash.as_bytes()),
            "prev_output_index": inp.prev_output_index,
            "script": hex::encode(&inp.script)
        })).collect::<Vec<_>>(),
        "outputs": tx.outputs.iter().map(|out| json!({
            "value": out.value,
            "recipient": hex::encode(out.recipient.as_bytes()),
            "script": hex::encode(&out.script)
        })).collect::<Vec<_>>(),
        "signature": hex::encode(&tx.signature),
    });
    context.output_format.print_value(&output)
}
