// Simple builder for Wallet
use crate::config::WalletConfig;
use crate::wallet::Wallet;

pub struct WalletBuilder {
    cfg: WalletConfig,
}

impl WalletBuilder {
    pub fn new() -> Self {
        Self {
            cfg: WalletConfig::default(),
        }
    }
}

impl Default for WalletBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl WalletBuilder {
    pub fn wallet_path(mut self, p: &str) -> Self {
        self.cfg.wallet_path = p.to_string();
        self
    }
    pub fn rpc_endpoint(mut self, e: &str) -> Self {
        self.cfg.rpc_endpoint = e.to_string();
        self
    }
    pub fn rpc_token(mut self, t: Option<String>) -> Self {
        self.cfg.rpc_token = t;
        self
    }
    pub fn build(self) -> Wallet {
        Wallet::new(self.cfg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_builds_wallet() {
        let _w = WalletBuilder::new()
            .rpc_endpoint("http://127.0.0.1:9000")
            .wallet_path("/tmp/w.json")
            .build();
        // ensure build returns without panic and type is Wallet
    }
}
