use thiserror::Error;

#[derive(Error, Debug)]
pub enum DialogError {
    #[error("Contact not found: {0}")]
    ContactNotFound(String),
    
    #[error("Conversation not found: {0}")]
    ConversationNotFound(String),
    
    #[error("Invalid command: {0}")]
    InvalidCommand(String),
    
    #[error("Invalid pubkey format: {0}")]
    InvalidPubkey(String),
    
    #[error("MLS operation failed: {0}")]
    MlsError(String),
    
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    
    #[error("Serialization error: {0}")]
    Serialization(String),
    
    #[error("Storage error: {0}")]
    Storage(String),
    
    #[error("General error: {0}")]
    General(String),
    
    #[error("Group not found")]
    GroupNotFound,
    
    #[error("Nostr SDK error: {0}")]
    NostrSdk(#[from] nostr_sdk::client::Error),
    
    #[error("MLS Processor error: {0}")]
    MlsProcessor(String),
    
    #[error("Dialog MLS error: {0}")]
    DialogMls(#[from] dialog_mls_sql::Error),
    
    #[error("Unified store error: {0}")]
    UnifiedStore(#[from] crate::unified_store::UnifiedStoreError),
    
    #[error("Event builder error: {0}")]
    EventBuilder(#[from] nostr::event::builder::Error),
    
    #[error("Not found: {0}")]
    NotFound(String),
    
    #[error("Network error: {0}")]
    Network(String),
}

pub type Result<T> = std::result::Result<T, DialogError>;