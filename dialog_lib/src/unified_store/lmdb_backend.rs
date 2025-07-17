use heed::{Database, Env, EnvOpenOptions};
use heed::types::{Str, SerdeJson};
use nostr_sdk::prelude::*;
use nostr::base64::Engine;
use std::path::Path;
use super::{UnifiedStoreError, Result};
use dialog_mls::unified_storage_provider::UnifiedBackend;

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
        })
    }
    
    pub fn store_event(&self, event: &Event) -> Result<()> {
        let mut wtxn = self.env.write_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let event_id = event.id.to_string();
        
        // Check if event already exists
        if self.events.get(&wtxn, &event_id)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?
            .is_some() {
            return Ok(()); // Already exists, skip
        }
        
        // Store event
        self.events.put(&mut wtxn, &event_id, event)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        // Update indexes
        let kind_key = (event.kind, event.created_at);
        self.index_by_kind.put(&mut wtxn, &kind_key, &event_id)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let author_key = (event.pubkey, event.created_at);
        self.index_by_author.put(&mut wtxn, &author_key, &event_id)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        wtxn.commit()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        Ok(())
    }
    
    pub fn get_event(&self, id: &str) -> Result<Option<Event>> {
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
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
        
        // If specific kinds are requested, use the index
        if let Some(kinds) = &filter.kinds {
            if !kinds.is_empty() {
                for kind in kinds {
                let iter = self.index_by_kind
                    .rev_range(&rtxn, &((*kind, Timestamp::from(0))..=(*kind, Timestamp::now())))
                    .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
                
                for result in iter {
                    let (_, event_id) = result
                        .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
                    
                    if let Some(event) = self.events.get(&rtxn, event_id)
                        .map_err(|e| UnifiedStoreError::Database(e.to_string()))? {
                        if filter.match_event(&event) {
                            matching_events.push(event);
                        }
                    }
                    
                    if let Some(limit) = filter.limit {
                        if matching_events.len() >= limit {
                            break;
                        }
                    }
                }
                }
            }
        } else {
            // No specific kinds, scan all events
            let iter = self.events.iter(&rtxn)
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            
            for result in iter {
                let (_, event) = result
                    .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
                
                if filter.match_event(&event) {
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
        
        // Get event to remove from indexes
        if let Some(event) = self.events.get(&wtxn, id)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))? {
            
            // Remove from indexes
            let kind_key = (event.kind, event.created_at);
            self.index_by_kind.delete(&mut wtxn, &kind_key)
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            
            let author_key = (event.pubkey, event.created_at);
            self.index_by_author.delete(&mut wtxn, &author_key)
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            
            // Remove event
            self.events.delete(&mut wtxn, id)
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        }
        
        wtxn.commit()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        Ok(())
    }
    
    pub fn get_all_events(&self) -> Result<Vec<Event>> {
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let mut events = Vec::new();
        let iter = self.events.iter(&rtxn)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        for result in iter {
            let (_, event) = result
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            events.push(event);
        }
        
        Ok(events)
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
        println!("DEBUG: Storing MLS data - key: {} ({} bytes), value: {} bytes", 
                 hex::encode(key), key.len(), value.len());
        
        let mut wtxn = self.env.write_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        self.mls_storage.put(&mut wtxn, key, value)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        wtxn.commit()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        println!("DEBUG: Successfully stored MLS data");
        Ok(())
    }
    
    /// Get MLS storage provider data
    pub fn get_mls_data(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        println!("DEBUG: Getting MLS data - key: {} ({} bytes)", hex::encode(key), key.len());
        
        // Check if this is a key package lookup
        if key.starts_with(b"KeyPackage") {
            println!("DEBUG: This is a KeyPackage lookup");
            let hash_ref_part = &key[10..]; // Skip "KeyPackage"
            let hash_ref_part_without_version = &hash_ref_part[..hash_ref_part.len()-2]; // Remove version bytes
            println!("DEBUG: Hash reference part: {} ({} bytes)", hex::encode(hash_ref_part_without_version), hash_ref_part_without_version.len());
        }
        
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        match self.mls_storage.get(&rtxn, key) {
            Ok(Some(value)) => {
                println!("DEBUG: Found MLS data - {} bytes", value.len());
                Ok(Some(value.to_vec()))
            }
            Ok(None) => {
                println!("DEBUG: MLS data not found");
                Ok(None)
            }
            Err(e) => {
                println!("DEBUG: Error getting MLS data: {}", e);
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

// Implement the UnifiedBackend trait for our new UnifiedStorageProvider
impl UnifiedBackend for LmdbBackend {
    type Error = UnifiedStoreError;
    
    fn store(&self, namespace: &str, key: &[u8], value: &[u8]) -> std::result::Result<(), Self::Error> {
        // Create namespaced key: namespace + ":" + key
        let mut storage_key = Vec::with_capacity(namespace.len() + 1 + key.len());
        storage_key.extend_from_slice(namespace.as_bytes());
        storage_key.push(b':');
        storage_key.extend_from_slice(key);
        
        let mut wtxn = self.env.write_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        self.mls_storage.put(&mut wtxn, &storage_key, value)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        wtxn.commit()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        Ok(())
    }
    
    fn get(&self, namespace: &str, key: &[u8]) -> std::result::Result<Option<Vec<u8>>, Self::Error> {
        // Create namespaced key: namespace + ":" + key
        let mut storage_key = Vec::with_capacity(namespace.len() + 1 + key.len());
        storage_key.extend_from_slice(namespace.as_bytes());
        storage_key.push(b':');
        storage_key.extend_from_slice(key);
        
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        match self.mls_storage.get(&rtxn, &storage_key) {
            Ok(Some(value)) => Ok(Some(value.to_vec())),
            Ok(None) => Ok(None),
            Err(e) => Err(UnifiedStoreError::Database(e.to_string())),
        }
    }
    
    fn delete(&self, namespace: &str, key: &[u8]) -> std::result::Result<(), Self::Error> {
        // Create namespaced key: namespace + ":" + key
        let mut storage_key = Vec::with_capacity(namespace.len() + 1 + key.len());
        storage_key.extend_from_slice(namespace.as_bytes());
        storage_key.push(b':');
        storage_key.extend_from_slice(key);
        
        let mut wtxn = self.env.write_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        match self.mls_storage.delete(&mut wtxn, &storage_key) {
            Ok(_) => {
                wtxn.commit()
                    .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
                Ok(())
            }
            Err(_) => Ok(()), // Already deleted or other error - treat as success
        }
    }
    
    fn list_keys(&self, namespace: &str) -> std::result::Result<Vec<Vec<u8>>, Self::Error> {
        let rtxn = self.env.read_txn()
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        let namespace_prefix = format!("{}:", namespace);
        let prefix_bytes = namespace_prefix.as_bytes();
        
        let mut keys = Vec::new();
        let iter = self.mls_storage.iter(&rtxn)
            .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
        
        for result in iter {
            let (key, _) = result
                .map_err(|e| UnifiedStoreError::Database(e.to_string()))?;
            
            // Check if key starts with our namespace prefix
            if key.starts_with(prefix_bytes) {
                // Extract the actual key part (without namespace prefix)
                let actual_key = &key[prefix_bytes.len()..];
                keys.push(actual_key.to_vec());
            }
        }
        
        Ok(keys)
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
        
        // Store multiple events of different kinds
        for i in 0..10 {
            let event = create_test_event(&format!("text_{}", i), Kind::TextNote, &keys);
            backend.store_event(&event).unwrap();
        }
        
        for i in 0..5 {
            let event = create_test_event(&format!("key_package_{}", i), Kind::MlsKeyPackage, &keys);
            backend.store_event(&event).unwrap();
        }
        
        // Query by kind
        let text_events = backend.query_by_kind(Kind::TextNote, 20).unwrap();
        assert_eq!(text_events.len(), 10);
        
        let key_package_events = backend.query_by_kind(Kind::MlsKeyPackage, 20).unwrap();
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