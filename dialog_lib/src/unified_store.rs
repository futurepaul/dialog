use nostr_sdk::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum UnifiedStoreError {
    #[error("Database error: {0}")]
    Database(String),
    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("Event builder error: {0}")]
    EventBuilder(#[from] nostr::event::builder::Error),
    #[error("Encryption error: {0}")]
    Encryption(String),
}

type Result<T> = std::result::Result<T, UnifiedStoreError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MlsStateType {
    DecryptedMessageCache = 0,
    GroupStateCache = 1,
    ProcessingCheckpoint = 2,
}

pub const KIND_DECRYPTED_MESSAGE_CACHE: Kind = Kind::Custom(29001);
pub const KIND_GROUP_STATE_CACHE: Kind = Kind::Custom(29002);
pub const KIND_PROCESSING_CHECKPOINT: Kind = Kind::Custom(29003);

pub struct UnifiedEventStore {
    // For now, we'll store events in memory
    // Later we can add LMDB support when we figure out the correct imports
    events: Arc<tokio::sync::RwLock<Vec<Event>>>,
    keys: Keys,
}

impl UnifiedEventStore {
    pub async fn new_lmdb<P: AsRef<Path>>(_path: P, keys: Keys) -> Result<Self> {
        // For now, just use memory storage
        // TODO: Add LMDB support when we figure out the correct imports
        Ok(Self {
            events: Arc::new(tokio::sync::RwLock::new(Vec::new())),
            keys,
        })
    }

    pub async fn new_memory(keys: Keys) -> Result<Self> {
        Ok(Self {
            events: Arc::new(tokio::sync::RwLock::new(Vec::new())),
            keys,
        })
    }

    pub async fn store_event(&self, event: Event) -> Result<()> {
        let mut events = self.events.write().await;
        // Simple deduplication by event ID
        if !events.iter().any(|e| e.id == event.id) {
            events.push(event);
        }
        Ok(())
    }

    pub async fn query_events(&self, filter: Filter) -> Result<Vec<Event>> {
        let events = self.events.read().await;
        let filtered: Vec<Event> = events.iter()
            .filter(|event| filter.match_event(event))
            .cloned()
            .collect();
        Ok(filtered)
    }

    pub async fn get_event(&self, id: EventId) -> Result<Option<Event>> {
        let events = self.events.read().await;
        Ok(events.iter().find(|e| e.id == id).cloned())
    }

    pub async fn delete_event(&self, id: EventId) -> Result<()> {
        let mut events = self.events.write().await;
        events.retain(|e| e.id != id);
        Ok(())
    }

    pub async fn cache_mls_state(
        &self,
        group_id: &[u8],
        state_type: MlsStateType,
        data: Vec<u8>,
    ) -> Result<()> {
        let encrypted = self.encrypt_for_self(&data)?;
        
        let kind = match state_type {
            MlsStateType::DecryptedMessageCache => KIND_DECRYPTED_MESSAGE_CACHE,
            MlsStateType::GroupStateCache => KIND_GROUP_STATE_CACHE,
            MlsStateType::ProcessingCheckpoint => KIND_PROCESSING_CHECKPOINT,
        };
        
        let event = EventBuilder::new(kind, encrypted)
            .custom_tag("group", vec![hex::encode(group_id)])
            .custom_tag("cached_at", vec![Timestamp::now().to_string()])
            .sign_with_keys(&self.keys)?;
        
        self.store_event(event).await
    }

    pub async fn get_cached_mls_state(
        &self,
        group_id: &[u8],
        state_type: MlsStateType,
    ) -> Result<Option<Vec<u8>>> {
        let kind = match state_type {
            MlsStateType::DecryptedMessageCache => KIND_DECRYPTED_MESSAGE_CACHE,
            MlsStateType::GroupStateCache => KIND_GROUP_STATE_CACHE,
            MlsStateType::ProcessingCheckpoint => KIND_PROCESSING_CHECKPOINT,
        };
        
        let filter = Filter::new()
            .kind(kind)
            .custom_tag("group", vec![hex::encode(group_id)]);
        
        let mut events = self.query_events(filter).await?;
        events.sort_by_key(|e| std::cmp::Reverse(e.created_at));
        
        if let Some(event) = events.first() {
            let decrypted = self.decrypt_from_self(&event.content)?;
            Ok(Some(decrypted))
        } else {
            Ok(None)
        }
    }

    pub async fn clear_cache_for_group(&self, group_id: &[u8]) -> Result<()> {
        let kinds = vec![
            KIND_DECRYPTED_MESSAGE_CACHE,
            KIND_GROUP_STATE_CACHE,
            KIND_PROCESSING_CHECKPOINT,
        ];
        
        for kind in kinds {
            let filter = Filter::new()
                .kind(kind)
                .custom_tag("group", vec![hex::encode(group_id)]);
            
            let events = self.query_events(filter).await?;
            for event in events {
                self.delete_event(event.id).await?;
            }
        }
        
        Ok(())
    }

    pub async fn get_mls_events_for_group(&self, group_id: &[u8]) -> Result<Vec<Event>> {
        let filter = Filter::new()
            .kinds(vec![
                Kind::MlsKeyPackage,
                Kind::MlsGroupMessage,
                Kind::MlsWelcome,
                Kind::GiftWrap,
            ])
            .custom_tag("h", vec![hex::encode(group_id)]);
        
        self.query_events(filter).await
    }

    pub async fn get_all_groups(&self) -> Result<Vec<Vec<u8>>> {
        let filter = Filter::new()
            .kind(KIND_GROUP_STATE_CACHE);
        
        let events = self.query_events(filter).await?;
        
        let mut groups: Vec<Vec<u8>> = events
            .iter()
            .filter_map(|event| {
                event.tags
                    .iter()
                    .find(|tag| {
                        if let Some(tag_kind) = tag.as_standardized() {
                            matches!(tag_kind, TagStandard::Custom(custom_tag) if custom_tag.as_ref().map(|s| s.as_str()) == Some("group"))
                        } else {
                            false
                        }
                    })
                    .and_then(|tag| tag.content())
                    .and_then(|group_hex| hex::decode(group_hex).ok())
            })
            .collect();
        
        groups.sort();
        groups.dedup();
        
        Ok(groups)
    }

    fn encrypt_for_self(&self, data: &[u8]) -> Result<String> {
        use nostr::nips::nip04;
        
        let secret_key = self.keys.secret_key();
        let public_key = self.keys.public_key();
        
        nip04::encrypt(secret_key, &public_key, std::str::from_utf8(data).map_err(|_| {
            UnifiedStoreError::Encryption("Invalid UTF-8 data".to_string())
        })?)
        .map_err(|e| UnifiedStoreError::Encryption(e.to_string()))
    }
    
    fn decrypt_from_self(&self, encrypted: &str) -> Result<Vec<u8>> {
        use nostr::nips::nip04;
        
        let secret_key = self.keys.secret_key();
        let public_key = self.keys.public_key();
        
        let decrypted = nip04::decrypt(secret_key, &public_key, encrypted)
            .map_err(|e| UnifiedStoreError::Encryption(e.to_string()))?;
        
        Ok(decrypted.into_bytes())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MlsGroupState {
    pub group_id: Vec<u8>,
    pub epoch: u64,
    pub members: Vec<String>,
    pub admin_public_keys: Vec<String>,
    pub relays: Vec<String>,
    pub last_processed_event: Option<EventId>,
    pub exporter_secrets: Vec<(u64, Vec<u8>)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecryptedMessage {
    pub event_id: EventId,
    pub group_id: Vec<u8>,
    pub sender: String,
    pub content: String,
    pub timestamp: Timestamp,
    pub sequence_number: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessingCheckpoint {
    pub group_id: Vec<u8>,
    pub last_processed_event: EventId,
    pub last_processed_timestamp: Timestamp,
    pub processed_count: u64,
}