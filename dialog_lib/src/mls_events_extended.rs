//! Extended MLS event types for complete state persistence
//! 
//! These event types store ALL MLS-related data to ensure complete
//! state can be reconstructed across sessions.

use nostr::{EventBuilder, Event, Kind, Tag, Keys, PublicKey};
use serde::{Serialize, Deserialize};
use crate::{Result, DialogError};

/// Complete key package bundle including all cryptographic material
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MlsKeyPackageBundleEvent {
    /// The serialized key package (public part)
    pub key_package: Vec<u8>,
    /// The hash reference of this key package
    pub hash_ref: Vec<u8>,
    /// The signature keypair used to sign this key package
    pub signature_keypair: Vec<u8>,
    /// The encryption keypair if any
    pub encryption_keypair: Option<Vec<u8>>,
    /// The OpenMLS internal reference
    pub openmls_ref: Vec<u8>,
    /// Expiry timestamp
    pub expiry: nostr::Timestamp,
    /// Creation timestamp
    pub created_at: nostr::Timestamp,
    /// Any additional metadata
    pub metadata: serde_json::Value,
}

/// Extended group state including all MLS group data
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MlsGroupStateExtendedEvent {
    /// Group ID
    pub group_id: Vec<u8>,
    /// Serialized MLS group (full OpenMLS state)
    pub serialized_group: Vec<u8>,
    /// Current epoch
    pub epoch: u64,
    /// All epoch secrets
    pub epoch_secrets: Vec<(u64, Vec<u8>)>,
    /// Group members with their leaf indices
    pub members: Vec<(PublicKey, u32)>,
    /// Group configuration
    pub config: serde_json::Value,
    /// Tree hash for verification
    pub tree_hash: Vec<u8>,
    /// Last commit timestamp
    pub last_commit: nostr::Timestamp,
}

/// OpenMLS provider state snapshot
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MlsProviderStateEvent {
    /// User's public key this state belongs to
    pub owner: PublicKey,
    /// All stored signature keypairs
    pub signature_keypairs: Vec<(Vec<u8>, Vec<u8>)>, // (public, private)
    /// All stored encryption keypairs  
    pub encryption_keypairs: Vec<(Vec<u8>, Vec<u8>)>, // (public, private)
    /// PSK (pre-shared key) data if any
    pub psks: Vec<(Vec<u8>, Vec<u8>)>, // (id, secret)
    /// Provider version for compatibility
    pub provider_version: String,
    /// Snapshot timestamp
    pub snapshot_at: nostr::Timestamp,
}

// Custom event kinds for extended storage
pub const KIND_MLS_KEY_PACKAGE_BUNDLE: Kind = Kind::Custom(30001);
pub const KIND_MLS_GROUP_STATE_EXTENDED: Kind = Kind::Custom(30002);
pub const KIND_MLS_PROVIDER_STATE: Kind = Kind::Custom(30003);

impl MlsKeyPackageBundleEvent {
    /// Convert to a Nostr event
    pub fn to_event(&self, keys: &Keys) -> Result<Event> {
        use nostr::base64::Engine;
        let content = nostr::base64::engine::general_purpose::STANDARD.encode(
            serde_json::to_vec(self).map_err(|e| DialogError::Serialization(e.to_string()))?
        );
        
        let event = EventBuilder::new(KIND_MLS_KEY_PACKAGE_BUNDLE, content)
            // CRITICAL: Add unique 'd' tag to prevent addressable event replacement
            .tag(Tag::custom(nostr::TagKind::d(), vec![hex::encode(&self.hash_ref)]))
            .tag(Tag::custom(nostr::TagKind::Custom("mls_type".into()), vec!["key_package_bundle".to_string()]))
            .tag(Tag::custom(nostr::TagKind::Custom("hash_ref".into()), vec![hex::encode(&self.hash_ref)]))
            .tag(Tag::custom(nostr::TagKind::Custom("expires".into()), vec![self.expiry.to_string()]))
            .tag(Tag::custom(nostr::TagKind::Custom("created".into()), vec![self.created_at.to_string()]))
            .sign_with_keys(keys)
            .map_err(|e| DialogError::General(format!("Failed to sign event: {}", e)))?;
            
        Ok(event)
    }
    
    /// Parse from a Nostr event
    pub fn from_event(event: &Event) -> Result<Self> {
        use nostr::base64::Engine;
        let data = nostr::base64::engine::general_purpose::STANDARD.decode(&event.content)
            .map_err(|e| DialogError::General(format!("Failed to decode base64: {}", e)))?;
        let bundle: Self = serde_json::from_slice(&data)
            .map_err(|e| DialogError::Serialization(e.to_string()))?;
        Ok(bundle)
    }
}

impl MlsGroupStateExtendedEvent {
    /// Convert to a Nostr event
    pub fn to_event(&self, keys: &Keys) -> Result<Event> {
        use nostr::base64::Engine;
        let content = nostr::base64::engine::general_purpose::STANDARD.encode(
            serde_json::to_vec(self).map_err(|e| DialogError::Serialization(e.to_string()))?
        );
        
        let event = EventBuilder::new(KIND_MLS_GROUP_STATE_EXTENDED, content)
            .tag(Tag::custom(nostr::TagKind::Custom("mls_type".into()), vec!["group_state_extended".to_string()]))
            .tag(Tag::custom(nostr::TagKind::Custom("group_id".into()), vec![hex::encode(&self.group_id)]))
            .tag(Tag::custom(nostr::TagKind::Custom("epoch".into()), vec![self.epoch.to_string()]))
            .tag(Tag::custom(nostr::TagKind::Custom("members".into()), vec![self.members.len().to_string()]))
            .tag(Tag::custom(nostr::TagKind::Custom("tree_hash".into()), vec![hex::encode(&self.tree_hash)]))
            .sign_with_keys(keys)
            .map_err(|e| DialogError::General(format!("Failed to sign event: {}", e)))?;
            
        Ok(event)
    }
    
    /// Parse from a Nostr event
    pub fn from_event(event: &Event) -> Result<Self> {
        use nostr::base64::Engine;
        let data = nostr::base64::engine::general_purpose::STANDARD.decode(&event.content)
            .map_err(|e| DialogError::General(format!("Failed to decode base64: {}", e)))?;
        let state: Self = serde_json::from_slice(&data)
            .map_err(|e| DialogError::Serialization(e.to_string()))?;
        Ok(state)
    }
}

impl MlsProviderStateEvent {
    /// Convert to a Nostr event
    pub fn to_event(&self, keys: &Keys) -> Result<Event> {
        // Encrypt this sensitive data to ourselves
        let content = serde_json::to_vec(self).map_err(|e| DialogError::Serialization(e.to_string()))?;
        let encrypted = nostr::nips::nip44::encrypt(
            keys.secret_key(),
            &keys.public_key(),
            content,
            nostr::nips::nip44::Version::default()
        ).map_err(|e| DialogError::General(format!("Failed to encrypt: {}", e)))?;
        
        let event = EventBuilder::new(KIND_MLS_PROVIDER_STATE, encrypted)
            .tag(Tag::custom(nostr::TagKind::Custom("mls_type".into()), vec!["provider_state".to_string()]))
            .tag(Tag::custom(nostr::TagKind::Custom("owner".into()), vec![self.owner.to_hex()]))
            .tag(Tag::custom(nostr::TagKind::Custom("version".into()), vec![self.provider_version.clone()]))
            .tag(Tag::custom(nostr::TagKind::Custom("snapshot_at".into()), vec![self.snapshot_at.to_string()]))
            .sign_with_keys(keys)
            .map_err(|e| DialogError::General(format!("Failed to sign event: {}", e)))?;
            
        Ok(event)
    }
    
    /// Parse from a Nostr event (requires keys to decrypt)
    pub fn from_event(event: &Event, keys: &Keys) -> Result<Self> {
        let decrypted = nostr::nips::nip44::decrypt(
            keys.secret_key(),
            &event.pubkey,
            event.content.clone()
        ).map_err(|e| DialogError::General(format!("Failed to decrypt: {}", e)))?;
        
        let state: Self = serde_json::from_slice(decrypted.as_bytes())
            .map_err(|e| DialogError::Serialization(e.to_string()))?;
        Ok(state)
    }
}

/// Helper to store all key package data when generating
pub async fn store_complete_key_package(
    store: &crate::UnifiedEventStore,
    key_package: &[u8],
    hash_ref: &[u8],
    signature_keypair: &openmls_basic_credential::SignatureKeyPair,
    expiry: nostr::Timestamp,
) -> Result<()> {
    // Create the extended bundle
    let bundle = MlsKeyPackageBundleEvent {
        key_package: key_package.to_vec(),
        hash_ref: hash_ref.to_vec(),
        signature_keypair: serde_json::to_vec(signature_keypair)
            .map_err(|e| DialogError::Serialization(e.to_string()))?,
        encryption_keypair: None, // Add if needed
        openmls_ref: hash_ref.to_vec(), // Use hash_ref as OpenMLS reference
        expiry,
        created_at: nostr::Timestamp::now(),
        metadata: serde_json::json!({
            "version": "1.0",
            "stored_by": "dialog_lib"
        }),
    };
    
    // Store as event
    let event = bundle.to_event(store.keys())?;
    store.store_event(event).await?;
    
    Ok(())
}

/// Helper to load all key packages for a user
pub async fn load_user_key_packages(
    store: &crate::UnifiedEventStore,
) -> Result<Vec<MlsKeyPackageBundleEvent>> {
    use nostr::Filter;
    
    let filter = Filter::new()
        .kind(KIND_MLS_KEY_PACKAGE_BUNDLE)
        .author(store.keys().public_key());
        
    let events = store.query_events(filter).await?;
    
    let mut bundles = Vec::new();
    for event in events {
        if let Ok(bundle) = MlsKeyPackageBundleEvent::from_event(&event) {
            // Check if not expired
            if bundle.expiry > nostr::Timestamp::now() {
                bundles.push(bundle);
            }
        }
    }
    
    Ok(bundles)
}