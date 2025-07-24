//! Debug utilities for welcome message processing

use openmls::prelude::*;
use super::Error;

/// Debug information about welcome processing
#[derive(Debug)]
pub struct WelcomeDebugInfo {
    pub welcome_epoch: u64,
    pub key_package_refs: Vec<String>,
    pub tree_size: usize,
}

/// Extract debug information from a welcome message
pub fn debug_welcome(welcome_data: &[u8]) -> Result<WelcomeDebugInfo, Error> {
    // Parse the MLS message
    let welcome_message_in = MlsMessageIn::tls_deserialize(&mut welcome_data.as_ref())?;
    
    // Extract the welcome from the message
    let welcome: Welcome = match welcome_message_in.extract() {
        MlsMessageBodyIn::Welcome(welcome) => welcome,
        _ => return Err(Error::UnsupportedMessage("Not a welcome message".to_string())),
    };
    
    // Get secrets and encrypted group info
    let secrets = welcome.secrets();
    let encrypted_group_info = welcome.encrypted_group_info();
    
    // We can't decrypt without the key package, but we can get some info
    let info = WelcomeDebugInfo {
        welcome_epoch: 0, // Would need to decrypt to get this
        key_package_refs: secrets.iter().map(|s| {
            hex::encode(s.new_member())
        }).collect(),
        tree_size: 0, // Would need to decrypt to get this
    };
    
    Ok(info)
}

/// Check if a key package exists in storage for the current user
pub fn check_key_package_in_storage<P: openmls_traits::OpenMlsProvider>(
    provider: &P,
    pubkey: &nostr::PublicKey,
) -> Result<Vec<String>, Error> {
    // This is a bit of a hack - we can't directly query the storage provider
    // for all key packages, but we can try to generate a new one and see
    // what's already there
    
    // For now, just return empty - would need OpenMLS API changes to properly
    // list key packages in storage
    Ok(vec![])
}