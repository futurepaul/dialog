//! SQLite MLS Service - Bridges dialog_mls_sql and UnifiedEventStore
//! 
//! This service handles all MLS operations using SQLite for persistent storage
//! instead of serialized MemoryStorage.

use std::sync::{Arc, Mutex};
use std::path::PathBuf;
use nostr::{EventBuilder, EventId, Keys, Kind, PublicKey, Tag, TagKind, Timestamp};
use crate::{Result, UnifiedEventStore, debug_log, DialogError};
use crate::mls::{
    SqliteDialogMls, KeyPackageResult as SqlKeyPackageResult,
    GroupCreationResult as SqlGroupCreationResult, UpdateGroupResult as SqlUpdateGroupResult,
    DecryptionResult as SqlDecryptionResult, JoinGroupResult as SqlJoinGroupResult
};

/// MLS Service that bridges our MLS implementation and storage
pub struct MlsService {
    pub mls: Arc<Mutex<SqliteDialogMls>>,
    pub store: Arc<UnifiedEventStore>,
    pub keys: Keys,
    pub db_path: PathBuf,
}

impl std::fmt::Debug for MlsService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MlsService")
            .field("store", &self.store)
            .field("keys", &self.keys)
            .field("db_path", &self.db_path)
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
        format!("MlsService@{:p}", self)
    }

    /// Get access to the underlying MLS provider (for testing)
    #[cfg(test)]
    pub fn provider(&self) -> crate::mls::SqliteDialogMlsProvider {
        // This method can't return a reference through the mutex, 
        // so we'll need to rethink this for tests
        unimplemented!("Cannot return provider reference through mutex")
    }
    
    /// Create a new SQLite MLS service
    pub async fn new_with_restoration(store: Arc<UnifiedEventStore>, keys: Keys, db_path: PathBuf) -> Result<Self> {
        // Create SQLite-based MLS instance
        let mls = SqliteDialogMls::new(&db_path)
            .map_err(|e| DialogError::MlsError(format!("Failed to create SQLite MLS: {:?}", e)))?;
        
        debug_log!("Created SQLite MLS with database at: {:?}", db_path);
        
        let service = Self {
            mls: Arc::new(Mutex::new(mls)),
            store: store.clone(),
            keys,
            db_path,
        };
        
        // Initialize with state restoration (this loads groups from nostr events)
        crate::mls_service_init::initialize_mls_with_restoration_sqlite(
            &service.mls,
            &service.store,
            &service.keys
        ).await?;
        
        // No need to persist - SQLite automatically persists
        debug_log!("SQLite MLS service initialized successfully");
        
        Ok(service)
    }
    
    /// Generate a key package for the current user
    pub async fn generate_key_package(&self) -> Result<SqlKeyPackageResult> {
        debug_log!("MlsService: Starting key package generation for user {}", self.keys.public_key());
        
        // Generate a new key package using dialog_mls_sql
        let kp_result = self.mls.lock().unwrap().generate_key_package(&self.keys.public_key())
            .map_err(|e| DialogError::MlsError(format!("Failed to generate key package: {:?}", e)))?;
        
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
        
        debug_log!("MlsService: Key package generated and stored successfully");
        Ok(kp_result)
    }
    
    /// Create a new group
    pub async fn create_group(
        &self,
        config: &crate::mls::NostrGroupConfigData,
        kp_result: &SqlKeyPackageResult
    ) -> Result<SqlGroupCreationResult> {
        debug_log!("MlsService: Creating group: {}", config.name);
        
        // Create the group using dialog_mls_sql
        let group_result = self.mls.lock().unwrap().create_group(
            &self.keys.public_key(),
            &kp_result.signature_keypair,
            config
        ).map_err(|e| DialogError::MlsError(format!("Failed to create group: {:?}", e)))?;
        
        // Store group metadata
        let metadata_event = EventBuilder::new(
            Kind::Custom(10550),
            serde_json::to_string(&config).unwrap(),
        )
        .tags([
            Tag::custom(TagKind::custom("group_id"), vec![nostr::util::hex::encode(&group_result.group_state.group_id)]),
            Tag::custom(TagKind::custom("creator"), vec![self.keys.public_key().to_hex()]),
            Tag::custom(TagKind::custom("created_at"), vec![Timestamp::now().to_string()]),
        ])
        .sign_with_keys(&self.keys)?;
        
        self.store.store_event(metadata_event).await?;
        
        debug_log!("MlsService: Group created successfully: {}", nostr::util::hex::encode(&group_result.group_state.group_id));
        
        // Cache the group ID so list_groups can find it
        self.store.cache_mls_state(
            &group_result.group_state.group_id,
            crate::unified_store::MlsStateType::GroupStateCache,
            group_result.group_state.serialized_group.clone()
        ).await.map_err(|e| DialogError::UnifiedStore(e))?;
        debug_log!("MlsService: Group cached in event store");
        
        // SQLite automatically persists - no need to manually save
        
        Ok(group_result)
    }
    
    /// Add members to a group
    pub async fn add_members(
        &self,
        group_state: &crate::mls::MlsGroupState,
        members: Vec<(PublicKey, Vec<u8>)>
    ) -> Result<SqlUpdateGroupResult> {
        debug_log!("MlsService: Adding {} members to group", members.len());
        
        let update_result = self.mls.lock().unwrap().add_members(
            group_state,
            members
        ).map_err(|e| DialogError::MlsError(format!("Failed to add members: {:?}", e)))?;
        
        // Store add members event
        let member_pubkeys: Vec<String> = update_result.welcome_messages.iter()
            .map(|(pk, _)| pk.to_hex())
            .collect();
            
        let add_members_event = EventBuilder::new(
            Kind::Custom(10551),
            serde_json::json!({
                "action": "add_members",
                "members": member_pubkeys,
                "epoch": update_result.new_state.epoch,
            }).to_string(),
        )
        .tags([
            Tag::custom(TagKind::custom("group_id"), vec![nostr::util::hex::encode(&update_result.new_state.group_id)]),
            Tag::custom(TagKind::custom("actor"), vec![self.keys.public_key().to_hex()]),
        ])
        .sign_with_keys(&self.keys)?;
        
        self.store.store_event(add_members_event).await?;
        
        debug_log!("MlsService: Members added successfully, {} welcome messages generated", update_result.welcome_messages.len());
        
        // SQLite automatically persists
        
        Ok(update_result)
    }
    
    /// Process a welcome message to join a group
    pub async fn process_welcome(&self, welcome_data: &[u8]) -> Result<SqlJoinGroupResult> {
        debug_log!("MlsService: Processing welcome message");
        
        let join_result = self.mls.lock().unwrap().process_welcome(welcome_data)
            .map_err(|e| DialogError::MlsError(format!("Failed to process welcome: {:?}", e)))?;
        
        // Store join event
        let join_event = EventBuilder::new(
            Kind::Custom(10552),
            serde_json::json!({
                "action": "joined_group",
                "group_name": join_result.group_metadata.name,
                "epoch": join_result.group_state.epoch,
            }).to_string(),
        )
        .tags([
            Tag::custom(TagKind::custom("group_id"), vec![nostr::util::hex::encode(&join_result.group_state.group_id)]),
            Tag::custom(TagKind::custom("joined_at"), vec![Timestamp::now().to_string()]),
        ])
        .sign_with_keys(&self.keys)?;
        
        self.store.store_event(join_event).await?;
        
        // Cache the group state so list_groups can find it
        debug_log!("MlsService: Caching group state after welcome for group_id: {}", hex::encode(&join_result.group_state.group_id));
        self.store.cache_mls_state(
            &join_result.group_state.group_id,
            crate::unified_store::MlsStateType::GroupStateCache,
            join_result.group_state.serialized_group.clone()
        ).await.map_err(|e| DialogError::UnifiedStore(e))?;
        debug_log!("MlsService: Group state cached successfully after welcome");
        
        debug_log!("MlsService: Joined group successfully: {}", join_result.group_metadata.name);
        
        // SQLite automatically persists
        
        Ok(join_result)
    }
    
    /// Send an encrypted message to a group
    pub async fn send_message(
        &self,
        group_state: &crate::mls::MlsGroupState,
        signature_keypair: &openmls_basic_credential::SignatureKeyPair,
        message: &str
    ) -> Result<(Vec<u8>, EventId)> {
        debug_log!("MlsService: Sending message to group");
        
        let encryption_result = self.mls.lock().unwrap().encrypt_message(
            &group_state.group_id,
            signature_keypair,
            message.as_bytes()
        ).map_err(|e| DialogError::MlsError(format!("Failed to encrypt message: {:?}", e)))?;
        
        // Create and store encrypted message event
        let message_event = EventBuilder::new(
            Kind::Custom(10553),
            nostr::util::hex::encode(&encryption_result.mls_ciphertext),
        )
        .tags([
            Tag::custom(TagKind::custom("h"), vec![nostr::util::hex::encode(&group_state.group_id)]),
            Tag::custom(TagKind::custom("epoch"), vec![group_state.epoch.to_string()]),
            Tag::custom(TagKind::custom("sender"), vec![self.keys.public_key().to_hex()]),
        ])
        .sign_with_keys(&self.keys)?;
        
        let event_id = message_event.id;
        self.store.store_event(message_event).await?;
        
        debug_log!("MlsService: Message sent successfully, event_id: {}", event_id);
        
        // SQLite automatically persists
        
        Ok((encryption_result.mls_ciphertext, event_id))
    }
    
    /// Decrypt a received message
    pub async fn decrypt_message(
        &self,
        group_state: &crate::mls::MlsGroupState,
        ciphertext: &[u8]
    ) -> Result<SqlDecryptionResult> {
        debug_log!("MlsService: Decrypting message");
        
        let result = self.mls.lock().unwrap().decrypt_message(
            &group_state.group_id,
            ciphertext
        ).map_err(|e| DialogError::MlsError(format!("Failed to decrypt message: {:?}", e)))?;
        
        debug_log!("MlsService: Message decrypted successfully");
        
        // SQLite automatically persists any state changes
        
        Ok(result)
    }
    
    /// Load a group state by ID
    pub async fn load_group(&self, group_id: &[u8]) -> Result<Option<crate::mls::MlsGroupState>> {
        debug_log!("MlsService: Loading group: {}", nostr::util::hex::encode(group_id));
        
        match self.mls.lock().unwrap().load_group(group_id) {
            Ok(state) => {
                if let Some(s) = state {
                    debug_log!("MlsService: Group loaded successfully");
                    Ok(Some(s))
                } else {
                    debug_log!("MlsService: Group not found");
                    Ok(None)
                }
            }
            Err(e) => {
                debug_log!("MlsService: Failed to load group: {:?}", e);
                Err(DialogError::MlsError(format!("Failed to load group: {:?}", e)))
            }
        }
    }
    
    /// List all known groups
    pub async fn list_groups(&self) -> Result<Vec<crate::mls::MlsGroupState>> {
        debug_log!("MlsService: Listing all groups");
        
        // Get all group IDs from the event store
        let group_ids = self.store.get_all_groups().await
            .map_err(|e| DialogError::UnifiedStore(e))?;
        
        debug_log!("MlsService: Found {} group IDs in store", group_ids.len());
        
        // Load each group state
        let mut groups = Vec::new();
        for group_id in group_ids {
            match self.load_group(&group_id).await? {
                Some(group_state) => {
                    debug_log!("MlsService: Loaded group {}", hex::encode(&group_id));
                    groups.push(group_state);
                }
                None => {
                    debug_log!("MlsService: Group {} in cache but not found in MLS storage", hex::encode(&group_id));
                }
            }
        }
        
        debug_log!("MlsService: Returning {} groups", groups.len());
        Ok(groups)
    }
    
    /// Get group metadata - temporary compatibility method
    /// TODO: Remove this and have callers load group state directly
    pub async fn get_group_metadata(&self, group_id: &[u8]) -> Result<crate::mls::extension::NostrGroupDataExtension> {
        debug_log!("MlsService: Getting group metadata");
        
        // Use the DialogMls get_group_metadata method
        let metadata = self.mls.lock().unwrap().get_group_metadata(group_id)
            .map_err(|e| DialogError::MlsError(format!("Failed to get group metadata: {:?}", e)))?;
        
        Ok(metadata)
    }
    
    /// Get group members - temporary compatibility method
    /// TODO: Remove this and have callers load group state directly
    pub async fn get_group_members(&self, group_id: &[u8]) -> Result<Vec<(PublicKey, openmls::prelude::LeafNodeIndex)>> {
        debug_log!("MlsService: Getting group members");
        
        // Use the DialogMls get_group_members method
        let members = self.mls.lock().unwrap().get_group_members(group_id)
            .map_err(|e| DialogError::MlsError(format!("Failed to get group members: {:?}", e)))?;
        
        Ok(members)
    }
}