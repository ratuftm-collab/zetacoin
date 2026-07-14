//! Wallet implementation

/// Cryptocurrency wallet
pub struct Wallet {
    name: String,
}

impl Wallet {
    /// Create a new wallet
    pub fn new(name: String) -> Self {
        Self { name }
    }
}
