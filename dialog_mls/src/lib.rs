//! Dialog MLS - Stateless MLS operations for Dialog
//!
//! This crate provides MLS functionality without storage trait constraints,
//! designed to work with event-sourced architectures and explicit state management.

use std::collections::BTreeMap;

use nostr::{PublicKey, UnsignedEvent};
use openmls::prelude::*;
use openmls_traits::types::Ciphersuite;

pub mod constants;
pub mod crypto_provider;
pub mod error;
pub mod extension;
pub mod groups;
pub mod key_packages;

pub use constants::DEFAULT_CIPHERSUITE;
pub use crypto_provider::DialogMlsProvider;
pub use error::Error;
pub use extension::NostrGroupDataExtension;
pub use key_packages::KeyPackageResult;

/// Result type for Dialog MLS operations
pub type Result<T> = std::result::Result<T, Error>;

/// Main DialogMls struct - no storage parameter!
pub struct DialogMls {
    ciphersuite: Ciphersuite,
    provider: DialogMlsProvider,
}

/// Explicit state that callers manage
#[derive(Debug, Clone)]
pub struct MlsGroupState {
    pub group_id: Vec<u8>,
    pub serialized_group: Vec<u8>, // Serialized MlsGroup
    pub epoch: u64,
    pub exporter_secrets: BTreeMap<u64, Vec<u8>>,
}

/// Operations return both results and state updates
#[derive(Debug)]
pub struct GroupCreationResult {
    pub group_state: MlsGroupState,
    pub welcome_messages: Vec<(PublicKey, Vec<u8>)>, // (recipient, serialized welcome)
    pub group_info_event: UnsignedEvent,
}

/// Result of adding members to a group
#[derive(Debug)]
pub struct UpdateGroupResult {
    pub new_state: MlsGroupState,
    pub welcome_messages: Vec<(PublicKey, Vec<u8>)>,
    pub commit_message: Vec<u8>,
}

/// Result of encrypting a message
#[derive(Debug)]
pub struct EncryptionResult {
    pub mls_ciphertext: Vec<u8>,
    pub epoch: u64,
    pub exporter_secret: Vec<u8>,
}

/// Result of decrypting a message
#[derive(Debug)]
pub struct DecryptionResult {
    pub plaintext: Vec<u8>,
    pub sender: PublicKey,
    pub epoch: u64,
    pub updated_state: Option<MlsGroupState>,
}

/// Result of joining a group via welcome
#[derive(Debug)]
pub struct JoinGroupResult {
    pub group_state: MlsGroupState,
    pub group_metadata: NostrGroupDataExtension,
}

/// Configuration for creating a group
#[derive(Debug, Clone)]
pub struct NostrGroupConfigData {
    pub name: String,
    pub description: String,
    pub admins: Vec<PublicKey>,
    pub relays: Vec<String>,
    pub image_url: Option<String>,
    pub image_key: Option<Vec<u8>>,
}

impl DialogMls {
    /// Create a new DialogMls instance
    pub fn new() -> Self {
        Self {
            ciphersuite: DEFAULT_CIPHERSUITE,
            provider: DialogMlsProvider::new(),
        }
    }

    /// Create a new DialogMls instance with custom ciphersuite
    pub fn with_ciphersuite(ciphersuite: Ciphersuite) -> Self {
        Self {
            ciphersuite,
            provider: DialogMlsProvider::new(),
        }
    }

    /// Get the provider for lower-level operations
    pub fn provider(&self) -> &DialogMlsProvider {
        &self.provider
    }

    /// Get the ciphersuite
    pub fn ciphersuite(&self) -> Ciphersuite {
        self.ciphersuite
    }

    /// Export group state from an MlsGroup
    pub fn export_group_state(&self, group: &MlsGroup) -> Result<MlsGroupState> {
        let group_id = group.group_id().to_vec();
        // In OpenMLS 0.6, we would need to use a different serialization method
        // For now, we'll use a placeholder implementation
        let serialized_group = Vec::new(); // TODO: Implement proper serialization
        let epoch = group.epoch().as_u64();
        
        // Initialize empty exporter secrets - will be populated during operations
        let exporter_secrets = BTreeMap::new();

        Ok(MlsGroupState {
            group_id,
            serialized_group,
            epoch,
            exporter_secrets,
        })
    }

    /// Load an MlsGroup from serialized state
    pub fn load_group_from_state(&self, _group_state: &[u8]) -> Result<MlsGroup> {
        // TODO: Implement proper deserialization for OpenMLS 0.6
        // This is a placeholder implementation
        return Err(Error::NostrGroupDataExtensionNotFound);
    }

    /// Create a placeholder group info event
    /// TODO: Implement proper event creation based on group context
    fn create_group_info_event(&self, _group: &MlsGroup) -> Result<UnsignedEvent> {
        // This is a placeholder - in the full implementation, this would create
        // a proper Nostr event containing the group information
        use nostr::{Kind, PublicKey, Timestamp, UnsignedEvent, Tags};
        
        // Create a dummy public key for the unsigned event
        let dummy_pubkey = PublicKey::from_slice(&[1; 32]).unwrap();
        
        let unsigned_event = UnsignedEvent {
            id: None,
            pubkey: dummy_pubkey,
            created_at: Timestamp::now(),
            kind: Kind::Custom(104),
            tags: Tags::new(),
            content: String::new(),
        };
        
        Ok(unsigned_event)
    }
}

impl Default for DialogMls {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_dialog_mls() {
        let mls = DialogMls::new();
        assert_eq!(mls.ciphersuite(), DEFAULT_CIPHERSUITE);
    }

    #[test]
    fn test_with_ciphersuite() {
        let custom_ciphersuite = Ciphersuite::MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519;
        let mls = DialogMls::with_ciphersuite(custom_ciphersuite);
        assert_eq!(mls.ciphersuite(), custom_ciphersuite);
    }
}