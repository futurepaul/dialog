//! Key package persistence helpers
//!
//! Since OpenMLS storage providers don't expose a way to list or restore
//! key packages directly, we need to track them externally.

use crate::{Result, constants::DIALOG_STORAGE_VERSION};

/// Information needed to restore a key package
#[derive(Debug, Clone)]
pub struct KeyPackageInfo {
    pub serialized_package: Vec<u8>,
    pub hash_ref: Vec<u8>,
    pub signature_keypair: Vec<u8>,
}

/// Helper to ensure key packages are available for welcome processing
pub fn ensure_key_packages_loaded() -> Result<()> {
    // This is a placeholder - the actual restoration happens
    // through the event store in the MLS service initialization
    Ok(())
}

/// Build the storage key for a key package, matching the format used by LmdbStorageProvider
pub fn build_key_package_storage_key(hash_ref: &[u8]) -> Vec<u8> {
    const KEY_PACKAGE_LABEL: &[u8] = b"KeyPackage";
    
    // Serialize the hash reference as JSON (matching what LmdbStorageProvider does)
    let serialized_key = serde_json::to_vec(&hash_ref).unwrap();
    
    // Build key: label + serialized_key + version
    let mut storage_key = Vec::with_capacity(
        KEY_PACKAGE_LABEL.len() + serialized_key.len() + 2
    );
    storage_key.extend_from_slice(KEY_PACKAGE_LABEL);
    storage_key.extend_from_slice(&serialized_key);
    storage_key.extend_from_slice(&u16::to_be_bytes(DIALOG_STORAGE_VERSION));
    
    storage_key
}