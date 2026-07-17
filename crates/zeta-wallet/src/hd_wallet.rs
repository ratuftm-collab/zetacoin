// Placeholder trait for HD wallet functionality (mnemonic derivation, key derivation)
// Full implementation deferred - provide trait so callers can implement concrete HD logic.

pub trait HdWallet {
    /// Derive a child key from the master seed/index
    fn derive_child(&self, index: u32) -> anyhow::Result<Vec<u8>>;
}
