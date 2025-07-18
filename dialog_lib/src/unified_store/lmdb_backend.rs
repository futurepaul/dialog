use heed::{Database, Env, EnvOpenOptions};
use heed::types::{Str, SerdeJson};
use nostr_sdk::prelude::*;
use nostr::base64::Engine;
use std::path::Path;
use std::collections::HashMap;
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
    index_by_author: Database<SerdeJson<(PublicKey, Timestamp)>, Str>,
    // MLS-specific databases
    mls_groups: Database<Str, heed::types::Bytes>,           // group_id -> MlsGroupState
    mls_key_packages: Database<Str, heed::types::Bytes>,     // pubkey -> Vec<KeyPackage>
    mls_welcomes: Database<Str, heed::types::Bytes>,         // welcome_id -> (PublicKey, Welcome)
    mls_epoch_secrets: Database<Str, heed::types::Bytes>,    // (group_id, epoch) -> secret
    mls_storage: Database<heed::types::Bytes, heed::types::Bytes>, // Generic MLS StorageProvider storage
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
                .max_dbs(16) // Increased for MLS databases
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
        
        // Create MLS-specific databases
        let mls_groups = env.create_database(&mut wtxn, Some("mls_groups"))
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        let mls_key_packages = env.create_database(&mut wtxn, Some("mls_key_packages"))
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        let mls_welcomes = env.create_database(&mut wtxn, Some("mls_welcomes"))
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        let mls_epoch_secrets = env.create_database(&mut wtxn, Some("mls_epoch_secrets"))
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        let mls_storage = env.create_database(&mut wtxn, Some("mls_storage"))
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
            index_by_author,
            mls_groups,
            mls_key_packages,
            mls_welcomes,
            mls_epoch_secrets,
            mls_storage,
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
    

    /// Get all MLS groups (for inspection)
    pub fn get_all_mls_groups(&self) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let mut groups = Vec::new();
        let iter = self.mls_groups.iter(&rtxn)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            
        for result in iter {
            let (key, value) = result
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            groups.push((key.as_bytes().to_vec(), value.to_vec()));
        }
        
        Ok(groups)
    }

    /// Get all key packages (for inspection)
    pub fn get_all_key_packages(&self) -> Result<HashMap<String, usize>> {
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let mut packages = HashMap::new();
        let iter = self.mls_key_packages.iter(&rtxn)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            
        for result in iter {
            let (key, value) = result
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            
            // Just count the packages for now
            let count = value.len() / 100; // Rough estimate
            packages.insert(key.to_string(), count);
        }
        
        Ok(packages)
    }

    /// Get all welcomes (for inspection)
    pub fn get_all_welcomes(&self) -> Result<Vec<(String, Vec<u8>)>> {
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let mut welcomes = Vec::new();
        let iter = self.mls_welcomes.iter(&rtxn)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            
        for result in iter {
            let (key, value) = result
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            welcomes.push((key.to_string(), value.to_vec()));
        }
        
        Ok(welcomes)
    }

    /// Get all epoch secrets (for inspection)
    pub fn get_all_epoch_secrets(&self) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let mut secrets = Vec::new();
        let iter = self.mls_epoch_secrets.iter(&rtxn)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            
        for result in iter {
            let (key, value) = result
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            // Key is (group_id, epoch) serialized
            secrets.push((key.as_bytes().to_vec(), value.to_vec()));
        }
        
        Ok(secrets)
    }

    /// Get all OpenMLS storage entries (for inspection)
    pub fn get_all_mls_storage(&self) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let mut entries = Vec::new();
        let iter = self.mls_storage.iter(&rtxn)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            
        for result in iter {
            let (key, value) = result
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            entries.push((key.to_vec(), value.to_vec()));
        }
        
        Ok(entries)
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
        let event = self.public_events.get(&wtxn, id)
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
    
    
    // MLS-specific storage methods
    
    pub fn store_mls_group(&self, group_id: &[u8], group_state: &[u8]) -> Result<()> {
        let mut wtxn = self.env.write_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let group_id_hex = hex::encode(group_id);
        self.mls_groups.put(&mut wtxn, &group_id_hex, group_state)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        wtxn.commit()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        Ok(())
    }
    
    pub fn get_mls_group(&self, group_id: &[u8]) -> Result<Option<Vec<u8>>> {
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let group_id_hex = hex::encode(group_id);
        self.mls_groups.get(&rtxn, &group_id_hex)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))
            .map(|opt| opt.map(|bytes| bytes.to_vec()))
    }
    
    pub fn list_mls_groups(&self) -> Result<Vec<String>> {
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let mut group_ids = Vec::new();
        let iter = self.mls_groups.iter(&rtxn)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        for result in iter {
            let (group_id, _) = result
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            group_ids.push(group_id.to_string());
        }
        
        Ok(group_ids)
    }
    
    pub fn store_key_package(&self, pubkey: &PublicKey, key_package: &[u8]) -> Result<()> {
        let mut wtxn = self.env.write_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let pubkey_hex = pubkey.to_hex();
        self.mls_key_packages.put(&mut wtxn, &pubkey_hex, key_package)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        wtxn.commit()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        Ok(())
    }
    
    pub fn get_key_package(&self, pubkey: &PublicKey) -> Result<Option<Vec<u8>>> {
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let pubkey_hex = pubkey.to_hex();
        self.mls_key_packages.get(&rtxn, &pubkey_hex)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))
            .map(|opt| opt.map(|bytes| bytes.to_vec()))
    }
    
    pub fn store_pending_welcome(&self, welcome_id: &str, from_pubkey: &PublicKey, welcome: &[u8]) -> Result<()> {
        let mut wtxn = self.env.write_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        // Serialize the tuple (PublicKey, Welcome) as JSON
        let data = serde_json::json!({
            "from": from_pubkey.to_hex(),
            "welcome": nostr::base64::engine::general_purpose::STANDARD.encode(welcome)
        });
        let serialized = serde_json::to_vec(&data)?;
        
        self.mls_welcomes.put(&mut wtxn, welcome_id, &serialized)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        wtxn.commit()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        Ok(())
    }
    
    pub fn get_pending_welcomes(&self) -> Result<Vec<(String, PublicKey, Vec<u8>)>> {
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let mut welcomes = Vec::new();
        let iter = self.mls_welcomes.iter(&rtxn)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        for result in iter {
            let (welcome_id, data) = result
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            
            let parsed: serde_json::Value = serde_json::from_slice(data)?;
            let from_hex = parsed["from"].as_str()
                .ok_or_else(|| UnifiedStoreError::Database("Missing 'from' field".to_string()))?;
            let from_pubkey = PublicKey::from_hex(from_hex)
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            let welcome_b64 = parsed["welcome"].as_str()
                .ok_or_else(|| UnifiedStoreError::Database("Missing 'welcome' field".to_string()))?;
            let welcome = nostr::base64::engine::general_purpose::STANDARD.decode(welcome_b64)
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            
            welcomes.push((welcome_id.to_string(), from_pubkey, welcome));
        }
        
        Ok(welcomes)
    }
    
    pub fn store_epoch_secret(&self, group_id: &[u8], epoch: u64, secret: &[u8]) -> Result<()> {
        let mut wtxn = self.env.write_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let key = format!("{}-{}", hex::encode(group_id), epoch);
        self.mls_epoch_secrets.put(&mut wtxn, &key, secret)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        wtxn.commit()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        Ok(())
    }
    
    pub fn get_epoch_secret(&self, group_id: &[u8], epoch: u64) -> Result<Option<Vec<u8>>> {
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let key = format!("{}-{}", hex::encode(group_id), epoch);
        self.mls_epoch_secrets.get(&rtxn, &key)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))
            .map(|opt| opt.map(|bytes| bytes.to_vec()))
    }

    // Generic MLS StorageProvider methods
    
    /// Store MLS storage provider data
    pub fn store_mls_data(&self, key: &[u8], value: &[u8]) -> Result<()> {
        debug_log!("Storing MLS data - key: {} ({} bytes), value: {} bytes", 
                 hex::encode(key), key.len(), value.len());
        
        let mut wtxn = self.env.write_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        self.mls_storage.put(&mut wtxn, key, value)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        wtxn.commit()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        debug_log!("Successfully stored MLS data");
        Ok(())
    }
    
    /// Get MLS storage provider data
    pub fn get_mls_data(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        debug_log!("Getting MLS data - key: {} ({} bytes)", hex::encode(key), key.len());
        
        // Check if this is a key package lookup
        if key.starts_with(b"KeyPackage") {
            debug_log!("This is a KeyPackage lookup");
            let hash_ref_part = &key[10..]; // Skip "KeyPackage"
            let hash_ref_part_without_version = &hash_ref_part[..hash_ref_part.len()-2]; // Remove version bytes
            debug_log!("Hash reference part: {} ({} bytes)", hex::encode(hash_ref_part_without_version), hash_ref_part_without_version.len());
        }
        
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        match self.mls_storage.get(&rtxn, key) {
            Ok(Some(value)) => {
                debug_log!("Found MLS data - {} bytes", value.len());
                Ok(Some(value.to_vec()))
            }
            Ok(None) => {
                debug_log!("MLS data not found");
                Ok(None)
            }
            Err(e) => {
                debug_log!("Error getting MLS data: {}", e);
                Err(UnifiedStoreError::Database(e.to_string()))
            }
        }
    }
    
    /// Delete MLS storage provider data
    pub fn delete_mls_data(&self, key: &[u8]) -> Result<()> {
        let mut wtxn = self.env.write_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        match self.mls_storage.delete(&mut wtxn, key) {
            Ok(_) => {
                wtxn.commit()
                    .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
                Ok(())
            }
            Err(_) => Ok(()), // Already deleted or other error - treat as success
        }
    }
    
    /// Debug utility to list all keys in MLS storage
    pub fn debug_list_mls_keys(&self) -> Result<Vec<(String, usize)>> {
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let mut keys = Vec::new();
        let iter = self.mls_storage.iter(&rtxn)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        for result in iter {
            let (key, value) = result
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            keys.push((hex::encode(key), value.len()));
        }
        
        Ok(keys)
    }
}

// Implement the dialog_mls::LmdbBackend trait
impl dialog_mls::lmdb_storage_provider::LmdbBackend for LmdbBackend {
    type Error = UnifiedStoreError;
    
    fn store_mls_data(&self, key: &[u8], value: &[u8]) -> std::result::Result<(), Self::Error> {
        let mut wtxn = self.env.write_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        self.mls_storage.put(&mut wtxn, key, value)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        wtxn.commit()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        Ok(())
    }
    
    fn get_mls_data(&self, key: &[u8]) -> std::result::Result<Option<Vec<u8>>, Self::Error> {
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        match self.mls_storage.get(&rtxn, key) {
            Ok(Some(value)) => Ok(Some(value.to_vec())),
            Ok(None) => Ok(None),
            Err(e) => Err(UnifiedStoreError::Database(e.to_string())),
        }
    }
    
    fn delete_mls_data(&self, key: &[u8]) -> std::result::Result<(), Self::Error> {
        let mut wtxn = self.env.write_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        match self.mls_storage.delete(&mut wtxn, key) {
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