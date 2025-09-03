use nostr::PublicKey;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ParsePubkeyError {
    #[error("Failed to parse pubkey: {0}")]
    ParseError(String),
}

/// Parse a public key from either hex or npub format
pub fn parse_pubkey(input: &str) -> Result<PublicKey, ParsePubkeyError> {
    PublicKey::parse(input)
        .map_err(|e| ParsePubkeyError::ParseError(e.to_string()))
}

/// Parse multiple public keys from a comma-separated string
/// Each key can be either hex or npub format
pub fn parse_pubkey_list(input: &str) -> Result<Vec<PublicKey>, ParsePubkeyError> {
    input
        .split(',')
        .map(|s| parse_pubkey(s.trim()))
        .collect()
}