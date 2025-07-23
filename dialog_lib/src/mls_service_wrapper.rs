//! MLS Service Wrapper - Provides a unified interface for Memory and SQLite MLS backends

use std::sync::Arc;
use std::path::PathBuf;
use nostr::{EventId, Keys, PublicKey};
use crate::{Result, UnifiedEventStore, DialogError};
use dialog_mls::{
    NostrGroupConfigData, KeyPackageResult, GroupCreationResult, 
    UpdateGroupResult, DecryptionResult, JoinGroupResult, GroupState as MemoryGroupState
};
use dialog_mls_sql::GroupState as SqliteGroupState;

/// Unified MLS Service that can use either Memory or SQLite backend
pub enum MlsServiceWrapper {
    Memory(crate::mls_service::MlsService),
    Sqlite(crate::mls_service_sqlite::SqliteMlsService),
}

/// Unified GroupState that works with both backends
#[derive(Clone)]
pub enum GroupStateWrapper {
    Memory(MemoryGroupState),
    Sqlite(SqliteGroupState),
}

impl GroupStateWrapper {
    pub fn group_id(&self) -> &[u8] {
        match self {
            GroupStateWrapper::Memory(state) => &state.group_id,
            GroupStateWrapper::Sqlite(state) => &state.group_id,
        }
    }
    
    pub fn epoch(&self) -> u64 {
        match self {
            GroupStateWrapper::Memory(state) => state.epoch,
            GroupStateWrapper::Sqlite(state) => state.epoch,
        }
    }
    
    pub fn members(&self) -> &[PublicKey] {
        match self {
            GroupStateWrapper::Memory(state) => &state.members,
            GroupStateWrapper::Sqlite(state) => &state.members,
        }
    }
}

/// Wrapper for GroupCreationResult
pub struct GroupCreationResultWrapper {
    pub group_state: GroupStateWrapper,
    pub welcome_data: Vec<u8>,
}

/// Wrapper for UpdateGroupResult
pub struct UpdateGroupResultWrapper {
    pub group_state: GroupStateWrapper,
    pub commit_data: Vec<u8>,
    pub welcome_messages: Vec<(PublicKey, Vec<u8>)>,
}

/// Wrapper for JoinGroupResult
pub struct JoinGroupResultWrapper {
    pub group_state: GroupStateWrapper,
    pub group_metadata: NostrGroupConfigData,
}

impl MlsServiceWrapper {
    /// Create a new Memory-based MLS service
    pub async fn new_memory(store: Arc<UnifiedEventStore>, keys: Keys) -> Result<Self> {
        let service = crate::mls_service::MlsService::new_with_restoration(store, keys).await?;
        Ok(MlsServiceWrapper::Memory(service))
    }
    
    /// Create a new SQLite-based MLS service
    pub async fn new_sqlite(store: Arc<UnifiedEventStore>, keys: Keys, db_path: PathBuf) -> Result<Self> {
        let service = crate::mls_service_sqlite::SqliteMlsService::new_with_restoration(store, keys, db_path).await?;
        Ok(MlsServiceWrapper::Sqlite(service))
    }
    
    /// Get a reference to the store
    pub fn store(&self) -> &Arc<UnifiedEventStore> {
        match self {
            MlsServiceWrapper::Memory(service) => service.store(),
            MlsServiceWrapper::Sqlite(service) => service.store(),
        }
    }
    
    /// Generate a key package
    pub async fn generate_key_package(&self) -> Result<KeyPackageResult> {
        match self {
            MlsServiceWrapper::Memory(service) => service.generate_key_package().await,
            MlsServiceWrapper::Sqlite(service) => service.generate_key_package().await,
        }
    }
    
    /// Create a new group
    pub async fn create_group(
        &self,
        config: NostrGroupConfigData
    ) -> Result<GroupCreationResult> {
        match self {
            MlsServiceWrapper::Memory(service) => {
                service.create_group(config).await
            }
            MlsServiceWrapper::Sqlite(service) => {
                // For SQLite, we need to adapt since it has a different signature
                // Generate key package first
                let kp_result = service.generate_key_package().await?;
                let result = service.create_group(&config, &kp_result).await?;
                // Convert from our wrapper type to dialog_mls type
                Ok(GroupCreationResult {
                    group_state: match result.group_state {
                        GroupStateWrapper::Sqlite(state) => dialog_mls::GroupState {
                            group_id: state.group_id,
                            epoch: state.epoch,
                            members: state.members,
                        },
                        _ => unreachable!("SQLite service should return SQLite state"),
                    },
                    welcome_messages: vec![], // SQLite version uses welcome_data instead
                    group_info_event: nostr::UnsignedEvent {
                        id: None,
                        pubkey: self.store().keys().public_key(),
                        created_at: nostr::Timestamp::now(),
                        kind: nostr::Kind::Custom(104),
                        tags: nostr::Tags::new(),
                        content: String::new(),
                    }
                })
            }
        }
    }
    
    /// Add members to a group
    pub async fn add_members(
        &self,
        group_state: &GroupStateWrapper,
        signature_keypair: &openmls_basic_credential::SignatureKeyPair,
        members: Vec<(PublicKey, Vec<u8>)>
    ) -> Result<UpdateGroupResultWrapper> {
        match (self, group_state) {
            (MlsServiceWrapper::Memory(service), GroupStateWrapper::Memory(state)) => {
                let result = service.add_members(state, signature_keypair, members).await?;
                Ok(UpdateGroupResultWrapper {
                    group_state: GroupStateWrapper::Memory(result.group_state),
                    commit_data: result.commit_data,
                    welcome_messages: result.welcome_messages,
                })
            }
            (MlsServiceWrapper::Sqlite(service), GroupStateWrapper::Sqlite(state)) => {
                let result = service.add_members(state, signature_keypair, members).await?;
                Ok(UpdateGroupResultWrapper {
                    group_state: GroupStateWrapper::Sqlite(result.group_state),
                    commit_data: result.commit_data,
                    welcome_messages: result.welcome_messages,
                })
            }
            _ => Err(DialogError::General("Mismatched MLS service and group state types".to_string())),
        }
    }
    
    /// Process a welcome message
    pub async fn process_welcome(&self, welcome_data: &[u8]) -> Result<JoinGroupResultWrapper> {
        match self {
            MlsServiceWrapper::Memory(service) => {
                let result = service.process_welcome(welcome_data).await?;
                Ok(JoinGroupResultWrapper {
                    group_state: GroupStateWrapper::Memory(result.group_state),
                    group_metadata: result.group_metadata,
                })
            }
            MlsServiceWrapper::Sqlite(service) => {
                let result = service.process_welcome(welcome_data).await?;
                Ok(JoinGroupResultWrapper {
                    group_state: GroupStateWrapper::Sqlite(result.group_state),
                    group_metadata: result.group_metadata,
                })
            }
        }
    }
    
    /// Send an encrypted message
    pub async fn send_message(
        &self,
        group_state: &GroupStateWrapper,
        signature_keypair: &openmls_basic_credential::SignatureKeyPair,
        message: &str
    ) -> Result<(Vec<u8>, EventId)> {
        match (self, group_state) {
            (MlsServiceWrapper::Memory(service), GroupStateWrapper::Memory(state)) => {
                service.send_message(state, signature_keypair, message).await
            }
            (MlsServiceWrapper::Sqlite(service), GroupStateWrapper::Sqlite(state)) => {
                service.send_message(state, signature_keypair, message).await
            }
            _ => Err(DialogError::General("Mismatched MLS service and group state types".to_string())),
        }
    }
    
    /// Decrypt a message
    pub async fn decrypt_message(
        &self,
        group_state: &GroupStateWrapper,
        ciphertext: &[u8]
    ) -> Result<DecryptionResult> {
        match (self, group_state) {
            (MlsServiceWrapper::Memory(service), GroupStateWrapper::Memory(state)) => {
                service.decrypt_message(state, ciphertext).await
            }
            (MlsServiceWrapper::Sqlite(service), GroupStateWrapper::Sqlite(state)) => {
                service.decrypt_message(state, ciphertext).await
            }
            _ => Err(DialogError::General("Mismatched MLS service and group state types".to_string())),
        }
    }
    
    /// Load a group by ID
    pub async fn load_group(&self, group_id: &[u8]) -> Result<Option<GroupStateWrapper>> {
        match self {
            MlsServiceWrapper::Memory(service) => {
                match service.load_group(group_id).await? {
                    Some(state) => Ok(Some(GroupStateWrapper::Memory(state))),
                    None => Ok(None),
                }
            }
            MlsServiceWrapper::Sqlite(service) => {
                match service.load_group(group_id).await? {
                    Some(state) => Ok(Some(GroupStateWrapper::Sqlite(state))),
                    None => Ok(None),
                }
            }
        }
    }
    
    /// List all groups
    pub async fn list_groups(&self) -> Result<Vec<GroupStateWrapper>> {
        match self {
            MlsServiceWrapper::Memory(service) => {
                let groups = service.list_groups().await?;
                Ok(groups.into_iter().map(GroupStateWrapper::Memory).collect())
            }
            MlsServiceWrapper::Sqlite(service) => {
                let groups = service.list_groups().await?;
                Ok(groups.into_iter().map(GroupStateWrapper::Sqlite).collect())
            }
        }
    }
}