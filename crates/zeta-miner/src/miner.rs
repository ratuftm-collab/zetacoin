//! Mining implementation

/// Cryptocurrency miner
pub struct Miner {
    threads: usize,
}

impl Miner {
    /// Create a new miner
    pub fn new(threads: usize) -> Self {
        Self { threads }
    }
}
