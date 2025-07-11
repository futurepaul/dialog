//! Processing pipeline for MLS events
//! 
//! This module coordinates the dependency resolver and operations to process
//! batches of events efficiently.

use nostr_sdk::prelude::*;
use serde::{Serialize, Deserialize};
use std::collections::HashSet;
use std::sync::Arc;

use crate::unified_store::{UnifiedEventStore, DecryptedMessage};
use crate::mls_service::MlsService as MlsServiceImpl;
use dialog_mls::MlsGroupState;
use super::{DependencyResolver, MlsOperations};

/// Result of processing a batch of events
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessingResult {
    /// Successfully decrypted messages
    pub decrypted_messages: Vec<DecryptedMessage>,
    /// Updated group states
    pub updated_states: Vec<(Vec<u8>, MlsGroupState)>, // (group_id, state)
    /// Events that were successfully processed
    pub successful: Vec<EventId>,
    /// Events that failed to process with error messages
    pub failed: Vec<(EventId, String)>,
    /// Filters for missing dependencies that should be fetched
    pub missing_dependencies: Vec<Filter>,
}

impl ProcessingResult {
    /// Create a new empty result
    pub fn new() -> Self {
        Self {
            decrypted_messages: Vec::new(),
            updated_states: Vec::new(),
            successful: Vec::new(),
            failed: Vec::new(),
            missing_dependencies: Vec::new(),
        }
    }
    
    /// Merge another result into this one
    pub fn merge(&mut self, other: ProcessingResult) {
        self.decrypted_messages.extend(other.decrypted_messages);
        self.updated_states.extend(other.updated_states);
        self.successful.extend(other.successful);
        self.failed.extend(other.failed);
        self.missing_dependencies.extend(other.missing_dependencies);
    }
}

impl Default for ProcessingResult {
    fn default() -> Self {
        Self::new()
    }
}

/// Coordinates processing of MLS events
pub struct ProcessingPipeline {
    user_keys: Keys,
    mls_service: Option<Arc<MlsServiceImpl>>,
}

impl ProcessingPipeline {
    /// Create a new processing pipeline
    pub fn new(user_keys: Keys) -> Self {
        Self { 
            user_keys,
            mls_service: None,
        }
    }
    
    /// Set the MLS service for operations
    pub fn set_mls_service(&mut self, mls_service: Arc<MlsServiceImpl>) {
        self.mls_service = Some(mls_service);
    }
    
    /// Process a batch of events
    pub async fn process_batch(
        &self,
        events: Vec<Event>,
        store: &UnifiedEventStore,
    ) -> ProcessingResult {
        let mut result = ProcessingResult::new();
        
        // Sort events by dependency order
        let sorted_events = DependencyResolver::sort_events(events);
        
        // Group events by group ID for efficient processing
        let grouped = DependencyResolver::group_events_by_group_id(sorted_events);
        
        // Process each group's events
        for (group_id, group_events) in grouped {
            let group_result = if group_id == "no_group" {
                self.process_non_group_events(group_events, store).await
            } else {
                self.process_group_events(&group_id, group_events, store).await
            };
            
            result.merge(group_result);
        }
        
        result
    }
    
    /// Process events for a specific group
    async fn process_group_events(
        &self,
        group_id_hex: &str,
        events: Vec<Event>,
        store: &UnifiedEventStore,
    ) -> ProcessingResult {
        let mut result = ProcessingResult::new();
        
        // Convert hex to bytes
        let group_id = match hex::decode(group_id_hex) {
            Ok(bytes) => bytes,
            Err(e) => {
                for event in events {
                    result.failed.push((event.id, format!("Invalid group ID hex: {}", e)));
                }
                return result;
            }
        };
        
        // Get MLS operations
        let mls_ops = match &self.mls_service {
            Some(service) => MlsOperations::new(service.clone()),
            None => {
                for event in events {
                    result.failed.push((event.id, "MLS service not initialized".to_string()));
                }
                return result;
            }
        };
        
        // Process each event
        for event in events {
            match event.kind {
                Kind::MlsWelcome => {
                    match mls_ops.process_welcome(&event, &self.user_keys).await {
                        Ok(welcome_result) => {
                            // Load the group state after processing welcome
                            if let Ok(Some(group_state)) = store.load_mls_group(&group_id).await {
                                result.updated_states.push((group_id.clone(), group_state));
                            }
                            result.successful.push(event.id);
                        }
                        Err(e) => {
                            result.failed.push((event.id, format!("Failed to process welcome: {}", e)));
                        }
                    }
                }
                Kind::MlsGroupMessage => {
                    match mls_ops.decrypt_group_message(&group_id, &event, &self.user_keys).await {
                        Ok(decrypted) => {
                            let dm = DecryptedMessage {
                                event_id: event.id,
                                group_id: group_id.clone(),
                                sender: decrypted.sender,
                                content: decrypted.content,
                                timestamp: event.created_at,
                                sequence_number: decrypted.sequence_number,
                            };
                            result.decrypted_messages.push(dm);
                            
                            if let Some(updated_state) = decrypted.updated_state {
                                result.updated_states.push((group_id.clone(), updated_state));
                            }
                            
                            result.successful.push(event.id);
                        }
                        Err(e) => {
                            result.failed.push((event.id, format!("Failed to decrypt message: {}", e)));
                        }
                    }
                }
                Kind::Custom(104) => {
                    // MLS commit
                    match mls_ops.process_commit(&group_id, &event).await {
                        Ok(()) => {
                            result.successful.push(event.id);
                        }
                        Err(e) => {
                            result.failed.push((event.id, format!("Failed to process commit: {}", e)));
                        }
                    }
                }
                _ => {
                    // Unknown event type for group
                    result.failed.push((event.id, format!("Unknown group event kind: {:?}", event.kind)));
                }
            }
        }
        
        result
    }
    
    /// Process non-group events (key packages, etc.)
    async fn process_non_group_events(
        &self,
        events: Vec<Event>,
        store: &UnifiedEventStore,
    ) -> ProcessingResult {
        let mut result = ProcessingResult::new();
        
        for event in events {
            match event.kind {
                Kind::MlsKeyPackage => {
                    // Store key package event
                    if let Err(e) = store.store_event(event.clone()).await {
                        result.failed.push((event.id, format!("Failed to store key package: {}", e)));
                    } else {
                        result.successful.push(event.id);
                    }
                }
                _ => {
                    result.failed.push((event.id, format!("Unknown non-group event kind: {:?}", event.kind)));
                }
            }
        }
        
        result
    }
    
    /// Create a new group
    pub async fn create_group(
        &self,
        name: &str,
        members: Vec<PublicKey>,
        relays: Vec<String>,
        store: &UnifiedEventStore,
    ) -> Result<(Vec<u8>, Vec<Event>), String> {
        let mls_ops = match &self.mls_service {
            Some(service) => MlsOperations::new(service.clone()),
            None => return Err("MLS service not initialized".to_string()),
        };
        
        // Create the group
        let group_id = mls_ops.create_group(
            name.to_string(),
            String::new(), // Empty description for now
            vec![self.user_keys.public_key()], // Creator is admin
            relays,
        ).await.map_err(|e| e.to_string())?;
        
        // TODO: Return any events that need to be published
        Ok((group_id, Vec::new()))
    }
    
    /// Send a message to a group
    pub async fn send_message(
        &self,
        group_id: &[u8],
        content: &str,
        _store: &UnifiedEventStore,
    ) -> Result<Event, String> {
        let mls_ops = match &self.mls_service {
            Some(service) => MlsOperations::new(service.clone()),
            None => return Err("MLS service not initialized".to_string()),
        };
        
        // Encrypt and send the message
        let event_id = mls_ops.encrypt_message(group_id, content).await
            .map_err(|e| e.to_string())?;
        
        // TODO: Return the actual event instead of creating a dummy one
        let event = EventBuilder::text_note("placeholder")
            .sign_with_keys(&self.user_keys)
            .map_err(|e| e.to_string())?;
        
        Ok(event)
    }
}