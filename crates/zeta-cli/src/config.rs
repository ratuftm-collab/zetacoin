use crate::error::{CliError, CliResult};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CliConfig {
    pub wallet_path: Option<String>,
    pub network: Option<String>,
    pub rpc_endpoint: Option<String>,
    pub rpc_token: Option<String>,
    pub node_data_dir: Option<String>,
    pub node_rpc_host: Option<String>,
    pub node_rpc_port: Option<u16>,
}

impl CliConfig {
    pub fn load(path: &Path) -> CliResult<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let content = std::fs::read_to_string(path).map_err(CliError::Io)?;
        let config = serde_json::from_str(&content).map_err(CliError::Serialization)?;
        Ok(config)
    }

    pub fn save(&self, path: &Path) -> CliResult<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(CliError::Io)?;
        }
        let json = serde_json::to_string_pretty(self).map_err(CliError::Serialization)?;
        std::fs::write(path, json).map_err(CliError::Io)?;
        Ok(())
    }

    pub fn default_path() -> PathBuf {
        PathBuf::from("./zeta-cli-config.json")
    }

    pub fn merge(&mut self, other: &Self) {
        if self.wallet_path.is_none() {
            self.wallet_path = other.wallet_path.clone();
        }
        if self.network.is_none() {
            self.network = other.network.clone();
        }
        if self.rpc_endpoint.is_none() {
            self.rpc_endpoint = other.rpc_endpoint.clone();
        }
        if self.rpc_token.is_none() {
            self.rpc_token = other.rpc_token.clone();
        }
        if self.node_data_dir.is_none() {
            self.node_data_dir = other.node_data_dir.clone();
        }
        if self.node_rpc_host.is_none() {
            self.node_rpc_host = other.node_rpc_host.clone();
        }
        if self.node_rpc_port.is_none() {
            self.node_rpc_port = other.node_rpc_port;
        }
    }
}
