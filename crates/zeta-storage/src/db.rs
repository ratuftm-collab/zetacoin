//! Database abstraction

/// Database interface
pub struct Database;

impl Database {
    /// Create a new database
    pub fn new() -> Self {
        Self
    }
}

impl Default for Database {
    fn default() -> Self {
        Self::new()
    }
}
