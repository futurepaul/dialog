//! Dialog MLS - Stateless MLS operations for Dialog
//!
//! This crate provides MLS functionality without storage trait constraints,
//! designed to work with event-sourced architectures and explicit state management.

use std::collections::BTreeMap;

use nostr::{PublicKey, UnsignedEvent};
use openmls::prelude::*;
use openmls_basic_credential::SignatureKeyPair;
use openmls_traits::types::Ciphersuite;

pub mod constants;
pub mod crypto_provider;
pub mod error;
pub mod extension;
pub mod groups;
pub mod key_packages;
pub mod welcome_types;
#[cfg(test)]
mod test_serde;
#[cfg(test)]
mod test_key_package_serde;

pub use constants::{DEFAULT_CIPHERSUITE, DIALOG_STORAGE_VERSION, NOSTR_GROUP_DATA_EXTENSION_TYPE, REQUIRED_EXTENSIONS};
pub use crypto_provider::{DialogMlsProvider, SqliteDialogMlsProvider};
pub use error::Error;
pub use extension::NostrGroupDataExtension;
pub use key_packages::KeyPackageResult;
pub use welcome_types::{WelcomePreview, ProcessedWelcome, ProcessedWelcomeState, WelcomeState, Welcome, Timestamp, ProcessedWelcomeStore};

/// Result type for Dialog MLS operations
pub type Result<T> = std::result::Result<T, Error>;

/// Main DialogMls struct - generic over provider type
pub struct DialogMls<P: openmls_traits::OpenMlsProvider> {
    ciphersuite: Ciphersuite,
    provider: P,
}

/// Type alias for the SQLite-based DialogMls
pub type SqliteDialogMls = DialogMls<SqliteDialogMlsProvider>;


/// Explicit state that callers manage
#[derive(Debug, Clone)]
pub struct MlsGroupState {
    pub group_id: Vec<u8>,
    pub serialized_group: Vec<u8>, // Serialized MlsGroup
    pub epoch: u64,
    pub exporter_secrets: BTreeMap<u64, Vec<u8>>,
    /// Public key bytes of our signature keypair for this group (ensures signature continuity)
    pub our_signature_public_key: Vec<u8>,
    /// Signature scheme used by our keypair
    pub our_signature_scheme: u16,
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
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct NostrGroupConfigData {
    pub name: String,
    pub description: String,
    pub admins: Vec<PublicKey>,
    pub relays: Vec<String>,
    pub image_url: Option<String>,
    pub image_key: Option<Vec<u8>>,
}


impl<P: openmls_traits::OpenMlsProvider> DialogMls<P> 
where
    P::CryptoProvider: openmls::prelude::OpenMlsCrypto,
{
    /// Create a new DialogMls instance with custom provider
    pub fn with_provider(ciphersuite: Ciphersuite, provider: P) -> Self {
        Self {
            ciphersuite,
            provider,
        }
    }

    /// Get the provider for lower-level operations
    pub fn provider(&self) -> &P {
        &self.provider
    }

    /// Get the ciphersuite
    pub fn ciphersuite(&self) -> Ciphersuite {
        self.ciphersuite
    }

    /// Export group state from an MlsGroup with signature keypair
    pub fn export_group_state_with_keypair(&self, group: &MlsGroup, signature_keypair: &SignatureKeyPair) -> Result<MlsGroupState> {
        self.export_group_state_with_keypair_and_previous(group, signature_keypair, None)
    }
    
    /// Export group state with optional previous state to preserve epoch secrets
    fn export_group_state_with_keypair_and_previous(
        &self, 
        group: &MlsGroup, 
        signature_keypair: &SignatureKeyPair,
        previous_state: Option<&MlsGroupState>
    ) -> Result<MlsGroupState> {
        let group_id = group.group_id().to_vec();
        let epoch = group.epoch().as_u64();
        
        // For OpenMLS 0.6, we need to use the storage API to export the group
        // Since we can't serialize the group directly, we'll store a minimal state
        // and rely on the fact that MLS groups need to be reconstructed from storage
        // TODO: This is a simplified approach - in production we'd need proper serialization
        let serialized_group = self.serialize_group_for_storage(group)?;
        
        // Preserve previous epochs' exporter secrets and add current epoch
        let mut exporter_secrets = BTreeMap::new();
        
        // If we have previous state, preserve its exporter secrets
        if let Some(prev_state) = previous_state {
            exporter_secrets.extend(prev_state.exporter_secrets.clone());
        }
        
        // Export and add current epoch secret
        if let Ok(secret) = group.export_secret(self.provider.crypto(), "nostr", b"nostr", 32) {
            exporter_secrets.insert(epoch, secret);
        }

        Ok(MlsGroupState {
            group_id,
            serialized_group,
            epoch,
            exporter_secrets,
            our_signature_public_key: signature_keypair.to_public_vec(),
            our_signature_scheme: signature_keypair.signature_scheme() as u16,
        })
    }

    /// Export group state from an MlsGroup (legacy method, loads keypair from storage)  
    pub fn export_group_state(&self, group: &MlsGroup) -> Result<MlsGroupState> {
        self.export_group_state_with_previous(group, None)
    }
    
    /// Export group state with optional previous state to preserve epoch secrets  
    fn export_group_state_with_previous(&self, group: &MlsGroup, previous_state: Option<&MlsGroupState>) -> Result<MlsGroupState> {
        let group_id = group.group_id().to_vec();
        let epoch = group.epoch().as_u64();
        
        // For OpenMLS 0.6, we need to use the storage API to export the group
        // Since we can't serialize the group directly, we'll store a minimal state
        // and rely on the fact that MLS groups need to be reconstructed from storage
        // TODO: This is a simplified approach - in production we'd need proper serialization
        let serialized_group = self.serialize_group_for_storage(group)?;
        
        // Preserve previous epochs' exporter secrets and add current epoch
        let mut exporter_secrets = BTreeMap::new();
        
        // If we have previous state, preserve its exporter secrets
        if let Some(prev_state) = previous_state {
            exporter_secrets.extend(prev_state.exporter_secrets.clone());
        }
        
        // Export and add current epoch secret
        if let Ok(secret) = group.export_secret(self.provider.crypto(), "nostr", b"nostr", 32) {
            exporter_secrets.insert(epoch, secret);
        }

        // Get our own leaf and extract signature key information
        let own_leaf = group.own_leaf_node()
            .ok_or_else(|| Error::GenericStorageError("Could not get own leaf from group".to_string()))?;
        let signature_key = own_leaf.signature_key();
        
        // Get the signature scheme from the ciphersuite (correct OpenMLS API)
        let signature_scheme = group.ciphersuite().signature_algorithm();

        Ok(MlsGroupState {
            group_id,
            serialized_group,
            epoch,
            exporter_secrets,
            our_signature_public_key: signature_key.as_slice().to_vec(),
            our_signature_scheme: signature_scheme as u16,
        })
    }

    /// Load an MlsGroup from serialized state
    pub fn load_group_from_state(&self, group_state: &[u8]) -> Result<MlsGroup> {
        // Load the group from storage using the serialized group ID
        self.deserialize_group_from_storage(group_state)
    }
    
    /// Load a group by its ID directly from storage
    pub fn load_group(&self, group_id: &[u8]) -> Result<Option<MlsGroupState>> {
        let group_id_obj = GroupId::from_slice(group_id);
        
        // Try to load the group from OpenMLS storage
        match MlsGroup::load(self.provider.storage(), &group_id_obj) {
            Ok(Some(group)) => {
                // Export the group state
                let state = self.export_group_state(&group)?;
                Ok(Some(state))
            }
            Ok(None) => Ok(None),
            Err(e) => Err(Error::GenericStorageError(format!("Failed to load group: {:?}", e))),
        }
    }

    /// Serialize group state for storage - uses OpenMLS storage provider pattern
    fn serialize_group_for_storage(&self, group: &MlsGroup) -> Result<Vec<u8>> {
        // In OpenMLS 0.6, we can't serialize MlsGroup directly
        // Instead, we serialize the storage provider state that contains the group
        
        // For now, we'll store a minimal representation and rely on 
        // the storage provider having the actual group state
        let group_id = group.group_id().to_vec();
        let epoch = group.epoch().as_u64();
        
        // Create a minimal state representation 
        use serde_json;
        let state_info = serde_json::json!({
            "group_id": nostr::util::hex::encode(&group_id),
            "epoch": epoch,
            "storage_available": true
        });
        
        serde_json::to_vec(&state_info)
            .map_err(|e| Error::UnsupportedMessage(format!("Failed to serialize group info: {}", e)))
    }

    /// Deserialize group state from storage - loads from LMDB storage
    fn deserialize_group_from_storage(&self, data: &[u8]) -> Result<MlsGroup> {
        // Parse the serialized state to get the group ID
        use serde_json;
        let state_info: serde_json::Value = serde_json::from_slice(data)
            .map_err(|e| Error::UnsupportedMessage(format!("Failed to parse group state: {}", e)))?;
        
        // Extract the group ID
        let group_id_hex = state_info.get("group_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| Error::UnsupportedMessage("Missing group_id in state".to_string()))?;
        
        let group_id_bytes = nostr::util::hex::decode(group_id_hex)
            .map_err(|e| Error::UnsupportedMessage(format!("Invalid group ID hex: {}", e)))?;
        
        let group_id = GroupId::from_slice(&group_id_bytes);
        
        // Load the group from LMDB storage
        MlsGroup::load(self.provider.storage(), &group_id)
            .map_err(|e| Error::GenericStorageError(format!("Failed to load group from storage: {:?}", e)))?
            .ok_or_else(|| Error::GenericStorageError(format!("Group {} not found in storage", group_id_hex)))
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
                    
                    // Use PublicKey::parse which handles both hex and npub formats
                    PublicKey::parse(identity_str)
                        .map_err(|e| Error::UnsupportedMessage(format!("Invalid public key: {}", e)))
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

    /// Check if a group exists in LMDB storage
    pub fn has_group_in_storage(&self, group_id: &[u8]) -> bool {
        let group_id_obj = GroupId::from_slice(group_id);
        // Try to load the group - if it exists, this will succeed
        matches!(MlsGroup::load(self.provider.storage(), &group_id_obj), Ok(Some(_)))
    }
    
    /// Get all group IDs currently in storage
    pub fn list_groups_in_memory(&self) -> Vec<Vec<u8>> {
        // Unfortunately, storage providers don't provide a direct way to list groups
        // This is a limitation of OpenMLS storage providers
        // We'll need to track this at the MlsService level
        vec![]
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

    /// Create credential with key from Nostr identity and signature keypair
    pub fn create_credential_with_keys(
        &self,
        identity: &PublicKey,
        signature_keypair: &SignatureKeyPair,
    ) -> Result<CredentialWithKey> {
        // Create a basic credential with the Nostr public key as identity - same pattern as working nostr-mls
        let public_key_hex: String = identity.to_hex();
        let credential = BasicCredential::new(public_key_hex.into());
        
        // Convert to CredentialWithKey
        Ok(CredentialWithKey {
            credential: credential.into(),
            signature_key: signature_keypair.public().into(),
        })
    }

    /// Load signature keypair from storage using the public key reference
    pub fn load_signature_keypair(&self, _public_key_ref: &[u8]) -> Result<SignatureKeyPair> {
        // This is not used anymore since we're loading the keypair differently
        // But we need to keep it for now to avoid compilation errors
        Err(Error::GenericStorageError(
            "This method is deprecated - signature keypairs are managed by OpenMLS internally".to_string()
        ))
    }
}

impl SqliteDialogMls {
    /// Create a new DialogMls instance with SQLite storage at the given path
    pub fn new(db_path: &std::path::Path) -> Result<Self> {
        let provider = SqliteDialogMlsProvider::new(db_path)?;
        Ok(Self::with_provider(DEFAULT_CIPHERSUITE, provider))
    }
    
    /// Create a new DialogMls instance with in-memory SQLite storage
    pub fn new_in_memory() -> Result<Self> {
        let provider = SqliteDialogMlsProvider::new_in_memory()?;
        Ok(Self::with_provider(DEFAULT_CIPHERSUITE, provider))
    }

    /// Create a new DialogMls instance with custom ciphersuite and SQLite storage
    pub fn with_ciphersuite(ciphersuite: Ciphersuite, db_path: &std::path::Path) -> Result<Self> {
        let provider = SqliteDialogMlsProvider::new(db_path)?;
        Ok(Self::with_provider(ciphersuite, provider))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_memory_dialog_mls() {
        let mls = SqliteDialogMls::new_in_memory().unwrap();
        assert_eq!(mls.ciphersuite(), DEFAULT_CIPHERSUITE);
    }

    #[test]
    fn test_memory_with_ciphersuite() {
        let custom_ciphersuite = Ciphersuite::MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519;
        let temp_dir = tempfile::TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let mls = SqliteDialogMls::with_ciphersuite(custom_ciphersuite, &db_path).unwrap();
        assert_eq!(mls.ciphersuite(), custom_ciphersuite);
    }
}