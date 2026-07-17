use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalletConfig {
    pub wallet_path: String,
    pub network: String,
    pub rpc_endpoint: String,
    pub rpc_token: Option<String>,
    pub autosave: bool,
}

impl Default for WalletConfig {
    fn default() -> Self {
        Self {
            wallet_path: "wallet.json".to_string(),
            network: "mainnet".to_string(),
            rpc_endpoint: "http://127.0.0.1:8332".to_string(),
            rpc_token: None,
            autosave: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_values() {
        let c = WalletConfig::default();
        assert_eq!(c.wallet_path, "wallet.json");
        assert_eq!(c.network, "mainnet");
        assert!(c.rpc_endpoint.contains("127.0.0.1"));
    }
}
