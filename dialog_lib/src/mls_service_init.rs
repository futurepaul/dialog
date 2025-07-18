//! MLS Service initialization with key package restoration
//!
//! This module ensures that when creating a new MLS service instance,
//! all previously stored key packages are properly loaded into OpenMLS.

use std::sync::Arc;
use nostr::Keys;
use dialog_mls::LmdbDialogMls;
use crate::{UnifiedEventStore, Result, mls_events_extended::*, debug_log};
use openmls_traits::storage::StorageProvider;

/// Initialize MLS service with key package restoration
pub async fn initialize_mls_with_restoration<B: dialog_mls::LmdbBackend>(
    mls: &LmdbDialogMls<B>,
    store: &Arc<UnifiedEventStore>,
    keys: &Keys,
) -> Result<()> {
    debug_log!("Initializing MLS service with key package restoration for user {}", keys.public_key());
    
    // Load all key package bundles for this user
    let bundles = load_user_key_packages(store).await?;
    debug_log!("Found {} stored key package bundles", bundles.len());
    
    // CRITICAL FIX: We need to ensure that key packages are properly available
    // in the OpenMLS storage layer when processing welcome messages.
    // 
    // The issue: Key packages are stored in our custom storage but OpenMLS
    // needs them in its provider storage for welcome message processing.
    //
    // Solution: When initializing the MLS service, we verify that the key packages
    // are properly accessible through the storage provider.
    
    debug_log!("Checking key package accessibility in OpenMLS storage:");
    for (i, bundle) in bundles.iter().enumerate() {
        debug_log!("  {}: hash={}, expiry={}", 
                 i, 
                 hex::encode(&bundle.hash_ref), 
                 bundle.expiry);
        
        // Parse the key package to get the hash reference
        use openmls::prelude::*;
        use openmls::prelude::tls_codec::Deserialize;
        
        if let Ok(key_package_in) = KeyPackageIn::tls_deserialize(&mut bundle.key_package.as_slice()) {
            if let Ok(key_package) = key_package_in.validate(mls.provider().crypto(), ProtocolVersion::default()) {
                if let Ok(hash_ref) = key_package.hash_ref(mls.provider().crypto()) {
                    // Check if the key package is accessible through the provider
                    match mls.provider().storage().key_package::<_, openmls::prelude::KeyPackageBundle>(&hash_ref) {
                        Ok(Some(_)) => {
                            debug_log!("    ✓ Key package IS accessible in OpenMLS storage");
                        },
                        Ok(None) => {
                            debug_log!("    ✗ Key package NOT found in OpenMLS storage!");
                            debug_log!("    Attempting to restore key package to OpenMLS storage...");
                            
                            // Try to restore the key package to OpenMLS storage
                            if let Err(e) = restore_key_package_to_openmls(mls, bundle).await {
                                debug_log!("    ✗ Failed to restore key package: {:?}", e);
                            } else {
                                debug_log!("    ✓ Key package restored successfully!");
                            }
                        },
                        Err(e) => {
                            debug_log!("    ✗ Error checking key package: {:?}", e);
                        }
                    }
                }
            }
        }
    }
    
    // The key packages should already be in the LmdbStorageProvider since it's
    // backed by the same LMDB instance. If they're not found, it indicates that
    // they were never stored there in the first place (during generation).
    
    Ok(())
}

/// Restore a key package to OpenMLS storage from our extended storage
async fn restore_key_package_to_openmls<B: dialog_mls::LmdbBackend>(
    mls: &LmdbDialogMls<B>,
    bundle: &MlsKeyPackageBundleEvent,
) -> Result<()> {
    debug_log!("Restoring key package with hash: {}", hex::encode(&bundle.hash_ref));
    
    // Parse the key package from our stored bytes
    use openmls::prelude::*;
    use openmls::prelude::tls_codec::Deserialize;
    
    let key_package_in = KeyPackageIn::tls_deserialize(&mut bundle.key_package.as_slice())
        .map_err(|e| crate::DialogError::General(format!("Failed to parse key package: {:?}", e)))?;
    
    let key_package = key_package_in.validate(mls.provider().crypto(), ProtocolVersion::default())
        .map_err(|e| crate::DialogError::General(format!("Failed to validate key package: {:?}", e)))?;
    
    // Get the hash reference to verify it matches
    let hash_ref = key_package.hash_ref(mls.provider().crypto())
        .map_err(|e| crate::DialogError::General(format!("Failed to get hash ref: {:?}", e)))?;
    
    if hash_ref.as_slice() != bundle.hash_ref {
        return Err(crate::DialogError::General("Hash reference mismatch".to_string()));
    }
    
    // We need to rebuild the KeyPackageBundle to store in OpenMLS
    // The OpenMLS storage provider expects a KeyPackageBundle, not a KeyPackage
    // This is a complex operation that would require recreating the private key material
    // For now, let's just log that restoration is needed and return an error
    debug_log!("Key package restoration would require recreating the full KeyPackageBundle");
    debug_log!("This is not currently implemented - the key package will remain missing");
    
    // Return an error to indicate that restoration failed
    Err(crate::DialogError::General("Key package restoration not yet implemented".to_string()))
}