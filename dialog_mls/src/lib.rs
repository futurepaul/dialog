//! Dialog MLS - Stateless MLS operations for Dialog
//!
//! This crate provides MLS functionality without storage trait constraints,
//! designed to work with event-sourced architectures and explicit state management.

use std::collections::BTreeMap;

use nostr::{PublicKey, UnsignedEvent, FromBech32};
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
        let epoch = group.epoch().as_u64();
        
        // For OpenMLS 0.6, we need to use the storage API to export the group
        // Since we can't serialize the group directly, we'll store a minimal state
        // and rely on the fact that MLS groups need to be reconstructed from storage
        // TODO: This is a simplified approach - in production we'd need proper serialization
        let serialized_group = self.serialize_group_for_storage(group)?;
        
        // Export current epoch secret for later use
        let mut exporter_secrets = BTreeMap::new();
        if let Ok(secret) = group.export_secret(&self.provider, "Dialog MLS", &[], 32) {
            exporter_secrets.insert(epoch, secret);
        }

        Ok(MlsGroupState {
            group_id,
            serialized_group,
            epoch,
            exporter_secrets,
        })
    }

    /// Load an MlsGroup from serialized state
    pub fn load_group_from_state(&self, group_state: &[u8]) -> Result<MlsGroup> {
        // For now, we'll implement a placeholder that returns an error
        // TODO: Implement proper group state deserialization
        // This requires careful handling of OpenMLS storage components
        self.deserialize_group_from_storage(group_state)
    }

    /// Serialize group state for storage by extracting the group ID
    fn serialize_group_for_storage(&self, group: &MlsGroup) -> Result<Vec<u8>> {
        // For OpenMLS 0.6 with proper storage, we only need to track the group ID
        // The actual group state is managed by the StorageProvider
        // We store the group ID so we can load the group later using MlsGroup::load()
        Ok(group.group_id().to_vec())
    }

    /// Deserialize group state from storage using OpenMLS load mechanism
    fn deserialize_group_from_storage(&self, data: &[u8]) -> Result<MlsGroup> {
        // Extract the group ID from the serialized data
        let group_id = GroupId::from_slice(data);
        
        // Use OpenMLS's built-in load mechanism to restore the group
        // This retrieves the group from the StorageProvider
        match MlsGroup::load(self.provider.storage(), &group_id) {
            Ok(Some(group)) => Ok(group),
            Ok(None) => {
                // Group doesn't exist in storage
                Err(Error::UnsupportedMessage(
                    "Group not found in storage - this may indicate the use of volatile MemoryStorage".to_string()
                ))
            }
            Err(e) => {
                // Storage error
                Err(Error::MemoryStorage(e))
            }
        }
    }

    /// Extract Nostr identity from OpenMLS credential
    pub fn extract_nostr_identity(&self, credential: &Credential) -> Result<PublicKey> {
        // For BasicCredential, the identity bytes contain the Nostr public key
        match credential.credential_type() {
            CredentialType::Basic => {
                // Convert to BasicCredential to access identity bytes
                let basic_credential = BasicCredential::try_from(credential.clone())?;
                let identity_bytes = basic_credential.identity();
                
                // For Nostr, we expect this to be either:
                // 1. Raw 32-byte public key
                // 2. Hex-encoded public key (64 chars)
                // 3. Bech32-encoded public key (npub...)
                
                if identity_bytes.len() == 32 {
                    // Raw 32-byte public key
                    PublicKey::from_slice(identity_bytes).map_err(Error::from)
                } else if identity_bytes.len() == 64 {
                    // Hex-encoded public key
                    let hex_str = std::str::from_utf8(identity_bytes)?;
                    PublicKey::from_hex(hex_str).map_err(Error::from)
                } else {
                    // Try to parse as string (could be bech32 or hex)
                    let identity_str = std::str::from_utf8(identity_bytes)?;
                    
                    // Try bech32 first (npub format)
                    if identity_str.starts_with("npub") {
                        use nostr::FromBech32;
                        PublicKey::from_bech32(identity_str)
                            .map_err(|e| Error::UnsupportedMessage(format!("Invalid bech32 public key: {}", e)))
                    } else {
                        // Try hex format
                        PublicKey::from_hex(identity_str).map_err(Error::from)
                    }
                }
            }
            _ => {
                // Unsupported credential type
                Err(Error::UnsupportedMessage(
                    format!("Unsupported credential type: {:?}", credential.credential_type())
                ))
            }
        }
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