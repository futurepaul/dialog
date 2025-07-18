//! MLS Service - Bridges dialog_mls and UnifiedEventStore
//! 
//! This service handles all MLS operations, managing the stateless
//! dialog_mls library and persisting state through UnifiedEventStore.

use std::sync::Arc;
use nostr::{EventBuilder, EventId, Keys, Kind, PublicKey, Tag, Timestamp};
use crate::{Result, UnifiedEventStore, unified_store::lmdb_backend::LmdbBackend, debug_log};
use openmls_traits::storage::StorageProvider;
use dialog_mls::{
    LmdbDialogMls, NostrGroupConfigData, KeyPackageResult,
    GroupCreationResult, UpdateGroupResult, DecryptionResult, JoinGroupResult
};

/// MLS Service that bridges dialog_mls and storage
pub struct MlsService {
    mls: LmdbDialogMls<LmdbBackend>,
    store: Arc<UnifiedEventStore>,
    keys: Keys,
}

impl std::fmt::Debug for MlsService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MlsService")
            .field("store", &self.store)
            .field("keys", &self.keys)
            .finish()
    }
}

impl MlsService {
    /// Get a reference to the store
    pub fn store(&self) -> &Arc<UnifiedEventStore> {
        &self.store
    }

    /// Get access to the underlying MLS provider (for testing)
    #[cfg(test)]
    pub fn provider(&self) -> &dialog_mls::LmdbDialogMlsProvider<LmdbBackend> {
        self.mls.provider()
    }
    
    /// Create a new MLS service (without restoration - use new_with_restoration for full init)
    pub fn new(store: Arc<UnifiedEventStore>, keys: Keys) -> Self {
        let backend = store.backend();
        Self {
            mls: LmdbDialogMls::new_with_lmdb(backend),
            store,
            keys,
        }
    }
    
    /// Create a new MLS service with full state restoration
    pub async fn new_with_restoration(store: Arc<UnifiedEventStore>, keys: Keys) -> Result<Self> {
        let backend = store.backend();
        let service = Self {
            mls: LmdbDialogMls::new_with_lmdb(backend),
            store,
            keys,
        };
        
        // Initialize with state restoration
        crate::mls_service_init::initialize_mls_with_restoration(
            &service.mls,
            &service.store,
            &service.keys
        ).await?;
        
        Ok(service)
    }
    
    /// Generate a key package for the current user
    pub async fn generate_key_package(&self) -> Result<KeyPackageResult> {
        debug_log!("MlsService: Starting key package generation for user {}", self.keys.public_key());
        
        // Generate a new key package using dialog_mls
        let kp_result = self.mls.generate_key_package(&self.keys.public_key())?;
        
        // Store with 30 day expiry
        let expiry = Timestamp::now() + 86400 * 30;
        
        // Store the basic key package event (for relay publishing)
        self.store.store_key_package(&kp_result.serialized_key_package, expiry).await?;
        
        // IMPORTANT: Also store the complete bundle with all cryptographic material
        // This ensures we can restore the key package across sessions
        use crate::mls_events_extended::store_complete_key_package;
        
        // Parse the key package to get its hash reference
        use openmls::prelude::*;
        use openmls::prelude::tls_codec::Deserialize;
        let key_package_in = KeyPackageIn::tls_deserialize(&mut kp_result.serialized_key_package.as_slice())
            .map_err(|e| crate::DialogError::General(format!("Failed to parse key package: {:?}", e)))?;
        let key_package = key_package_in.validate(self.mls.provider().crypto(), ProtocolVersion::default())
            .map_err(|e| crate::DialogError::General(format!("Failed to validate key package: {:?}", e)))?;
        let hash_ref = key_package.hash_ref(self.mls.provider().crypto())
            .map_err(|e| crate::DialogError::General(format!("Failed to get hash ref: {:?}", e)))?;
        
        debug_log!("Key package hash ref: {}", hex::encode(hash_ref.as_slice()));
        
        // Debug: Check if key package is immediately accessible in OpenMLS storage
        // Use the hash reference from the parsed key package
        match self.mls.provider().storage().key_package::<_, openmls::prelude::KeyPackageBundle>(&hash_ref) {
            Ok(Some(_)) => debug_log!("✓ Key package IS accessible in OpenMLS storage immediately after generation"),
            Ok(None) => debug_log!("✗ Key package NOT found in OpenMLS storage after generation! This is the bug!"),
            Err(e) => debug_log!("✗ Error checking key package in storage: {:?}", e),
        }
        
        // Store the complete bundle
        store_complete_key_package(
            &self.store,
            &kp_result.serialized_key_package,
            hash_ref.as_slice(),
            &kp_result.signature_keypair,
            expiry
        ).await?;
        
        debug_log!("Stored complete key package bundle with hash ref: {}", hex::encode(hash_ref.as_slice()));
        
        Ok(kp_result)
    }
    
    /// Check if a group exists in storage
    async fn ensure_group_exists(&self, group_id: &[u8]) -> Result<()> {
        // With LMDB storage, groups persist automatically
        if self.mls.has_group_in_storage(group_id) {
            return Ok(());
        }
        
        Err(crate::DialogError::UnifiedStore(crate::unified_store::UnifiedStoreError::Database(format!(
            "Group {} not found in storage",
            hex::encode(group_id)
        ))))
    }

    /// Create a new MLS group
    pub async fn create_group(&self, config: NostrGroupConfigData) -> Result<GroupCreationResult> {
        // 1. Generate creator's key package
        let kp_result = self.generate_key_package().await?;
        
        // 2. Call dialog_mls to create group
        let result = self.mls.create_group(
            &self.keys.public_key(),
            &kp_result.signature_keypair,
            &config
        )?;
        
        // 3. Store group state in LMDB
        self.store.store_mls_group_state(&result.group_state).await?;
        
        // 4. Store group metadata for recreation
        self.store.store_group_metadata(
            &result.group_state.group_id,
            &config,
            &self.keys.public_key(),
        ).await?;
        
        // 5. Create and store group info event
        let group_info_event = self.sign_event(result.group_info_event).await?;
        self.store.store_event(group_info_event).await?;
        
        // 6. Return the result (without the consumed group_info_event)
        Ok(GroupCreationResult {
            group_state: result.group_state,
            welcome_messages: result.welcome_messages,
            group_info_event: nostr::UnsignedEvent {
                id: None,
                pubkey: self.keys.public_key(),
                created_at: nostr::Timestamp::now(),
                kind: nostr::Kind::Custom(104),
                tags: nostr::Tags::new(),
                content: String::new(),
            }
        })
    }
    
    /// Add members to a group
    pub async fn add_members(
        &self,
        group_id: &[u8],
        members: Vec<(PublicKey, Vec<u8>)> // (pubkey, serialized_key_package)
    ) -> Result<UpdateGroupResult> {
        // Load current group state from storage
        let group_state = self.store.get_mls_group_state(group_id).await?;
        
        // Get the signer key pair for this user - we'll need to store this or generate it
        let kp_result = self.generate_key_package().await?;
        
        // Add members using dialog_mls
        let result = self.mls.add_members(
            &group_state,
            &kp_result.signature_keypair,
            members
        )?;
        
        // Store updated state
        self.store.store_mls_group_state(&result.new_state).await?;
        
        Ok(result)
    }
    
    /// Send a message to a group
    pub async fn send_message(&self, group_id: &[u8], content: &str) -> Result<EventId> {
        // Ensure group exists in storage
        self.ensure_group_exists(group_id).await?;
        
        // Get signer key pair for this user
        let kp_result = self.generate_key_package().await?;
        
        // Encrypt message using dialog_mls (now works because group is in memory)
        let result = self.mls.encrypt_message(
            group_id,  // Pass group_id directly since group is now in memory
            &kp_result.signature_keypair,
            content.as_bytes()
        )?;
        
        // Create NIP-17 private message event
        let encrypted_event = self.create_nip17_event(
            &result.mls_ciphertext,
            group_id,
            result.epoch
        ).await?;
        
        // Store event
        self.store.store_event(encrypted_event.clone()).await?;
        
        Ok(encrypted_event.id)
    }
    
    /// Decrypt a received message
    pub async fn decrypt_message(
        &self,
        group_id: &[u8],
        ciphertext: &[u8]
    ) -> Result<DecryptionResult> {
        // Load current group state
        let group_state = self.store.get_mls_group_state(group_id).await?;
        
        // Decrypt message using dialog_mls
        let result = self.mls.decrypt_message(
            &group_state.serialized_group,
            ciphertext
        )?;
        
        // Update state if it changed
        if let Some(new_state) = &result.updated_state {
            self.store.store_mls_group_state(new_state).await?;
        }
        
        Ok(result)
    }
    
    /// Process a welcome message to join a group
    pub async fn process_welcome(
        &self,
        welcome: &[u8],
    ) -> Result<JoinGroupResult> {
        // Process the welcome using dialog_mls
        // The welcome message contains a reference to a specific key package
        // that was previously generated and stored in the OpenMLS provider.
        debug_log!("Processing welcome message ({} bytes)", welcome.len());
        
        // Before processing, ensure our key packages are available
        // This is critical for CLI usage where each command creates a new process
        let bundles = crate::mls_events_extended::load_user_key_packages(&self.store).await?;
        debug_log!("Found {} key package bundles for user before processing welcome", bundles.len());
        
        // Log available hash refs for debugging
        for bundle in &bundles {
            debug_log!("  Available key package: hash={}", hex::encode(&bundle.hash_ref));
            
            // Check if this key package is accessible in OpenMLS storage
            // First need to parse and get the hash reference from the key package
            use openmls::prelude::*;
            use openmls::prelude::tls_codec::Deserialize;
            
            if let Ok(key_package_in) = KeyPackageIn::tls_deserialize(&mut bundle.key_package.as_slice()) {
                if let Ok(key_package) = key_package_in.validate(self.mls.provider().crypto(), ProtocolVersion::default()) {
                    if let Ok(hash_ref) = key_package.hash_ref(self.mls.provider().crypto()) {
                        match self.mls.provider().storage().key_package::<_, openmls::prelude::KeyPackageBundle>(&hash_ref) {
                            Ok(Some(_)) => debug_log!("    ✓ Key package IS accessible in OpenMLS storage"),
                            Ok(None) => {
                                debug_log!("    ✗ Key package NOT found in OpenMLS storage!");
                            },
                            Err(e) => debug_log!("    ✗ Error checking key package: {:?}", e),
                        }
                    }
                }
            }
        }
        
        let result = match self.mls.process_welcome(welcome) {
            Ok(result) => result,
            Err(e) => {
                debug_log!("Failed to process welcome: {:?}", e);
                // Check if it's a key package error and provide more context
                if let dialog_mls::Error::GenericStorageError(ref msg) = e {
                    if msg.contains("NoMatchingKeyPackage") {
                        debug_log!("NoMatchingKeyPackage error - this usually means:");
                        debug_log!("  1. The key package was not found in OpenMLS storage");
                        debug_log!("  2. The key package hash reference doesn't match");
                        debug_log!("  3. The key package has expired");
                        
                        // Try to parse the welcome to see what key package it's looking for
                        use openmls::prelude::*;
                        use openmls::prelude::tls_codec::Deserialize;
                        if let Ok(_welcome_msg) = MlsMessageIn::tls_deserialize(&mut welcome.as_ref()) {
                            debug_log!("Welcome message parsed successfully, checking details...");
                            // The actual key package reference is encrypted, but we can log basic info
                        }
                    }
                }
                return Err(e.into());
            }
        };
        
        // Store the new group state
        self.store.store_mls_group_state(&result.group_state).await?;
        
        Ok(result)
    }
    
    /// Get the group metadata
    pub async fn get_group_metadata(&self, group_id: &[u8]) -> Result<dialog_mls::extension::NostrGroupDataExtension> {
        // Ensure group exists in storage
        self.ensure_group_exists(group_id).await?;
        
        // Now we can get metadata from the in-memory group
        self.mls.get_group_metadata(group_id).map_err(Into::into)
    }
    
    /// Get the group members
    pub async fn get_group_members(&self, group_id: &[u8]) -> Result<Vec<(PublicKey, openmls::prelude::LeafNodeIndex)>> {
        // Ensure group exists in storage
        self.ensure_group_exists(group_id).await?;
        
        // Now we can get members from the in-memory group
        self.mls.get_group_members(group_id).map_err(Into::into)
    }
    
    /// List all MLS groups from persistent storage
    pub async fn list_groups(&self) -> Result<Vec<Vec<u8>>> {
        // Get groups from LMDB, not from MemoryStorage
        // This ensures we see groups across CLI sessions
        self.store.list_mls_groups().await.map_err(Into::into)
    }
    
    /// Create a NIP-17 private message event
    async fn create_nip17_event(
        &self,
        ciphertext: &[u8],
        group_id: &[u8],
        epoch: u64
    ) -> Result<nostr::Event> {
        use nostr::base64::Engine;
        let content = nostr::base64::engine::general_purpose::STANDARD.encode(ciphertext);
        let group_id_hex = hex::encode(group_id);
        
        let event = EventBuilder::new(
            Kind::PrivateDirectMessage,
            content,
        )
        .tags([
            Tag::custom(nostr::TagKind::Custom("h".into()), vec![group_id_hex]),
            Tag::custom(nostr::TagKind::Custom("mls_epoch".into()), vec![epoch.to_string()]),
        ])
        .sign_with_keys(&self.keys)?;
        
        Ok(event)
    }
    
    /// Sign an unsigned event
    async fn sign_event(&self, unsigned: nostr::UnsignedEvent) -> Result<nostr::Event> {
        let event = EventBuilder::new(unsigned.kind, unsigned.content)
            .tags(unsigned.tags)
            .sign_with_keys(&self.keys)?;
        Ok(event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;
    use crate::UnifiedEventStore;
    
    async fn create_test_service() -> (MlsService, Arc<UnifiedEventStore>, TempDir) {
        let temp_dir = TempDir::new().unwrap();
        let keys = Keys::generate();
        let store = Arc::new(UnifiedEventStore::new(temp_dir.path(), keys.clone()).unwrap());
        let service = MlsService::new(store.clone(), keys);
        (service, store, temp_dir)
    }
    
    #[tokio::test]
    async fn test_mls_group_persistence() {
        let temp_dir = TempDir::new().unwrap();
        let path = temp_dir.path();
        let keys = Keys::generate();
        
        // Create a group in first instance
        let group_id = {
            let store = Arc::new(UnifiedEventStore::new(path, keys.clone()).unwrap());
            let service = MlsService::new(store.clone(), keys.clone());
            
            let config = NostrGroupConfigData {
                name: "Test Group".to_string(),
                description: "Test Description".to_string(),
                admins: vec![keys.public_key()],
                relays: vec![],
                image_url: None,
                image_key: None,
            };
            
            let result = service.create_group(config).await.unwrap();
            result.group_state.group_id.clone()
        };
        
        // Verify group exists in second instance
        {
            let store = Arc::new(UnifiedEventStore::new(path, keys.clone()).unwrap());
            let service = MlsService::new(store.clone(), keys.clone());
            
            // Check if group exists
            assert!(service.mls.has_group_in_storage(&group_id));
            
            // List groups should include our group
            let groups = service.list_groups().await.unwrap();
            assert!(groups.iter().any(|g| g == &group_id));
        }
    }
    
    #[tokio::test]
    async fn test_mls_message_after_restart() {
        let temp_dir = TempDir::new().unwrap();
        let path = temp_dir.path();
        let keys = Keys::generate();
        
        // Create a group and send a message
        let group_id = {
            let store = Arc::new(UnifiedEventStore::new(path, keys.clone()).unwrap());
            let service = MlsService::new(store.clone(), keys.clone());
            
            let config = NostrGroupConfigData {
                name: "Message Test Group".to_string(),
                description: "Test Description".to_string(),
                admins: vec![keys.public_key()],
                relays: vec![],
                image_url: None,
                image_key: None,
            };
            
            let result = service.create_group(config).await.unwrap();
            let group_id = result.group_state.group_id.clone();
            
            // Send a message
            service.send_message(&group_id, "Test message").await.unwrap();
            
            group_id
        };
        
        // Send another message after restart
        {
            let store = Arc::new(UnifiedEventStore::new(path, keys.clone()).unwrap());
            let service = MlsService::new(store.clone(), keys.clone());
            
            // Should be able to send message to persisted group
            service.send_message(&group_id, "Message after restart").await.unwrap();
        }
    }
    
    #[tokio::test]
    async fn test_key_package_generation() {
        let (service, _store, _temp_dir) = create_test_service().await;
        
        let kp_result = service.generate_key_package().await.unwrap();
        
        assert!(!kp_result.serialized_key_package.is_empty());
    }
    
    #[tokio::test]
    async fn test_group_creation() {
        let (service, _store, _temp_dir) = create_test_service().await;
        
        let config = NostrGroupConfigData {
            name: "Test Group".to_string(),
            description: "A test group".to_string(),
            admins: vec![service.keys.public_key()],
            relays: vec![],
            image_url: None,
            image_key: None,
        };
        
        let result = service.create_group(config).await.unwrap();
        
        assert!(!result.group_state.group_id.is_empty());
        assert!(!result.group_state.serialized_group.is_empty());
    }
}