use crate::error::WalletError;
use crate::rpc::RpcClient;

pub struct WalletSync {
    rpc: RpcClient,
}

impl WalletSync {
    pub fn new(rpc: RpcClient) -> Self {
        Self { rpc }
    }

    pub fn sync(&self) -> Result<(), WalletError> {
        // Minimal sync: get block count and best hash
        let _count = self.rpc.get_block_count()?;
        let _best = self.rpc.get_best_block_hash()?;
        Ok(())
    }
}
