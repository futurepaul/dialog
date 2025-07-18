//! Event kind definitions and helpers for storage separation
//! 
//! This module defines all event kinds used in the system and provides
//! helpers to determine which events should be synced to relays and
//! which contain private key material.

use nostr::Kind;

// ===== PUBLIC EVENTS (Syncable to Relays) =====
pub const MLS_KEY_PACKAGE: Kind = Kind::MlsKeyPackage;     // 443
pub const MLS_WELCOME: Kind = Kind::MlsWelcome;           // 444  
pub const MLS_GROUP_MESSAGE: Kind = Kind::MlsGroupMessage; // 445

// ===== PRIVATE EVENTS (NEVER Sync) =====
// Ephemeral range (20000-29999) - Not stored by relays
pub const CACHE_DECRYPTED_MESSAGE: Kind = Kind::Custom(29001);
pub const CACHE_GROUP_STATE: Kind = Kind::Custom(29002);
pub const CACHE_PROCESSING_CHECKPOINT: Kind = Kind::Custom(29003);
pub const CACHE_CONTACT_LIST: Kind = Kind::Custom(29004);

// Addressable range (30000-39999) - Private extended data
pub const MLS_KEY_PACKAGE_BUNDLE: Kind = Kind::Custom(30001); // Contains private keys!
pub const MLS_GROUP_STATE_EXTENDED: Kind = Kind::Custom(30002); // Contains epoch secrets!
pub const MLS_PROVIDER_STATE: Kind = Kind::Custom(30003); // Contains all keys!

/// Check if an event should be synced to relays
pub fn is_syncable(kind: Kind) -> bool {
    matches!(kind, 
        Kind::MlsKeyPackage |     // 443
        Kind::MlsWelcome |        // 444
        Kind::MlsGroupMessage     // 445
    )
}

/// Check if an event contains private key material
pub fn contains_private_keys(kind: Kind) -> bool {
    matches!(kind,
        Kind::Custom(30001) |  // Key package bundle
        Kind::Custom(30002) |  // Group state with secrets
        Kind::Custom(30003)    // Provider state
    )
}

/// Safety check before any relay operation
pub fn verify_sync_safety(kind: Kind) -> Result<(), String> {
    if contains_private_keys(kind) {
        Err(format!(
            "CRITICAL: Attempt to sync private key material! Kind {} contains private keys and must NEVER be synced to relays",
            kind
        ))
    } else if !is_syncable(kind) {
        Err(format!(
            "WARNING: Kind {} is not marked as syncable. Only kinds 443, 444, 445 should be synced",
            kind
        ))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_syncable_kinds() {
        assert!(is_syncable(MLS_KEY_PACKAGE));
        assert!(is_syncable(MLS_WELCOME));
        assert!(is_syncable(MLS_GROUP_MESSAGE));
        
        assert!(!is_syncable(CACHE_DECRYPTED_MESSAGE));
        assert!(!is_syncable(MLS_KEY_PACKAGE_BUNDLE));
        assert!(!is_syncable(MLS_GROUP_STATE_EXTENDED));
        assert!(!is_syncable(MLS_PROVIDER_STATE));
    }

    #[test]
    fn test_private_key_kinds() {
        assert!(contains_private_keys(MLS_KEY_PACKAGE_BUNDLE));
        assert!(contains_private_keys(MLS_GROUP_STATE_EXTENDED));
        assert!(contains_private_keys(MLS_PROVIDER_STATE));
        
        assert!(!contains_private_keys(MLS_KEY_PACKAGE));
        assert!(!contains_private_keys(MLS_WELCOME));
        assert!(!contains_private_keys(MLS_GROUP_MESSAGE));
        assert!(!contains_private_keys(CACHE_DECRYPTED_MESSAGE));
    }

    #[test]
    fn test_sync_safety_verification() {
        // Public events should pass
        assert!(verify_sync_safety(MLS_KEY_PACKAGE).is_ok());
        assert!(verify_sync_safety(MLS_WELCOME).is_ok());
        assert!(verify_sync_safety(MLS_GROUP_MESSAGE).is_ok());
        
        // Private events with keys should fail
        assert!(verify_sync_safety(MLS_KEY_PACKAGE_BUNDLE).is_err());
        assert!(verify_sync_safety(MLS_GROUP_STATE_EXTENDED).is_err());
        assert!(verify_sync_safety(MLS_PROVIDER_STATE).is_err());
        
        // Other private events should also fail
        assert!(verify_sync_safety(CACHE_DECRYPTED_MESSAGE).is_err());
    }
}