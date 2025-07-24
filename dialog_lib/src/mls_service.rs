//! MLS Service - Bridges dialog_mls and UnifiedEventStore
//! 
//! This service handles all MLS operations, managing the stateless
//! dialog_mls library and persisting state through UnifiedEventStore.

use std::sync::Arc;
use async_trait::async_trait;
use nostr::{EventBuilder, EventId, Keys, Kind, PublicKey, Tag, Timestamp};
use crate::{Result, UnifiedEventStore, debug_log, MlsServiceBackend};
use dialog_mls::{
    MemoryDialogMls, NostrGroupConfigData, KeyPackageResult,
    GroupCreationResult, UpdateGroupResult, DecryptionResult, JoinGroupResult,
    MlsGroupState, extension::NostrGroupDataExtension
};
use openmls::prelude::LeafNodeIndex;

/// MLS Service that bridges dialog_mls and storage
pub struct MlsService {
    mls: MemoryDialogMls,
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
    
    /// Get instance ID for debugging
    pub fn instance_id(&self) -> String {
        format!("MemoryMlsService@{:p}", self)
    }

    /// Get access to the underlying MLS provider (for testing)
    #[cfg(test)]
    pub fn provider(&self) -> &dialog_mls::MemoryDialogMlsProvider {
        self.mls.provider()
    }
    
    /// Create a new MLS service (without restoration - use new_with_restoration for full init)
    pub fn new(store: Arc<UnifiedEventStore>, keys: Keys) -> Self {
        // Always create fresh MemoryDialogMls - restoration happens in new_with_restoration
        let service = Self {
            mls: MemoryDialogMls::new(),
            store,
            keys,
        };
        debug_log!("🔵 Created new MLS service instance: {}", service.instance_id());
        service
    }
    
    /// Create a new MLS service with full state restoration
    pub async fn new_with_restoration(store: Arc<UnifiedEventStore>, keys: Keys) -> Result<Self> {
        let mut mls = MemoryDialogMls::new();
        
        // Try to restore the serialized MemoryStorage from LMDB
        let identity = keys.public_key().to_string();
        if let Some(stored_data) = store.backend().load_mls_memory_storage(&identity)? {
            debug_log!("Restoring MemoryStorage for {} - {} bytes", identity, stored_data.len());
            mls.provider_mut().restore_storage(&stored_data)?;
        } else {
            debug_log!("No stored MemoryStorage found for {}, starting fresh", identity);
        }
        
        let service = Self {
            mls,
            store: store.clone(),
            keys,
        };
        
        // Initialize with state restoration (this loads groups from nostr events)
        crate::mls_service_init::initialize_mls_with_restoration(
            &service.mls,
            &service.store,
            &service.keys
        ).await?;
        
        // Save the current state after restoration
        service.persist_memory_storage().await?;
        
        Ok(service)
    }
    
    /// Persist the current MemoryStorage to LMDB
    async fn persist_memory_storage(&self) -> Result<()> {
        let identity = self.keys.public_key().to_string();
        let serialized = self.mls.provider().serialize_storage()?;
        debug_log!("Persisting MemoryStorage for {} - {} bytes", identity, serialized.len());
        self.store.backend().store_mls_memory_storage(&identity, &serialized)?;
        Ok(())
    }
    
    /// Generate a key package for the current user
    pub async fn generate_key_package(&self) -> Result<KeyPackageResult> {
        debug_log!("MlsService: Starting key package generation for user {}", self.keys.public_key());
        
        // Generate a new key package using dialog_mls
        let kp_result = self.mls.generate_key_package(&self.keys.public_key())?;
        
        // Store with 30 day expiry
        let expiry = Timestamp::now() + 86400 * 30;
        
        // Store the key package event for relay publishing
        use crate::mls_events::MlsKeyPackageEvent;
        let event_data = MlsKeyPackageEvent {
            key_package: kp_result.serialized_key_package.clone(),
            expiry,
            credential_type: "basic".to_string(),
        };
        let event = event_data.to_event(&self.keys)?;
        self.store.store_event(event).await?;
        
        debug_log!("Stored key package event for relay publishing");
        debug_log!("Key packages are now persisted automatically in MemoryStorage");
        
        // Persist MemoryStorage after generating key package
        self.persist_memory_storage().await?;
        
        Ok(kp_result)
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
        
        // 3. Create and store group info event
        let group_info_event = self.sign_event(result.group_info_event).await?;
        self.store.store_event(group_info_event).await?;
        
        // 4. Persist MemoryStorage after creating group
        self.persist_memory_storage().await?;
        
        // 5. Cache the group state so list_groups can find it
        self.store.cache_mls_state(
            &result.group_state.group_id,
            crate::unified_store::MlsStateType::GroupStateCache,
            result.group_state.serialized_group.clone()
        ).await?;
        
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
        // Load group from OpenMLS storage and export its state
        use openmls::prelude::*;
        let group_id_obj = GroupId::from_slice(group_id);
        let group = MlsGroup::load(self.mls.provider().storage(), &group_id_obj)
            .map_err(|e| crate::DialogError::General(format!("Failed to load group: {:?}", e)))?
            .ok_or_else(|| crate::DialogError::General("Group not found in storage".to_string()))?;
        let group_state = self.mls.export_group_state(&group)?;
        
        // Add members using dialog_mls (uses the stored signature keypair from group state)
        let result = self.mls.add_members(
            &group_state,
            members
        )?;
        
        // Persist MemoryStorage after adding members
        self.persist_memory_storage().await?;
        
        Ok(result)
    }
    
    /// Load a group by ID from storage
    pub async fn load_group(&self, group_id: &[u8]) -> Result<Option<dialog_mls::MlsGroupState>> {
        use openmls::prelude::*;
        
        // Try to load the group from OpenMLS storage
        let group_id_obj = GroupId::from_slice(group_id);
        if let Some(group) = MlsGroup::load(self.mls.provider().storage(), &group_id_obj)
            .map_err(|e| crate::DialogError::General(format!("Failed to load group: {:?}", e)))? 
        {
            // Export the group state using the dialog_mls method
            let group_state = self.mls.export_group_state(&group)?;
            Ok(Some(group_state))
        } else {
            Ok(None)
        }
    }
    
    /// Send a message to a group
    pub async fn send_message_impl(&self, group_id: &[u8], content: &str) -> Result<EventId> {
        // Load the group state to get the stored signature keypair metadata
        let group_state = self.load_group(group_id).await?
            .ok_or_else(|| crate::DialogError::General("Group not found".to_string()))?;
        
        // Retrieve the stored signature keypair using OpenMLS storage
        use openmls::prelude::*;
        use openmls_basic_credential::SignatureKeyPair;
        let signature_scheme = SignatureScheme::try_from(group_state.our_signature_scheme)
            .map_err(|e| crate::DialogError::General(format!("Invalid signature scheme: {:?}", e)))?;
        
        let signature_keypair = SignatureKeyPair::read(
            self.mls.provider().storage(),
            &group_state.our_signature_public_key,
            signature_scheme
        ).ok_or_else(|| crate::DialogError::General("Failed to load signature keypair from storage".to_string()))?;
        
        // Encrypt message using dialog_mls with the correct signature keypair
        let result = self.mls.encrypt_message(
            group_id,  // Pass group_id directly since group is now in memory
            &signature_keypair,  // Use the group's signature keypair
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
        
        // Persist MemoryStorage after sending message
        self.persist_memory_storage().await?;
        
        Ok(encrypted_event.id)
    }
    
    /// Decrypt a received message
    pub async fn decrypt_message(
        &self,
        group_id: &[u8],
        ciphertext: &[u8]
    ) -> Result<DecryptionResult> {
        // Decrypt message using dialog_mls
        let result = self.mls.decrypt_message(
            group_id,
            ciphertext
        )?;
        
        // State updates are automatically persisted in MemoryStorage
        
        // Persist MemoryStorage after decrypting message
        self.persist_memory_storage().await?;
        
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
        debug_log!("🎁 MLSSERVICE: process_welcome called - {} bytes", welcome.len());
        
        // Log current storage state
        let identity = self.keys.public_key().to_string();
        debug_log!("👤 MLSSERVICE: Processing for identity: {}", identity);
        debug_log!("🧠 MLSSERVICE: Using restored MemoryStorage with key packages");
        
        let result = match self.mls.process_welcome(welcome) {
            Ok(result) => {
                debug_log!("✅ MLSSERVICE: Welcome processed successfully");
                debug_log!("📊 MLSSERVICE: Joined group: {}", hex::encode(&result.group_state.group_id));
                result
            },
            Err(e) => {
                debug_log!("❌ MLSSERVICE: Welcome processing failed: {:?}", e);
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
                        if let Ok(_welcome_msg) = MlsMessageIn::tls_deserialize::<&[u8]>(&mut welcome.as_ref()) {
                            debug_log!("Welcome message parsed successfully, checking details...");
                            // The actual key package reference is encrypted, but we can log basic info
                        }
                    }
                }
                return Err(e.into());
            }
        };
        
        // Persist MemoryStorage after processing welcome
        self.persist_memory_storage().await?;
        
        // Cache the group state so list_groups can find it (same as create_group does)
        self.store.cache_mls_state(
            &result.group_state.group_id,
            crate::unified_store::MlsStateType::GroupStateCache,
            result.group_state.serialized_group.clone()
        ).await?;
        
        debug_log!("✅ MLSSERVICE: Group cached after processing welcome");
        
        Ok(result)
    }
    
    /// Get the group metadata
    pub async fn get_group_metadata(&self, group_id: &[u8]) -> Result<dialog_mls::extension::NostrGroupDataExtension> {
        // Get metadata directly from the group
        self.mls.get_group_metadata(group_id).map_err(Into::into)
    }
    
    /// Get the group members
    pub async fn get_group_members(&self, group_id: &[u8]) -> Result<Vec<(PublicKey, openmls::prelude::LeafNodeIndex)>> {
        // Get members directly from the group
        self.mls.get_group_members(group_id).map_err(Into::into)
    }
    
    /// List all MLS groups from persistent storage
    pub async fn list_groups(&self) -> Result<Vec<Vec<u8>>> {
        // Get groups from LMDB, not from MemoryStorage
        // This ensures we see groups across CLI sessions
        self.store.get_all_groups().await.map_err(Into::into)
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
        
        debug_log!("Creating NIP-17 event:");
        debug_log!("  Kind: PrivateDirectMessage ({})", Kind::PrivateDirectMessage.as_u16());
        debug_log!("  Group ID (hex): {}", group_id_hex);
        debug_log!("  Epoch: {}", epoch);
        debug_log!("  Content length: {} bytes", content.len());
        
        let event = EventBuilder::new(
            Kind::PrivateDirectMessage,
            content,
        )
        .tags([
            Tag::custom(nostr::TagKind::Custom("h".into()), vec![group_id_hex.clone()]),
            Tag::custom(nostr::TagKind::Custom("mls_epoch".into()), vec![epoch.to_string()]),
        ])
        .sign_with_keys(&self.keys)?;
        
        debug_log!("Created event:");
        debug_log!("  Event ID: {}", event.id);
        debug_log!("  Author: {}", event.pubkey);
        debug_log!("  Kind: {}", event.kind);
        debug_log!("  Tags: {:?}", event.tags);
        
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

/// Implementation of MlsServiceBackend trait for MlsService
#[async_trait]
impl MlsServiceBackend for MlsService {
    async fn generate_key_package(&self) -> Result<KeyPackageResult> {
        MlsService::generate_key_package(self).await
    }
    
    async fn create_group(&self, config: NostrGroupConfigData) -> Result<GroupCreationResult> {
        MlsService::create_group(self, config).await
    }
    
    async fn process_welcome(&self, welcome_data: &[u8]) -> Result<JoinGroupResult> {
        MlsService::process_welcome(self, welcome_data).await
    }
    
    async fn send_message(&self, group_id: &[u8], content: &str) -> Result<EventId> {
        self.send_message_impl(group_id, content).await
    }
    
    async fn decrypt_message(&self, group_id: &[u8], ciphertext: &[u8]) -> Result<DecryptionResult> {
        MlsService::decrypt_message(self, group_id, ciphertext).await
    }
    
    async fn add_members(&self, group_id: &[u8], key_packages: Vec<(PublicKey, Vec<u8>)>) -> Result<UpdateGroupResult> {
        MlsService::add_members(self, group_id, key_packages).await
    }
    
    async fn remove_member(&self, group_id: &[u8], member: &PublicKey) -> Result<UpdateGroupResult> {
        MlsService::remove_member(self, group_id, member).await
    }
    
    async fn update_group(&self, group_id: &[u8], config: NostrGroupConfigData) -> Result<UpdateGroupResult> {
        MlsService::update_group(self, group_id, config).await
    }
    
    async fn leave_group(&self, group_id: &[u8]) -> Result<()> {
        MlsService::leave_group(self, group_id).await
    }
    
    async fn get_group_metadata(&self, group_id: &[u8]) -> Result<NostrGroupDataExtension> {
        self.get_group_metadata(group_id).await
    }
    
    async fn get_group_members(&self, group_id: &[u8]) -> Result<Vec<(PublicKey, LeafNodeIndex)>> {
        self.get_group_members(group_id).await
    }
    
    async fn list_groups(&self) -> Result<Vec<Vec<u8>>> {
        self.list_groups().await
    }
    
    async fn load_group(&self, group_id: &[u8]) -> Result<Option<MlsGroupState>> {
        MlsService::load_group(self, group_id).await
    }
    
    async fn process_commit(&self, group_id: &[u8], commit_data: &[u8]) -> Result<()> {
        self.process_commit(group_id, commit_data).await
    }
}