//! Network messages

/// Network message
#[derive(Debug, Clone)]
pub struct Message {
    pub data: Vec<u8>,
}
