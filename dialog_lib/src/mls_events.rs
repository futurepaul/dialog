//! Custom Nostr event kinds for MLS metadata storage
//! 
//! These events are internal only and never published to relays.
//! They provide an event-sourced approach to MLS state management.

use nostr::{Kind, PublicKey, Event, EventBuilder, Tag, TagKind, Timestamp, Keys};
use serde::{Deserialize, Serialize};

/// MLS Group State Events - stores serialized group ID
pub const KIND_MLS_GROUP_STATE: Kind = Kind::Custom(10100);

/// Stores user's key packages
pub const KIND_MLS_KEY_PACKAGE: Kind = Kind::Custom(10101);

/// Stores welcome messages
pub const KIND_MLS_WELCOME: Kind = Kind::Custom(10102);

/// Stores group metadata
pub const KIND_MLS_GROUP_INFO: Kind = Kind::Custom(10103);

/// Stores exporter secrets by epoch
pub const KIND_MLS_EPOCH_SECRETS: Kind = Kind::Custom(10104);

/// Encrypted messages
pub const KIND_MLS_APPLICATION_MSG: Kind = Kind::Custom(10200);

/// Group commits
pub const KIND_MLS_COMMIT: Kind = Kind::Custom(10201);

/// Group proposals
pub const KIND_MLS_PROPOSAL: Kind = Kind::Custom(10202);

/// MLS Group State stored in events
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MlsGroupStateEvent {
    pub group_id: Vec<u8>,
    pub epoch: u64,
    pub group_type: String,
}

/// Key Package stored in events
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MlsKeyPackageEvent {
    pub key_package: Vec<u8>,
    pub expiry: Timestamp,
    pub credential_type: String,
}

/// Welcome message stored in events
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MlsWelcomeEvent {
    pub welcome: Vec<u8>,
    pub from_pubkey: PublicKey,
    pub group_id: Vec<u8>,
}

/// Epoch secret stored in events
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MlsEpochSecretEvent {
    pub group_id: Vec<u8>,
    pub epoch: u64,
    pub secret: Vec<u8>,
}

/// Helper functions to create MLS events
impl MlsGroupStateEvent {
    pub fn to_event(&self, keys: &Keys) -> Result<Event, nostr::event::Error> {
        let group_id_hex = hex::encode(&self.group_id);
        let content = nostr::base64::engine::general_purpose::STANDARD.encode(&self.group_id);
        
        EventBuilder::new(
            KIND_MLS_GROUP_STATE,
            content,
        )
        .tags([
            Tag::identifier(group_id_hex),
            Tag::custom(TagKind::Custom("mls_epoch".into()), vec![self.epoch.to_string()]),
            Tag::custom(TagKind::Custom("mls_group_type".into()), vec![self.group_type.clone()]),
        ])
        .sign_with_keys(keys)
    }
}

impl MlsKeyPackageEvent {
    pub fn to_event(&self, keys: &Keys) -> Result<Event, nostr::event::Error> {
        let kp_hash = Self::compute_hash(&self.key_package);
        let content = nostr::base64::engine::general_purpose::STANDARD.encode(&self.key_package);
        
        EventBuilder::new(
            KIND_MLS_KEY_PACKAGE,
            content,
        )
        .tags([
            Tag::identifier(kp_hash),
            Tag::expiration(self.expiry),
            Tag::custom(TagKind::Custom("credential_type".into()), vec![self.credential_type.clone()]),
        ])
        .sign_with_keys(keys)
    }
    
    fn compute_hash(data: &[u8]) -> String {
        use nostr::hashes::{Hash, sha256::Hash as Sha256};
        let hash = Sha256::hash(data);
        hex::encode(hash.as_byte_array())
    }
}

impl MlsWelcomeEvent {
    pub fn to_event(&self, keys: &Keys) -> Result<Event, nostr::event::Error> {
        let welcome_id = Self::compute_hash(&self.welcome);
        let content = nostr::base64::engine::general_purpose::STANDARD.encode(&self.welcome);
        let group_id_hex = hex::encode(&self.group_id);
        
        EventBuilder::new(
            KIND_MLS_WELCOME,
            content,
        )
        .tags([
            Tag::identifier(welcome_id),
            Tag::public_key(self.from_pubkey),
            Tag::custom(TagKind::Custom("group_id".into()), vec![group_id_hex]),
        ])
        .sign_with_keys(keys)
    }
    
    fn compute_hash(data: &[u8]) -> String {
        use nostr::hashes::{Hash, sha256::Hash as Sha256};
        let hash = Sha256::hash(data);
        hex::encode(hash.as_byte_array())
    }
}

impl MlsEpochSecretEvent {
    pub fn to_event(&self, keys: &Keys) -> Result<Event, nostr::event::Error> {
        let group_id_hex = hex::encode(&self.group_id);
        let epoch_secret_id = format!("{}-{}", group_id_hex, self.epoch);
        let content = nostr::base64::engine::general_purpose::STANDARD.encode(&self.secret);
        
        EventBuilder::new(
            KIND_MLS_EPOCH_SECRETS,
            content,
        )
        .tags([
            Tag::identifier(epoch_secret_id),
            Tag::custom(TagKind::Custom("group_id".into()), vec![group_id_hex]),
            Tag::custom(TagKind::Custom("epoch".into()), vec![self.epoch.to_string()]),
        ])
        .sign_with_keys(keys)
    }
}

/// Helper to extract MLS metadata from events
pub fn extract_mls_group_state(event: &Event) -> Option<MlsGroupStateEvent> {
    if event.kind != KIND_MLS_GROUP_STATE {
        return None;
    }
    
    let group_id = nostr::base64::engine::general_purpose::STANDARD.decode(&event.content).ok()?;
    
    // Find epoch tag
    let epoch = event.tags
        .iter()
        .find(|tag| {
            if let Ok(parsed) = tag.to_vec() {
                parsed.get(0).map(|s| s == "mls_epoch").unwrap_or(false)
            } else {
                false
            }
        })?
        .to_vec()
        .get(1)?
        .parse()
        .ok()?;
        
    // Find group type tag    
    let group_type = event.tags
        .iter()
        .find(|tag| {
            if let Ok(parsed) = tag.to_vec() {
                parsed.get(0).map(|s| s == "mls_group_type").unwrap_or(false)
            } else {
                false
            }
        })?
        .to_vec()
        .get(1)?
        .to_string();
    
    Some(MlsGroupStateEvent {
        group_id,
        epoch,
        group_type,
    })
}

pub fn extract_mls_key_package(event: &Event) -> Option<MlsKeyPackageEvent> {
    if event.kind != KIND_MLS_KEY_PACKAGE {
        return None;
    }
    
    let key_package = nostr::base64::engine::general_purpose::STANDARD.decode(&event.content).ok()?;
    let expiry = event.tags.expiration()?;
    
    // Find credential type tag
    let credential_type = event.tags
        .iter()
        .find(|tag| {
            if let Ok(parsed) = tag.to_vec() {
                parsed.get(0).map(|s| s == "credential_type").unwrap_or(false)
            } else {
                false
            }
        })?
        .to_vec()
        .get(1)?
        .to_string();
    
    Some(MlsKeyPackageEvent {
        key_package,
        expiry,
        credential_type,
    })
}

pub fn extract_mls_welcome(event: &Event) -> Option<MlsWelcomeEvent> {
    if event.kind != KIND_MLS_WELCOME {
        return None;
    }
    
    let welcome = nostr::base64::engine::general_purpose::STANDARD.decode(&event.content).ok()?;
    let from_pubkey = event.tags.public_keys().next()?;
    
    // Find group_id tag
    let group_id_hex = event.tags
        .iter()
        .find(|tag| {
            if let Ok(parsed) = tag.to_vec() {
                parsed.get(0).map(|s| s == "group_id").unwrap_or(false)
            } else {
                false
            }
        })?
        .to_vec()
        .get(1)?;
    let group_id = hex::decode(group_id_hex).ok()?;
    
    Some(MlsWelcomeEvent {
        welcome,
        from_pubkey,
        group_id,
    })
}

pub fn extract_mls_epoch_secret(event: &Event) -> Option<MlsEpochSecretEvent> {
    if event.kind != KIND_MLS_EPOCH_SECRETS {
        return None;
    }
    
    let secret = nostr::base64::engine::general_purpose::STANDARD.decode(&event.content).ok()?;
    
    // Find group_id tag
    let group_id_hex = event.tags
        .iter()
        .find(|tag| {
            if let Ok(parsed) = tag.to_vec() {
                parsed.get(0).map(|s| s == "group_id").unwrap_or(false)
            } else {
                false
            }
        })?
        .to_vec()
        .get(1)?;
    let group_id = hex::decode(group_id_hex).ok()?;
    
    // Find epoch tag
    let epoch = event.tags
        .iter()
        .find(|tag| {
            if let Ok(parsed) = tag.to_vec() {
                parsed.get(0).map(|s| s == "epoch").unwrap_or(false)
            } else {
                false
            }
        })?
        .to_vec()
        .get(1)?
        .parse()
        .ok()?;
    
    Some(MlsEpochSecretEvent {
        group_id,
        epoch,
        secret,
    })
}