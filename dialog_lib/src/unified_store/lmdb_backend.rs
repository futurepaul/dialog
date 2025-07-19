use heed::{Database, Env, EnvOpenOptions};
use heed::types::{Str, SerdeJson};
use nostr_sdk::prelude::*;
use std::path::Path;
use super::{UnifiedStoreError, Result};
use crate::debug_log;
use serde::{Serialize, Deserialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct SyncMetadata {
    pub event_id: EventId,
    pub synced_to: Vec<String>,  // Relay URLs
    pub last_sync: Timestamp,
    pub sync_status: SyncStatus,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum SyncStatus {
    Pending,
    Synced,
    Failed(String),
}

#[derive(Debug)]
pub struct LmdbBackend {
    env: Env,
    events: Database<Str, SerdeJson<Event>>,
    index_by_kind: Database<SerdeJson<(Kind, Timestamp)>, Str>,
    _index_by_author: Database<SerdeJson<(PublicKey, Timestamp)>, Str>,
    // Memory storage database for serialized OpenMLS MemoryStorage blobs
    mls_memory_storage: Database<Str, heed::types::Bytes>,   // identity -> serialized MemoryStorage
    // Storage separation databases
    public_events: Database<Str, SerdeJson<Event>>,          // Events safe to sync
    private_events: Database<Str, SerdeJson<Event>>,         // Events that must NEVER sync
    sync_metadata: Database<Str, SerdeJson<SyncMetadata>>,   // Track sync status
}

impl LmdbBackend {
    pub fn new<P: AsRef<Path>>(path: P) -> Result<Self> {
        let path = path.as_ref();
        
        // Determine the actual directory to use
        let db_dir = if path.extension().is_some() {
            // If path has an extension (like .db), use parent directory + filename without extension
            let parent = path.parent()
                .ok_or_else(|| UnifiedStoreError::Database("Invalid path: no parent directory".to_string()))?;
            let stem = path.file_stem()
                .ok_or_else(|| UnifiedStoreError::Database("Invalid path: no file stem".to_string()))?;
            parent.join(stem)
        } else {
            // If no extension, use path as-is
            path.to_path_buf()
        };
        
        // Create directory if it doesn't exist
        std::fs::create_dir_all(&db_dir)
            .map_err(|e| UnifiedStoreError::Database(format!("Failed to create directory: {}", e)))?;
        
        let env = unsafe {
            EnvOpenOptions::new()
                .map_size(10 * 1024 * 1024 * 1024) // 10GB
                .max_dbs(10) // Reduced after MLS cleanup
                .open(&db_dir)
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))?
        };
        
        let mut wtxn = env.write_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let events = env.create_database(&mut wtxn, Some("events"))
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        let index_by_kind = env.create_database(&mut wtxn, Some("index_by_kind"))
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        let index_by_author = env.create_database(&mut wtxn, Some("index_by_author"))
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        // Create memory storage database
        let mls_memory_storage = env.create_database(&mut wtxn, Some("mls_memory_storage"))
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        // Create storage separation databases
        let public_events = env.create_database(&mut wtxn, Some("public_events"))
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        let private_events = env.create_database(&mut wtxn, Some("private_events"))
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        let sync_metadata = env.create_database(&mut wtxn, Some("sync_metadata"))
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        wtxn.commit()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        Ok(Self {
            env,
            events,
            index_by_kind,
            _index_by_author: index_by_author,
            mls_memory_storage,
            public_events,
            private_events,
            sync_metadata,
        })
    }
    
    pub fn store_event(&self, event: &Event) -> Result<()> {
        // Delegate to the separated storage method
        self.store_event_separated(event)
    }
    
    /// Store event in appropriate database based on kind
    pub fn store_event_separated(&self, event: &Event) -> Result<()> {
        use crate::event_kinds;
        
        let mut wtxn = self.env.write_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let event_id = event.id.to_string();
        
        // Store in the appropriate database based on event kind
        if event_kinds::is_syncable(event.kind) {
            // Public event - goes to public database
            self.public_events.put(&mut wtxn, &event_id, event)
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            
            debug_log!("Stored public event (kind {}) in public_events database", event.kind);
        } else {
            // Private event - NEVER syncs
            self.private_events.put(&mut wtxn, &event_id, event)
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            
            // Log warning if it contains keys
            if event_kinds::contains_private_keys(event.kind) {
                debug_log!("⚠️ Stored private key material for kind {} - will NEVER sync, event_id={}", event.kind, event_id);
            } else {
                debug_log!("Stored private event (kind {}) in private_events database, event_id={}", event.kind, event_id);
            }
        }
        
        // Also store in the original events database for backward compatibility
        // This can be removed once migration is complete
        self.events.put(&mut wtxn, &event_id, event)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        // NOTE: Index updates removed due to key format conflicts
        // The new query system doesn't rely on these indexes
        
        wtxn.commit()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        Ok(())
    }
    
    /// Get only public events for sync
    pub fn get_syncable_events(&self, filter: &Filter) -> Result<Vec<Event>> {
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let mut events = Vec::new();
        
        // Only query public_events database
        let iter = self.public_events.iter(&rtxn)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            
        for result in iter {
            let (_, event) = result
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            if filter.match_event(&event) {
                events.push(event);
            }
        }
        
        Ok(events)
    }
    
    /// Get all events from all databases (for stats/debugging)
    pub fn get_all_events(&self) -> Result<Vec<Event>> {
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let mut all_events = Vec::new();
        let mut seen_ids = std::collections::HashSet::new();
        
        // Get events from all databases with deduplication
        let databases = vec![
            &self.public_events,
            &self.private_events,
            &self.events, // Legacy
        ];
        
        for db in databases {
            let iter = db.iter(&rtxn)
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            
            for result in iter {
                let (_, event) = result
                    .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
                
                // Skip if we've already seen this event ID (deduplication)
                if seen_ids.contains(&event.id) {
                    continue;
                }
                
                seen_ids.insert(event.id.clone());
                all_events.push(event);
            }
        }
        
        Ok(all_events)
    }
    
    /// Update sync metadata for an event
    pub fn update_sync_metadata(
        &self,
        event_id: &EventId,
        relay_urls: &[String],
        status: SyncStatus,
    ) -> Result<()> {
        let mut wtxn = self.env.write_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let metadata = SyncMetadata {
            event_id: event_id.clone(),
            synced_to: relay_urls.to_vec(),
            last_sync: Timestamp::now(),
            sync_status: status,
        };
        
        self.sync_metadata.put(&mut wtxn, &event_id.to_string(), &metadata)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        wtxn.commit()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        Ok(())
    }
    
    pub fn get_event(&self, id: &str) -> Result<Option<Event>> {
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        // Check all three databases
        if let Some(event) = self.public_events.get(&rtxn, id)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))? {
            return Ok(Some(event));
        }
        
        if let Some(event) = self.private_events.get(&rtxn, id)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))? {
            return Ok(Some(event));
        }
        
        // Check legacy database for backward compatibility
        self.events.get(&rtxn, id)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))
    }
    
    pub fn query_by_kind(&self, kind: Kind, limit: usize) -> Result<Vec<Event>> {
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let mut events = Vec::new();
        
        // Iterate through index in reverse order (newest first)
        let iter = self.index_by_kind
            .rev_range(&rtxn, &((kind, Timestamp::from(0))..=(kind, Timestamp::now())))
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        for result in iter.take(limit) {
            let (_, event_id) = result
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            
            if let Some(event) = self.events.get(&rtxn, event_id)
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))? {
                events.push(event);
            }
        }
        
        Ok(events)
    }
    






    pub fn query_by_filter(&self, filter: &Filter) -> Result<Vec<Event>> {
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let mut matching_events = Vec::new();
        let mut seen_ids = std::collections::HashSet::new();
        
        // Query all three databases: public_events, private_events, and legacy events
        let databases = vec![
            ("public_events", &self.public_events),
            ("private_events", &self.private_events),
            ("events", &self.events), // Legacy database for backward compatibility
        ];
        
        for (db_name, db) in databases {
            let iter = db.iter(&rtxn)
                .map_err(|e| UnifiedStoreError::Database(format!("Error iterating {}: {}", db_name, e)))?;
            
            for result in iter {
                let (_, event) = result
                    .map_err(|e| UnifiedStoreError::Database(format!("Error reading from {}: {}", db_name, e)))?;
                
                // Skip if we've already seen this event ID (deduplication)
                if seen_ids.contains(&event.id) {
                    continue;
                }
                
                if filter.match_event(&event) {
                    seen_ids.insert(event.id.clone());
                    matching_events.push(event);
                }
                
                if let Some(limit) = filter.limit {
                    if matching_events.len() >= limit {
                        break;
                    }
                }
            }
        }
        
        // Sort by timestamp (newest first)
        matching_events.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        
        // Apply limit if needed
        if let Some(limit) = filter.limit {
            matching_events.truncate(limit);
        }
        
        Ok(matching_events)
    }
    
    pub fn delete_event(&self, id: &str) -> Result<()> {
        let mut wtxn = self.env.write_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        // Try to get the event from any database to remove from indexes
        let _event = self.public_events.get(&wtxn, id)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?
            .or_else(|| self.private_events.get(&wtxn, id)
                .map_err(|e| UnifiedStoreError::Database(e.to_string())).ok()?)
            .or_else(|| self.events.get(&wtxn, id)
                .map_err(|e| UnifiedStoreError::Database(e.to_string())).ok()?);
        
        // NOTE: Index cleanup removed due to key format conflicts
        // The new query system doesn't rely on these indexes
        
        // Try to delete from all databases (ignore if not found)
        let _ = self.public_events.delete(&mut wtxn, id);
        let _ = self.private_events.delete(&mut wtxn, id);
        let _ = self.events.delete(&mut wtxn, id);
        
        wtxn.commit()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        Ok(())
    }
    
    
    // Memory storage methods for OpenMLS MemoryStorage persistence
    
    /// Store the entire serialized MemoryStorage blob
    /// This is used to persist all OpenMLS state including HPKE keys
    pub fn store_mls_memory_storage(&self, identity: &str, data: &[u8]) -> Result<()> {
        debug_log!("Storing MLS MemoryStorage for {} - {} bytes", identity, data.len());
        
        let mut wtxn = self.env.write_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        self.mls_memory_storage.put(&mut wtxn, identity, data)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        wtxn.commit()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        Ok(())
    }
    
    /// Load the entire serialized MemoryStorage blob
    pub fn load_mls_memory_storage(&self, identity: &str) -> Result<Option<Vec<u8>>> {
        debug_log!("Loading MLS MemoryStorage for {}", identity);
        
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        self.mls_memory_storage.get(&rtxn, identity)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))
            .map(|opt| opt.map(|bytes| bytes.to_vec()))
    }
    
    /// Delete the serialized MemoryStorage blob
    pub fn delete_mls_memory_storage(&self, identity: &str) -> Result<()> {
        debug_log!("Deleting MLS MemoryStorage for {}", identity);
        
        let mut wtxn = self.env.write_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        match self.mls_memory_storage.delete(&mut wtxn, identity) {
            Ok(_) => {
                wtxn.commit()
                    .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
                Ok(())
            }
            Err(_) => Ok(()), // Already deleted or other error - treat as success
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;
    
    fn create_test_event(content: &str, kind: Kind, keys: &Keys) -> Event {
        EventBuilder::new(kind, content)
            .sign_with_keys(keys)
            .unwrap()
    }
    
    #[test]
    fn test_lmdb_persistence() {
        let temp_dir = TempDir::new().unwrap();
        let backend = LmdbBackend::new(temp_dir.path()).unwrap();
        let keys = Keys::generate();
        
        // Write event
        let event = create_test_event("test", Kind::TextNote, &keys);
        let event_id = event.id.to_string();
        backend.store_event(&event).unwrap();
        
        // Read back
        let retrieved = backend.get_event(&event_id).unwrap();
        assert_eq!(retrieved, Some(event));
    }
    
    #[test]
    fn test_lmdb_deduplication() {
        let temp_dir = TempDir::new().unwrap();
        let backend = LmdbBackend::new(temp_dir.path()).unwrap();
        let keys = Keys::generate();
        
        // Store same event twice
        let event = create_test_event("duplicate test", Kind::TextNote, &keys);
        backend.store_event(&event).unwrap();
        backend.store_event(&event).unwrap();
        
        // Should only have one
        let events = backend.get_all_events().unwrap();
        assert_eq!(events.len(), 1);
    }
    
    #[test]
    fn test_lmdb_indexing() {
        let temp_dir = TempDir::new().unwrap();
        let backend = LmdbBackend::new(temp_dir.path()).unwrap();
        let keys = Keys::generate();
        
        // Store multiple events of different kinds using new separated storage
        for i in 0..10 {
            let event = create_test_event(&format!("text_{}", i), Kind::TextNote, &keys);
            backend.store_event_separated(&event).unwrap();
        }
        
        for i in 0..5 {
            let event = create_test_event(&format!("key_package_{}", i), Kind::MlsKeyPackage, &keys);
            backend.store_event_separated(&event).unwrap();
        }
        
        // Query using the new filter API which searches all databases
        let text_filter = Filter::new().kind(Kind::TextNote).limit(20);
        let text_events = backend.query_by_filter(&text_filter).unwrap();
        assert_eq!(text_events.len(), 10);
        
        let key_package_filter = Filter::new().kind(Kind::MlsKeyPackage).limit(20);
        let key_package_events = backend.query_by_filter(&key_package_filter).unwrap();
        assert_eq!(key_package_events.len(), 5);
    }
    
    #[test]
    fn test_lmdb_filter_query() {
        let temp_dir = TempDir::new().unwrap();
        let backend = LmdbBackend::new(temp_dir.path()).unwrap();
        let keys = Keys::generate();
        
        // Store events
        for i in 0..5 {
            let event = create_test_event(&format!("event_{}", i), Kind::TextNote, &keys);
            backend.store_event(&event).unwrap();
        }
        
        // Query with filter
        let filter = Filter::new()
            .kind(Kind::TextNote)
            .limit(3);
        
        let events = backend.query_by_filter(&filter).unwrap();
        assert_eq!(events.len(), 3);
    }
    
    #[test]
    fn test_lmdb_deletion() {
        let temp_dir = TempDir::new().unwrap();
        let backend = LmdbBackend::new(temp_dir.path()).unwrap();
        let keys = Keys::generate();
        
        // Store and delete
        let event = create_test_event("to be deleted", Kind::TextNote, &keys);
        let event_id = event.id.to_string();
        
        backend.store_event(&event).unwrap();
        assert!(backend.get_event(&event_id).unwrap().is_some());
        
        backend.delete_event(&event_id).unwrap();
        assert!(backend.get_event(&event_id).unwrap().is_none());
    }
    
    #[test]
    fn test_mls_storage_roundtrip() {
        let temp_dir = TempDir::new().unwrap();
        let backend = LmdbBackend::new(temp_dir.path()).unwrap();
        
        let key = b"test_mls_key";
        let value = b"test_mls_value".to_vec();
        
        // Store
        backend.store_mls_data(key, &value).unwrap();
        
        // Load
        let loaded = backend.get_mls_data(key).unwrap();
        assert_eq!(loaded, Some(value));
        
        // Delete
        backend.delete_mls_data(key).unwrap();
        
        // Verify deleted
        let deleted = backend.get_mls_data(key).unwrap();
        assert_eq!(deleted, None);
    }
    
    #[test]
    fn test_mls_storage_persistence() {
        let temp_dir = TempDir::new().unwrap();
        let path = temp_dir.path();
        
        // Store data in first instance
        {
            let backend = LmdbBackend::new(path).unwrap();
            backend.store_mls_data(b"persist_key", b"persist_value").unwrap();
        }
        
        // Load data in second instance
        {
            let backend = LmdbBackend::new(path).unwrap();
            let loaded = backend.get_mls_data(b"persist_key").unwrap();
            assert_eq!(loaded, Some(b"persist_value".to_vec()));
        }
    }
    
    #[test]
    fn test_mls_storage_concurrent_access() {
        let temp_dir = TempDir::new().unwrap();
        let backend = LmdbBackend::new(temp_dir.path()).unwrap();
        
        // Store multiple keys
        for i in 0..10 {
            let key = format!("key_{}", i);
            let value = format!("value_{}", i);
            backend.store_mls_data(key.as_bytes(), value.as_bytes()).unwrap();
        }
        
        // Verify all keys exist
        for i in 0..10 {
            let key = format!("key_{}", i);
            let expected_value = format!("value_{}", i);
            let loaded = backend.get_mls_data(key.as_bytes()).unwrap();
            assert_eq!(loaded, Some(expected_value.into_bytes()));
        }
    }
}