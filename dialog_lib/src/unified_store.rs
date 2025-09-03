use nostr_sdk::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;
use thiserror::Error;
use nostr::{SingleLetterTag, Alphabet, Tag, TagKind};
use tempfile::TempDir;

pub mod lmdb_backend;
use lmdb_backend::LmdbBackend;

#[derive(Debug, Error)]
pub enum UnifiedStoreError {
    #[error("Database error: {0}")]
    Database(String),
    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("Event builder error: {0}")]
    EventBuilder(#[from] nostr::event::builder::Error),
    #[error("Tag error: {0}")]
    Tag(#[from] nostr::event::tag::Error),
    #[error("Event error: {0}")]
    Event(#[from] nostr::event::Error),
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
pub const KIND_CONTACT_LIST: Kind = Kind::Custom(29004);
pub const KIND_LOCAL_MESSAGES: Kind = Kind::Custom(29005);

#[derive(Debug)]
pub struct UnifiedEventStore {
    backend: Arc<LmdbBackend>,
    keys: Keys,
}

impl UnifiedEventStore {
    pub fn new<P: AsRef<Path>>(path: P, keys: Keys) -> Result<Self> {
        let backend = LmdbBackend::new(&path)?;
        Ok(Self {
            backend: Arc::new(backend),
            keys,
        })
    }
    
    /// Convenience constructor for tests that automatically cleans up
    pub fn new_temp(keys: Keys) -> Result<(Self, TempDir)> {
        let temp_dir = TempDir::new()
            .map_err(|e| UnifiedStoreError::Database(format!("Failed to create temp dir: {}", e)))?;
        let store = Self::new(temp_dir.path(), keys)?;
        Ok((store, temp_dir))
    }
    
    /// Create an in-memory store (uses temp directory that will be cleaned up)
    pub fn new_in_memory(keys: Keys) -> Result<Self> {
        let temp_dir = TempDir::new()
            .map_err(|e| UnifiedStoreError::Database(format!("Failed to create temp dir: {}", e)))?;
        let backend = LmdbBackend::new(temp_dir.path())?;
        Ok(Self {
            backend: Arc::new(backend),
            keys,
        })
    }

    /// Get a reference to the backend
    pub fn backend(&self) -> Arc<LmdbBackend> {
        Arc::clone(&self.backend)
    }
    
    
    /// Get a reference to the keys
    pub fn keys(&self) -> &Keys {
        &self.keys
    }
    

    /// Inspect storage contents with optional filtering
    pub fn inspect_storage(&self, filter: Option<crate::storage_debug::StorageFilter>) -> Result<()> {
        let inspector = crate::storage_debug::StorageInspector::new(&self.backend);
        inspector.print_storage_summary(filter)
    }

    /// Export events as JSON with optional filtering
    pub fn export_events_json(&self, filter: Option<crate::storage_debug::StorageFilter>) -> Result<String> {
        let inspector = crate::storage_debug::StorageInspector::new(&self.backend);
        inspector.export_events_json(filter)
    }

    /// Create a storage filter for inspection
    pub fn create_storage_filter() -> crate::storage_debug::StorageFilter {
        crate::storage_debug::StorageFilter::new()
    }

    pub async fn store_event(&self, event: Event) -> Result<()> {
        self.backend.store_event_separated(&event)
    }

    pub async fn query_events(&self, filter: Filter) -> Result<Vec<Event>> {
        self.backend.query_by_filter(&filter)
    }

    pub async fn get_event(&self, id: EventId) -> Result<Option<Event>> {
        self.backend.get_event(&id.to_string())
    }

    pub async fn delete_event(&self, id: EventId) -> Result<()> {
        self.backend.delete_event(&id.to_string())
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
        
        let group_id_hex = hex::encode(group_id);
        let group_tag = Tag::parse(["group", &group_id_hex])?;
        let cached_at_tag = Tag::parse(["cached_at", &Timestamp::now().to_string()])?;
        
        let event = EventBuilder::new(kind, encrypted)
            .tags([group_tag, cached_at_tag])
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
        
        let group_id_hex = hex::encode(group_id);
        
        // Filter by kind - for now don't filter by group tag in the query
        // TODO: Use proper filter API when available
        let filter = Filter::new()
            .kind(kind);
        
        let mut events = self.query_events(filter).await?;
        
        // Filter by group tag manually
        events.retain(|event| {
            event.tags.iter().any(|tag| {
                let tag_values = tag.as_slice();
                tag_values.len() >= 2 && tag_values[0] == "group" && tag_values[1] == group_id_hex
            })
        });
        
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
        
        let group_id_hex = hex::encode(group_id);
        
        for kind in kinds {
            let filter = Filter::new()
                .kind(kind);
            
            let mut events = self.query_events(filter).await?;
            
            // Filter by group tag manually (same as get_cached_mls_state)
            events.retain(|event| {
                event.tags.iter().any(|tag| {
                    let tag_values = tag.as_slice();
                    tag_values.len() >= 2 && tag_values[0] == "group" && tag_values[1] == group_id_hex
                })
            });
            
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
            .custom_tag(SingleLetterTag::lowercase(Alphabet::H), hex::encode(group_id));
        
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
                    .find(|tag| tag.kind() == TagKind::from("group"))
                    .and_then(|tag| tag.content())
                    .and_then(|group_hex| hex::decode(group_hex).ok())
            })
            .collect();
        
        groups.sort();
        groups.dedup();
        
        Ok(groups)
    }
    
    pub async fn get_unpublished_events(&self) -> Result<Vec<Event>> {
        // For now, return all events
        // TODO: Track which events have been published
        self.backend.get_all_events()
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
    
    // Memory storage methods for OpenMLS MemoryStorage persistence
    
    /// Store the entire serialized MemoryStorage blob
    pub async fn store_mls_memory_storage(&self, identity: &str, data: &[u8]) -> Result<()> {
        self.backend.store_mls_memory_storage(identity, data)
    }
    
    /// Load the entire serialized MemoryStorage blob
    pub async fn load_mls_memory_storage(&self, identity: &str) -> Result<Option<Vec<u8>>> {
        self.backend.load_mls_memory_storage(identity)
    }
    
    /// Delete the serialized MemoryStorage blob
    pub async fn delete_mls_memory_storage(&self, identity: &str) -> Result<()> {
        self.backend.delete_mls_memory_storage(identity)
    }

    /// Store contacts list for persistence across restarts
    pub async fn store_contacts(&self, contacts: &[crate::types::Contact]) -> Result<()> {
        use serde_json;
        
        let contacts_json = serde_json::to_string(contacts)
            .map_err(|e| UnifiedStoreError::Serialization(e))?;
        
        let encrypted_content = self.encrypt_for_self(contacts_json.as_bytes())?;
        
        let event = EventBuilder::new(KIND_CONTACT_LIST, encrypted_content)
            .tag(Tag::custom(TagKind::Custom("data_type".into()), vec!["contact_list".to_string()]))
            .sign(&self.keys).await?;
        
        self.store_event(event).await?;
        Ok(())
    }

    /// Load contacts list from storage
    pub async fn load_contacts(&self) -> Result<Vec<crate::types::Contact>> {
        let filter = Filter::new()
            .kind(KIND_CONTACT_LIST)
            .author(self.keys.public_key())
            .limit(1); // Only get the most recent
        
        let events = self.query_events(filter).await?;
        
        if let Some(event) = events.last() {
            // Decrypt the content
            let decrypted_data = self.decrypt_from_self(&event.content)?;
            let contacts_json = String::from_utf8(decrypted_data)
                .map_err(|e| UnifiedStoreError::Database(format!("Invalid UTF-8: {}", e)))?;
            
            // Deserialize contacts
            let contacts: Vec<crate::types::Contact> = serde_json::from_str(&contacts_json)
                .map_err(|e| UnifiedStoreError::Serialization(e))?;
            
            Ok(contacts)
        } else {
            // No contacts stored yet
            Ok(Vec::new())
        }
    }

    /// Store a locally sent message
    pub async fn store_local_message(&self, message: LocalMessage) -> Result<()> {
        let message_json = serde_json::to_string(&message)?;
        let encrypted_content = self.encrypt_for_self(message_json.as_bytes())?;
        
        let event = EventBuilder::new(KIND_LOCAL_MESSAGES, encrypted_content)
            .tag(Tag::custom(
                TagKind::SingleLetter(SingleLetterTag::lowercase(Alphabet::G)), 
                vec![hex::encode(&message.group_id)]
            ))
            .tag(Tag::custom(
                TagKind::Custom("timestamp".into()), 
                vec![message.timestamp.to_string()]
            ))
            .sign(&self.keys).await?;
        
        self.store_event(event).await?;
        Ok(())
    }

    /// Load locally sent messages for a specific group
    pub async fn load_local_messages(&self, group_id: &[u8]) -> Result<Vec<LocalMessage>> {
        let group_id_hex = hex::encode(group_id);
        
        let filter = Filter::new()
            .kind(KIND_LOCAL_MESSAGES)
            .author(self.keys.public_key())
            .custom_tag(SingleLetterTag::lowercase(Alphabet::G), group_id_hex); // Using 'g' for group_id
        
        let events = self.query_events(filter).await?;
        let mut messages = Vec::new();
        
        for event in events {
            // Decrypt the content
            let decrypted_data = self.decrypt_from_self(&event.content)?;
            let message_json = String::from_utf8(decrypted_data)
                .map_err(|e| UnifiedStoreError::Database(format!("Invalid UTF-8: {}", e)))?;
            
            // Deserialize message
            let message: LocalMessage = serde_json::from_str(&message_json)?;
            messages.push(message);
        }
        
        // Sort by timestamp (oldest first)
        messages.sort_by_key(|msg| msg.timestamp);
        Ok(messages)
    }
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
pub struct LocalMessage {
    pub group_id: Vec<u8>,
    pub sender_pubkey: String,
    pub content: String,
    pub timestamp: i64,
    pub nostr_event_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessingCheckpoint {
    pub group_id: Vec<u8>,
    pub last_processed_event: EventId,
    pub last_processed_timestamp: Timestamp,
    pub processed_count: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::test_helpers::*;
    
    #[tokio::test]
    async fn test_event_deduplication() {
        let (store, _temp_dir, keys) = create_test_store();
        
        // Create an event with specific content to get deterministic ID
        let event = create_test_event("test deduplication", Kind::TextNote, &keys);
        
        // Store same event twice
        store.store_event(event.clone()).await.unwrap();
        store.store_event(event.clone()).await.unwrap();
        
        // Should only have one copy
        let events = store.query_events(Filter::new()).await.unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].id, event.id);
    }
    
    #[tokio::test]
    async fn test_event_filtering() {
        let (store, _temp_dir, keys) = create_test_store();
        
        // Store different kinds of events
        let text_event = create_test_event("text note", Kind::TextNote, &keys);
        let key_package_event = create_test_event("key package", Kind::MlsKeyPackage, &keys);
        let group_message_event = create_test_event("group message", Kind::MlsGroupMessage, &keys);
        
        store.store_event(text_event).await.unwrap();
        store.store_event(key_package_event).await.unwrap();
        store.store_event(group_message_event).await.unwrap();
        
        // Query by kind
        let filter = Filter::new().kind(Kind::MlsKeyPackage);
        let events = store.query_events(filter).await.unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, Kind::MlsKeyPackage);
        
        // Query multiple kinds
        let filter = Filter::new().kinds([Kind::MlsKeyPackage, Kind::MlsGroupMessage]);
        let events = store.query_events(filter).await.unwrap();
        assert_eq!(events.len(), 2);
    }
    
    #[tokio::test]
    async fn test_mls_state_caching() {
        let (store, _temp_dir, _keys) = create_test_store();
        let group_id = b"test_group_id";
        let state_data = b"encrypted_state_data";
        
        // Cache state
        store.cache_mls_state(
            group_id,
            MlsStateType::GroupStateCache,
            state_data.to_vec()
        ).await.unwrap();
        
        // Retrieve state
        let cached = store.get_cached_mls_state(
            group_id,
            MlsStateType::GroupStateCache
        ).await.unwrap();
        
        assert_eq!(cached, Some(state_data.to_vec()));
        
        // Cache newer state
        let new_state_data = b"new_encrypted_state_data";
        store.cache_mls_state(
            group_id,
            MlsStateType::GroupStateCache,
            new_state_data.to_vec()
        ).await.unwrap();
        
        // Should retrieve the newest state
        let cached = store.get_cached_mls_state(
            group_id,
            MlsStateType::GroupStateCache
        ).await.unwrap();
        
        assert_eq!(cached, Some(new_state_data.to_vec()));
    }
    
    #[tokio::test]
    async fn test_cache_different_types() {
        let (store, _temp_dir, _keys) = create_test_store();
        let group_id = b"test_group";
        
        // Cache different types
        store.cache_mls_state(group_id, MlsStateType::DecryptedMessageCache, b"messages".to_vec()).await.unwrap();
        store.cache_mls_state(group_id, MlsStateType::GroupStateCache, b"group_state".to_vec()).await.unwrap();
        store.cache_mls_state(group_id, MlsStateType::ProcessingCheckpoint, b"checkpoint".to_vec()).await.unwrap();
        
        // Retrieve each type
        let messages = store.get_cached_mls_state(group_id, MlsStateType::DecryptedMessageCache).await.unwrap();
        let group_state = store.get_cached_mls_state(group_id, MlsStateType::GroupStateCache).await.unwrap();
        let checkpoint = store.get_cached_mls_state(group_id, MlsStateType::ProcessingCheckpoint).await.unwrap();
        
        assert_eq!(messages, Some(b"messages".to_vec()));
        assert_eq!(group_state, Some(b"group_state".to_vec()));
        assert_eq!(checkpoint, Some(b"checkpoint".to_vec()));
    }
    
    #[tokio::test]
    async fn test_clear_cache_for_group() {
        let (store, _temp_dir, _keys) = create_test_store();
        let group_id = b"test_group";
        
        // Cache multiple states
        store.cache_mls_state(group_id, MlsStateType::DecryptedMessageCache, b"messages".to_vec()).await.unwrap();
        store.cache_mls_state(group_id, MlsStateType::GroupStateCache, b"state".to_vec()).await.unwrap();
        
        // Clear cache
        store.clear_cache_for_group(group_id).await.unwrap();
        
        // Should be empty
        let messages = store.get_cached_mls_state(group_id, MlsStateType::DecryptedMessageCache).await.unwrap();
        let state = store.get_cached_mls_state(group_id, MlsStateType::GroupStateCache).await.unwrap();
        
        assert_eq!(messages, None);
        assert_eq!(state, None);
    }
    
    #[tokio::test]
    async fn test_get_all_groups() {
        let (store, _temp_dir, _keys) = create_test_store();
        
        // Cache states for different groups
        let group1 = b"group_1";
        let group2 = b"group_2";
        let group3 = b"group_3";
        
        store.cache_mls_state(group1, MlsStateType::GroupStateCache, b"state1".to_vec()).await.unwrap();
        store.cache_mls_state(group2, MlsStateType::GroupStateCache, b"state2".to_vec()).await.unwrap();
        store.cache_mls_state(group3, MlsStateType::GroupStateCache, b"state3".to_vec()).await.unwrap();
        
        // Also cache other types (should not be included)
        store.cache_mls_state(group1, MlsStateType::DecryptedMessageCache, b"messages".to_vec()).await.unwrap();
        
        let groups = store.get_all_groups().await.unwrap();
        assert_eq!(groups.len(), 3);
        
        // Should be sorted
        assert!(groups.contains(&group1.to_vec()));
        assert!(groups.contains(&group2.to_vec()));
        assert!(groups.contains(&group3.to_vec()));
    }
    
    #[tokio::test]
    async fn test_get_mls_events_for_group() {
        let (store, _temp_dir, keys) = create_test_store();
        let group_id = b"test_group";
        let group_id_hex = hex::encode(group_id);
        
        // Create events with group tag
        let h_tag = Tag::parse(["h", &group_id_hex]).unwrap();
        
        let key_package = create_tagged_event("key package", Kind::MlsKeyPackage, vec![h_tag.clone()], &keys);
        let welcome = create_tagged_event("welcome", Kind::MlsWelcome, vec![h_tag.clone()], &keys);
        let group_msg = create_tagged_event("message", Kind::MlsGroupMessage, vec![h_tag.clone()], &keys);
            
        // Store events
        store.store_event(key_package).await.unwrap();
        store.store_event(welcome).await.unwrap();
        store.store_event(group_msg).await.unwrap();
        
        // Also store unrelated event
        let unrelated = create_test_event("unrelated", Kind::TextNote, &keys);
        store.store_event(unrelated).await.unwrap();
        
        // Get MLS events for group
        let events = store.get_mls_events_for_group(group_id).await.unwrap();
        assert_eq!(events.len(), 3);
        
        // Check all are MLS events
        for event in events {
            assert!(matches!(event.kind, 
                Kind::MlsKeyPackage | Kind::MlsWelcome | Kind::MlsGroupMessage | Kind::GiftWrap
            ));
        }
    }
    
    #[tokio::test]
    async fn test_event_crud_operations() {
        let (store, _temp_dir, keys) = create_test_store();
        
        // Create and store event
        let event = create_test_event("test content", Kind::TextNote, &keys);
        let event_id = event.id;
        
        store.store_event(event.clone()).await.unwrap();
        
        // Get event by ID
        let retrieved = store.get_event(event_id).await.unwrap();
        assert_eq!(retrieved, Some(event.clone()));
        
        // Delete event
        store.delete_event(event_id).await.unwrap();
        
        // Should be gone
        let retrieved = store.get_event(event_id).await.unwrap();
        assert_eq!(retrieved, None);
    }
}