//! MLS Service Trait - Common interface for all MLS backends
//!
//! This trait defines the common interface that both Memory and SQLite
//! MLS services must implement, allowing DialogLib to work with any backend.

use async_trait::async_trait;
use nostr::{EventId, PublicKey};
use dialog_mls_sql::{
    NostrGroupConfigData, GroupCreationResult, KeyPackageResult,
    DecryptionResult, JoinGroupResult, UpdateGroupResult, MlsGroupState,
    extension::NostrGroupDataExtension
};
use openmls::prelude::LeafNodeIndex;
use crate::Result;

/// Common trait for MLS service implementations
#[async_trait]
pub trait MlsServiceBackend: Send + Sync {
    /// Generate a key package for the current identity
    async fn generate_key_package(&self) -> Result<KeyPackageResult>;
    
    /// Create a new group
    async fn create_group(&self, config: NostrGroupConfigData) -> Result<GroupCreationResult>;
    
    /// Process a welcome message to join a group
    async fn process_welcome(&self, welcome_data: &[u8]) -> Result<JoinGroupResult>;
    
    /// Send a message to a group
    async fn send_message(&self, group_id: &[u8], content: &str) -> Result<EventId>;
    
    /// Decrypt a message from a group
    async fn decrypt_message(&self, group_id: &[u8], ciphertext: &[u8]) -> Result<DecryptionResult>;
    
    /// Add members to a group
    async fn add_members(&self, group_id: &[u8], key_packages: Vec<(PublicKey, Vec<u8>)>) -> Result<UpdateGroupResult>;
    
    /// Remove a member from a group
    async fn remove_member(&self, group_id: &[u8], member: &PublicKey) -> Result<UpdateGroupResult>;
    
    /// Update a group's metadata
    async fn update_group(&self, group_id: &[u8], config: NostrGroupConfigData) -> Result<UpdateGroupResult>;
    
    /// Leave a group
    async fn leave_group(&self, group_id: &[u8]) -> Result<()>;
    
    /// Get group metadata
    async fn get_group_metadata(&self, group_id: &[u8]) -> Result<NostrGroupDataExtension>;
    
    /// Get group members
    async fn get_group_members(&self, group_id: &[u8]) -> Result<Vec<(PublicKey, LeafNodeIndex)>>;
    
    /// List all groups
    async fn list_groups(&self) -> Result<Vec<Vec<u8>>>;
    
    /// Load a group by ID
    async fn load_group(&self, group_id: &[u8]) -> Result<Option<MlsGroupState>>;
    
    /// Process a commit message
    async fn process_commit(&self, group_id: &[u8], commit_data: &[u8]) -> Result<()>;
}