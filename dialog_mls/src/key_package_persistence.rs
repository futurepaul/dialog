//! Key package persistence helpers
//!
//! Since OpenMLS storage providers don't expose a way to list or restore
//! key packages directly, we need to track them externally.

use crate::Result;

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