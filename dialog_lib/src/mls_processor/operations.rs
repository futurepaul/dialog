//! MLS operations using dialog_mls
//! 
//! This module bridges the mls_processor with dialog_mls operations.
//! It handles the conversion between Nostr events and MLS operations.

use nostr_sdk::prelude::*;
use serde::{Serialize, Deserialize};
use std::sync::Arc;
use crate::{DialogError, Result};
use dialog_mls::{NostrGroupConfigData, MlsGroupState};
use openmls_basic_credential::SignatureKeyPair;

/// Group state after processing a welcome message
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessedWelcome {
    /// The group ID extracted from the welcome
    pub group_id: Vec<u8>,
    /// Initial epoch (usually 0)
    pub epoch: u64,
    /// List of initial members (public keys)
    pub members: Vec<String>,
    /// Admin public keys
    pub admin_public_keys: Vec<String>,
    /// Relays used by the group
    pub relays: Vec<String>,
    /// Exporter secrets for deriving additional keys
    pub exporter_secrets: Vec<Vec<u8>>,
}

/// Result of decrypting a group message
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecryptedGroupMessage {
    /// The decrypted content
    pub content: String,
    /// Sender's public key
    pub sender: String,
    /// Message sequence number
    pub sequence_number: u64,
    /// Updated group state after processing
    pub updated_state: Option<MlsGroupState>,
}

/// Provides MLS operations through dialog_mls
pub struct MlsOperations {
    mls_service: Arc<crate::mls_service::MlsService>,
}

impl MlsOperations {
    /// Create a new MLS operations instance
    pub fn new(mls_service: Arc<crate::mls_service::MlsService>) -> Self {
        Self { mls_service }
    }
    
    /// Process a welcome message and join the group
    pub async fn process_welcome(
        &self,
        welcome_event: &Event,
        signer: &SignatureKeyPair,
    ) -> Result<ProcessedWelcome> {
        // Extract welcome bytes from event content
        let welcome_bytes = hex::decode(&welcome_event.content)
            .map_err(|e| DialogError::MlsError(format!("Invalid welcome hex: {}", e)))?;
        
        // Join the group using the welcome
        let join_result = self.mls_service.process_welcome(&welcome_bytes, signer).await?;
        
        // Get group metadata
        let metadata = self.mls_service.get_group_metadata(&join_result.group_state.serialized_group)?;
        
        // Convert to ProcessedWelcome format
        Ok(ProcessedWelcome {
            group_id: join_result.group_state.group_id.clone(),
            epoch: join_result.group_state.epoch,
            members: metadata.admins.iter()
                .map(|pk| pk.to_string())
                .collect(),
            admin_public_keys: metadata.admins.iter()
                .map(|pk| pk.to_string())
                .collect(),
            relays: metadata.relays.iter()
                .map(|r| r.to_string())
                .collect(),
            exporter_secrets: join_result.group_state.exporter_secrets
                .into_iter()
                .map(|(_, secret)| secret)
                .collect(),
        })
    }
    
    /// Decrypt a group message
    pub async fn decrypt_group_message(
        &self,
        group_state: &[u8],
        message_event: &Event,
        signer: &SignatureKeyPair,
    ) -> Result<DecryptedGroupMessage> {
        // Extract ciphertext from event content
        let ciphertext = nostr::base64::engine::general_purpose::STANDARD.decode(&message_event.content)
            .map_err(|e| DialogError::MlsError(format!("Invalid message base64: {}", e)))?;
        
        // Decrypt the message
        let decrypt_result = self.mls_service.decrypt_message(group_state, signer, &ciphertext).await?;
        
        // Parse the plaintext as UTF-8
        let content = String::from_utf8(decrypt_result.plaintext)
            .map_err(|e| DialogError::MlsError(format!("Invalid UTF-8 in decrypted message: {}", e)))?;
        
        Ok(DecryptedGroupMessage {
            content,
            sender: decrypt_result.sender.to_string(),
            sequence_number: decrypt_result.epoch,
            updated_state: decrypt_result.updated_group_state,
        })
    }
    
    /// Create a new group
    pub async fn create_group(
        &self,
        name: String,
        description: String,
        admins: Vec<PublicKey>,
        relays: Vec<String>,
    ) -> Result<Vec<u8>> {
        let config = NostrGroupConfigData {
            name,
            description,
            admins,
            relays,
            image_url: None,
            image_key: None,
        };
        
        self.mls_service.create_group(config).await
    }
    
    /// Add members to a group
    pub async fn add_members_to_group(
        &self,
        group_state: &[u8],
        signer: &SignatureKeyPair,
        members: Vec<(PublicKey, Vec<u8>)>,
    ) -> Result<()> {
        let _result = self.mls_service.add_members(group_state, signer, members).await?;
        Ok(())
    }
    
    /// Send an encrypted message to a group
    pub async fn encrypt_message(
        &self,
        group_state: &[u8],
        signer: &SignatureKeyPair,
        content: &str,
    ) -> Result<EventId> {
        self.mls_service.send_message(group_state, signer, content).await
    }
}