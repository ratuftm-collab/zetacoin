//! Blockchain implementation

use zeta_block::Block;
use zeta_common::Result;

/// Main blockchain structure
pub struct Chain {
    blocks: Vec<Block>,
}

impl Chain {
    /// Create a new blockchain
    pub fn new() -> Self {
        Self {
            blocks: vec![],
        }
    }

    /// Get the current block height
    pub fn height(&self) -> u32 {
        self.blocks.len() as u32
    }

    /// Add a block to the chain
    pub fn add_block(&mut self, block: Block) -> Result<()> {
        self.blocks.push(block);
        Ok(())
    }
}

impl Default for Chain {
    fn default() -> Self {
        Self::new()
    }
}
