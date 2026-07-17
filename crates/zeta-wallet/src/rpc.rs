use crate::error::WalletError;
use reqwest::blocking::Client;
use serde_json::json;

#[derive(Clone)]
pub struct RpcClient {
    endpoint: String,
    token: Option<String>,
    client: Client,
}

impl RpcClient {
    pub fn new(endpoint: &str, token: Option<String>) -> Self {
        Self {
            endpoint: endpoint.to_string(),
            token,
            client: Client::new(),
        }
    }

    fn call(
        &self,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, WalletError> {
        let body = json!({"jsonrpc":"2.0","id":"zeta-wallet","method":method,"params":params});
        let mut req = self.client.post(&self.endpoint).json(&body);
        if let Some(t) = &self.token {
            req = req.header("Authorization", format!("Bearer {}", t));
        }
        let resp = req.send().map_err(|e| WalletError::Rpc(e.to_string()))?;
        let v: serde_json::Value = resp.json().map_err(|e| WalletError::Rpc(e.to_string()))?;
        if v.get("error").is_some() {
            return Err(WalletError::Rpc(v.to_string()));
        }
        Ok(v.get("result").cloned().unwrap_or(serde_json::Value::Null))
    }

    pub fn get_block_count(&self) -> Result<u64, WalletError> {
        let r = self.call("getblockcount", json!([]))?;
        Ok(r.as_u64().unwrap_or(0))
    }

    pub fn get_best_block_hash(&self) -> Result<String, WalletError> {
        let r = self.call("getbestblockhash", json!([]))?;
        Ok(r.as_str().unwrap_or_default().to_string())
    }

    pub fn send_raw_transaction(&self, raw: &str) -> Result<String, WalletError> {
        let r = self.call("sendrawtransaction", json!([raw]))?;
        Ok(r.as_str().unwrap_or_default().to_string())
    }

    pub fn get_utxos(&self, address: &str) -> Result<serde_json::Value, WalletError> {
        let r = self.call("getutxos", json!([address]))?;
        Ok(r)
    }

    pub fn get_block(&self, hash: &str) -> Result<serde_json::Value, WalletError> {
        let r = self.call("getblock", json!([hash]))?;
        Ok(r)
    }

    pub fn get_block_header(&self, hash: &str) -> Result<serde_json::Value, WalletError> {
        let r = self.call("getblockheader", json!([hash]))?;
        Ok(r)
    }

    pub fn get_transaction(&self, txid: &str) -> Result<serde_json::Value, WalletError> {
        let r = self.call("gettransaction", json!([txid]))?;
        Ok(r)
    }

    pub fn get_balance(&self, address: &str) -> Result<u64, WalletError> {
        let r = self.call("getbalance", json!([address]))?;
        Ok(r.as_u64().unwrap_or(0))
    }

    pub fn get_difficulty(&self) -> Result<serde_json::Value, WalletError> {
        let r = self.call("getdifficulty", json!([]))?;
        Ok(r)
    }

    pub fn get_chaintips(&self) -> Result<serde_json::Value, WalletError> {
        let r = self.call("getchaintips", json!([]))?;
        Ok(r)
    }
}
