mod storage;
pub mod commands;
pub mod relay_utils;
pub mod utils;

pub use storage::CliStorage;
pub use utils::{parse_pubkey, parse_pubkey_list};

use thiserror::Error;

#[derive(Error, Debug)]
pub enum CliError {
    #[error("Storage error: {0}")]
    Storage(#[from] dialog_lib::DialogError),
    
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    
    #[error("Environment variable error: {0}")]
    Env(#[from] std::env::VarError),
    
    #[error("Nostr error: {0}")]
    Nostr(#[from] nostr::key::Error),
    
    #[error("Hex decode error: {0}")]
    HexDecode(#[from] nostr::util::hex::Error),
    
    #[error("Dotenv error: {0}")]
    Dotenv(#[from] dotenv::Error),
    
    #[error("Parse error: {0}")]
    Parse(#[from] std::num::ParseIntError),
    
    #[error("Tracing error: {0}")]
    Tracing(#[from] tracing::subscriber::SetGlobalDefaultError),
    
    #[error("MLS error: {0}")]
    Mls(#[from] dialog_lib::mls::Error),
    
    #[error("General error: {0}")]
    General(String),
}