//! SQLite MLS Service - Bridges dialog_mls_sql and UnifiedEventStore
//! 
//! This service handles all MLS operations using SQLite for persistent storage
//! instead of serialized MemoryStorage.

use std::sync::{Arc, Mutex};
use std::path::PathBuf;
use async_trait::async_trait;
use nostr::{EventBuilder, EventId, Keys, Kind, PublicKey, Tag, TagKind, Timestamp};
use crate::{Result, UnifiedEventStore, debug_log, DialogError, MlsServiceBackend};
use dialog_mls_sql::{
    SqliteDialogMls, KeyPackageResult as SqlKeyPackageResult,
    GroupCreationResult as SqlGroupCreationResult, UpdateGroupResult as SqlUpdateGroupResult,
    DecryptionResult as SqlDecryptionResult, JoinGroupResult as SqlJoinGroupResult
};
use dialog_mls_sql::{
    NostrGroupConfigData, GroupCreationResult, KeyPackageResult,
    DecryptionResult, JoinGroupResult, UpdateGroupResult, MlsGroupState,
    extension::NostrGroupDataExtension
};
use openmls::prelude::LeafNodeIndex;

/// SQLite MLS Service that bridges dialog_mls_sql and storage
pub struct SqliteMlsService {
    mls: Arc<Mutex<SqliteDialogMls>>,
    store: Arc<UnifiedEventStore>,
    keys: Keys,
    db_path: PathBuf,
}

impl std::fmt::Debug for SqliteMlsService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SqliteMlsService")
            .field("store", &self.store)
            .field("keys", &self.keys)
            .field("db_path", &self.db_path)
            .finish()
    }
}

impl SqliteMlsService {
    /// Get a reference to the store
    pub fn store(&self) -> &Arc<UnifiedEventStore> {
        &self.store
    }
    
    /// Get instance ID for debugging
    pub fn instance_id(&self) -> String {
        format!("SqliteMlsService@{:p}", self)
    }

    /// Get access to the underlying MLS provider (for testing)
    #[cfg(test)]
    pub fn provider(&self) -> dialog_mls_sql::SqliteDialogMlsProvider {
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
        debug_log!("SqliteMlsService: Starting key package generation for user {}", self.keys.public_key());
        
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
        
        debug_log!("SqliteMlsService: Key package generated and stored successfully");
        Ok(kp_result)
    }
    
    /// Create a new group
    pub async fn create_group(
        &self,
        config: &dialog_mls_sql::NostrGroupConfigData,
        kp_result: &SqlKeyPackageResult
    ) -> Result<SqlGroupCreationResult> {
        debug_log!("SqliteMlsService: Creating group: {}", config.name);
        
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
        
        debug_log!("SqliteMlsService: Group created successfully: {}", nostr::util::hex::encode(&group_result.group_state.group_id));
        
        // SQLite automatically persists - no need to manually save
        
        Ok(group_result)
    }
    
    /// Add members to a group
    pub async fn add_members(
        &self,
        group_state: &dialog_mls_sql::MlsGroupState,
        members: Vec<(PublicKey, Vec<u8>)>
    ) -> Result<SqlUpdateGroupResult> {
        debug_log!("SqliteMlsService: Adding {} members to group", members.len());
        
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
        
        debug_log!("SqliteMlsService: Members added successfully, {} welcome messages generated", update_result.welcome_messages.len());
        
        // SQLite automatically persists
        
        Ok(update_result)
    }
    
    /// Process a welcome message to join a group
    pub async fn process_welcome(&self, welcome_data: &[u8]) -> Result<SqlJoinGroupResult> {
        debug_log!("SqliteMlsService: Processing welcome message");
        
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
        
        // Cache the group state so list_groups can find it (same as create_group does)
        debug_log!("DEBUG: SQLite caching group state after welcome for group_id: {}", hex::encode(&join_result.group_state.group_id));
        self.store.cache_mls_state(
            &join_result.group_state.group_id,
            crate::unified_store::MlsStateType::GroupStateCache,
            join_result.group_state.serialized_group.clone()
        ).await.map_err(|e| DialogError::UnifiedStore(e))?;
        debug_log!("DEBUG: SQLite group state cached successfully after welcome");
        
        debug_log!("SqliteMlsService: Joined group successfully: {}", join_result.group_metadata.name);
        
        // SQLite automatically persists
        
        Ok(join_result)
    }
    
    /// Send an encrypted message to a group
    pub async fn send_message(
        &self,
        group_state: &dialog_mls_sql::MlsGroupState,
        signature_keypair: &openmls_basic_credential::SignatureKeyPair,
        message: &str
    ) -> Result<(Vec<u8>, EventId)> {
        debug_log!("SqliteMlsService: Sending message to group");
        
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
        
        debug_log!("SqliteMlsService: Message sent successfully, event_id: {}", event_id);
        
        // SQLite automatically persists
        
        Ok((encryption_result.mls_ciphertext, event_id))
    }
    
    /// Decrypt a received message
    pub async fn decrypt_message(
        &self,
        group_state: &dialog_mls_sql::MlsGroupState,
        ciphertext: &[u8]
    ) -> Result<SqlDecryptionResult> {
        debug_log!("SqliteMlsService: Decrypting message");
        
        let result = self.mls.lock().unwrap().decrypt_message(
            &group_state.group_id,
            ciphertext
        ).map_err(|e| DialogError::MlsError(format!("Failed to decrypt message: {:?}", e)))?;
        
        debug_log!("SqliteMlsService: Message decrypted successfully");
        
        // SQLite automatically persists any state changes
        
        Ok(result)
    }
    
    /// Load a group state by ID
    pub async fn load_group(&self, group_id: &[u8]) -> Result<Option<dialog_mls_sql::MlsGroupState>> {
        debug_log!("SqliteMlsService: Loading group: {}", nostr::util::hex::encode(group_id));
        
        match self.mls.lock().unwrap().load_group(group_id) {
            Ok(state) => {
                if let Some(s) = state {
                    debug_log!("SqliteMlsService: Group loaded successfully");
                    Ok(Some(s))
                } else {
                    debug_log!("SqliteMlsService: Group not found");
                    Ok(None)
                }
            }
            Err(e) => {
                debug_log!("SqliteMlsService: Failed to load group: {:?}", e);
                Err(DialogError::MlsError(format!("Failed to load group: {:?}", e)))
            }
        }
    }
    
    /// List all known groups
    pub async fn list_groups(&self) -> Result<Vec<dialog_mls_sql::MlsGroupState>> {
        debug_log!("SqliteMlsService: Listing all groups");
        
        // dialog_mls_sql uses list_groups_in_memory() which returns empty Vec
        // Groups need to be tracked at the service level
        let groups = vec![];
        
        debug_log!("SqliteMlsService: Found {} groups", groups.len());
        Ok(groups)
    }
}

/// Implementation of MlsServiceBackend trait for SqliteMlsService
#[async_trait]
impl MlsServiceBackend for SqliteMlsService {
    async fn generate_key_package(&self) -> Result<KeyPackageResult> {
        let sql_result = self.generate_key_package().await?;
        
        // Convert SQL result to dialog_mls result
        Ok(KeyPackageResult {
            serialized_key_package: sql_result.serialized_key_package,
            signature_keypair: sql_result.signature_keypair,
            key_package: sql_result.key_package,
        })
    }
    
    async fn create_group(&self, config: NostrGroupConfigData) -> Result<GroupCreationResult> {
        println!("DEBUG: SQLite trait create_group called for: {}", config.name);
        // Generate key package first (SQLite service requires it)
        let kp_result = self.generate_key_package().await?;
        
        // Convert to SQL config type
        let sql_config = dialog_mls_sql::NostrGroupConfigData {
            name: config.name,
            description: config.description,
            admins: config.admins,
            relays: config.relays,
            image_url: config.image_url,
            image_key: config.image_key,
        };
        
        let sql_result = self.create_group(&sql_config, &kp_result).await?;
        
        // Cache the group state so list_groups can find it
        println!("DEBUG: SQLite caching group state for group_id: {}", hex::encode(&sql_result.group_state.group_id));
        self.store.cache_mls_state(
            &sql_result.group_state.group_id,
            crate::unified_store::MlsStateType::GroupStateCache,
            sql_result.group_state.serialized_group.clone()
        ).await?;
        println!("DEBUG: SQLite group state cached successfully");
        
        // Convert SQL result to dialog_mls result
        Ok(GroupCreationResult {
            group_state: MlsGroupState {
                group_id: sql_result.group_state.group_id,
                serialized_group: sql_result.group_state.serialized_group,
                epoch: sql_result.group_state.epoch,
                exporter_secrets: sql_result.group_state.exporter_secrets,
                our_signature_public_key: sql_result.group_state.our_signature_public_key,
                our_signature_scheme: sql_result.group_state.our_signature_scheme,
            },
            welcome_messages: vec![], // SQLite doesn't return these from create_group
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
    
    async fn process_welcome(&self, welcome_data: &[u8]) -> Result<JoinGroupResult> {
        let sql_result = self.process_welcome(welcome_data).await?;
        
        // Convert SQL result to dialog_mls result
        Ok(JoinGroupResult {
            group_state: MlsGroupState {
                group_id: sql_result.group_state.group_id,
                serialized_group: sql_result.group_state.serialized_group,
                epoch: sql_result.group_state.epoch,
                exporter_secrets: sql_result.group_state.exporter_secrets,
                our_signature_public_key: sql_result.group_state.our_signature_public_key,
                our_signature_scheme: sql_result.group_state.our_signature_scheme,
            },
            group_metadata: NostrGroupDataExtension {
                nostr_group_id: sql_result.group_metadata.nostr_group_id,
                name: sql_result.group_metadata.name,
                description: sql_result.group_metadata.description,
                admins: sql_result.group_metadata.admins.into_iter().collect(),
                relays: sql_result.group_metadata.relays.into_iter().collect(),
                image_url: sql_result.group_metadata.image_url,
                image_key: sql_result.group_metadata.image_key,
            }
        })
    }
    
    async fn send_message(&self, group_id: &[u8], content: &str) -> Result<EventId> {
        // Load the group state first
        let group_state = self.load_group(group_id).await?
            .ok_or_else(|| crate::DialogError::General("Group not found".to_string()))?;
        
        // Get the signature keypair that's associated with this group
        let signature_scheme = openmls::prelude::SignatureScheme::try_from(group_state.our_signature_scheme)
            .map_err(|e| crate::DialogError::General(format!("Invalid signature scheme: {:?}", e)))?;
        let signature_keypair = openmls_basic_credential::SignatureKeyPair::read(
            self.mls.lock().unwrap().provider().storage(),
            &group_state.our_signature_public_key,
            signature_scheme
        ).ok_or_else(|| crate::DialogError::General("Failed to load signature keypair for group".to_string()))?;
        
        let (_ciphertext, event_id) = SqliteMlsService::send_message(self, &group_state, &signature_keypair, content).await?;
        
        Ok(event_id)
    }
    
    async fn decrypt_message(&self, group_id: &[u8], ciphertext: &[u8]) -> Result<DecryptionResult> {
        // Load the group state first
        let group_state = self.load_group(group_id).await?
            .ok_or_else(|| crate::DialogError::General("Group not found".to_string()))?;
        
        let sql_result = SqliteMlsService::decrypt_message(self, &group_state, ciphertext).await?;
        
        // Convert SQL result to dialog_mls result
        Ok(DecryptionResult {
            plaintext: sql_result.plaintext,
            sender: sql_result.sender,
            epoch: sql_result.epoch,
            updated_state: sql_result.updated_state.map(|s| MlsGroupState {
                group_id: s.group_id,
                serialized_group: s.serialized_group,
                epoch: s.epoch,
                exporter_secrets: s.exporter_secrets,
                our_signature_public_key: s.our_signature_public_key,
                our_signature_scheme: s.our_signature_scheme,
            }),
        })
    }
    
    async fn add_members(&self, group_id: &[u8], key_packages: Vec<(PublicKey, Vec<u8>)>) -> Result<UpdateGroupResult> {
        // Load the group state
        let group_state = self.load_group(group_id).await?
            .ok_or_else(|| crate::DialogError::General("Group not found".to_string()))?;
        
        // The signature keypair is now loaded from storage by dialog_mls_sql.add_members()
        // using the public key and scheme stored in the group state
        
        // Convert the dialog_mls MlsGroupState to dialog_mls_sql MlsGroupState
        let sql_group_state = dialog_mls_sql::MlsGroupState {
            group_id: group_state.group_id.clone(),
            serialized_group: group_state.serialized_group.clone(),
            epoch: group_state.epoch,
            exporter_secrets: group_state.exporter_secrets.clone(),
            our_signature_public_key: group_state.our_signature_public_key.clone(),
            our_signature_scheme: group_state.our_signature_scheme,
        };
        
        let sql_result = SqliteMlsService::add_members(self, &sql_group_state, key_packages).await?;
        
        // Convert SQL result to dialog_mls result
        Ok(UpdateGroupResult {
            new_state: MlsGroupState {
                group_id: sql_result.new_state.group_id,
                serialized_group: sql_result.new_state.serialized_group,
                epoch: sql_result.new_state.epoch,
                exporter_secrets: sql_result.new_state.exporter_secrets,
                our_signature_public_key: sql_result.new_state.our_signature_public_key,
                our_signature_scheme: sql_result.new_state.our_signature_scheme,
            },
            welcome_messages: sql_result.welcome_messages,
            commit_message: sql_result.commit_message,
        })
    }
    
    async fn remove_member(&self, _group_id: &[u8], _member: &PublicKey) -> Result<UpdateGroupResult> {
        // SQLite service doesn't have remove_member yet
        Err(crate::DialogError::General("remove_member not implemented for SQLite backend".to_string()))
    }
    
    async fn update_group(&self, _group_id: &[u8], _config: NostrGroupConfigData) -> Result<UpdateGroupResult> {
        // SQLite service doesn't have update_group yet
        Err(crate::DialogError::General("update_group not implemented for SQLite backend".to_string()))
    }
    
    async fn leave_group(&self, _group_id: &[u8]) -> Result<()> {
        // SQLite service doesn't have leave_group yet
        Err(crate::DialogError::General("leave_group not implemented for SQLite backend".to_string()))
    }
    
    async fn get_group_metadata(&self, _group_id: &[u8]) -> Result<NostrGroupDataExtension> {
        // SQLite service doesn't have get_group_metadata yet
        Err(crate::DialogError::General("get_group_metadata not implemented for SQLite backend".to_string()))
    }
    
    async fn get_group_members(&self, _group_id: &[u8]) -> Result<Vec<(PublicKey, LeafNodeIndex)>> {
        // SQLite service doesn't track members yet
        Ok(vec![])
    }
    
    async fn list_groups(&self) -> Result<Vec<Vec<u8>>> {
        // Use the unified store's cached groups like the memory version does
        println!("DEBUG: SQLite list_groups called");
        let groups = self.store.get_all_groups().await
            .map_err(|e| crate::DialogError::UnifiedStore(e))?;
        println!("DEBUG: SQLite found {} cached groups", groups.len());
        for (i, group_id) in groups.iter().enumerate() {
            println!("DEBUG: SQLite group[{}]: {}", i, hex::encode(group_id));
        }
        Ok(groups)
    }
    
    async fn load_group(&self, group_id: &[u8]) -> Result<Option<MlsGroupState>> {
        let sql_result = self.load_group(group_id).await?;
        
        Ok(sql_result.map(|g| MlsGroupState {
            group_id: g.group_id,
            serialized_group: g.serialized_group,
            epoch: g.epoch,
            exporter_secrets: g.exporter_secrets,
            our_signature_public_key: g.our_signature_public_key,
            our_signature_scheme: g.our_signature_scheme,
        }))
    }
    
    async fn process_commit(&self, group_id: &[u8], commit_data: &[u8]) -> Result<()> {
        self.process_commit(group_id, commit_data).await
    }
}