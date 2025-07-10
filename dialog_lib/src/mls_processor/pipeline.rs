//! Processing pipeline for MLS events
//! 
//! This module coordinates the dependency resolver and operations to process
//! batches of events efficiently.

use nostr_sdk::prelude::*;
use serde::{Serialize, Deserialize};
use std::collections::HashSet;

use crate::unified_store::{UnifiedEventStore, MlsGroupState, MlsStateType, DecryptedMessage};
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
}

impl ProcessingPipeline {
    /// Create a new processing pipeline
    pub fn new(user_keys: Keys) -> Self {
        Self { user_keys }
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
        
        // Decode group ID
        let group_id_bytes = match hex::decode(group_id_hex) {
            Ok(bytes) => bytes,
            Err(e) => {
                for event in events {
                    result.failed.push((event.id, format!("Invalid group ID: {}", e)));
                }
                return result;
            }
        };
        
        // Get current group state
        let mut current_state: Option<MlsGroupState> = match store
            .get_cached_mls_state(&group_id_bytes, MlsStateType::GroupStateCache)
            .await
            .unwrap_or(None) {
            Some(state_bytes) => {
                match serde_json::from_slice(&state_bytes) {
                    Ok(state) => Some(state),
                    Err(e) => {
                        for event in events {
                            result.failed.push((event.id, format!("Failed to deserialize state: {}", e)));
                        }
                        return result;
                    }
                }
            }
            None => None,
        };
        
        // Process events in order
        for event in events {
            // Check dependencies
            let missing = DependencyResolver::find_missing_dependencies(&event, store).await;
            if !missing.is_empty() {
                result.missing_dependencies.extend(missing);
                result.failed.push((event.id, "Missing dependencies".to_string()));
                continue;
            }
            
            match self.process_single_event(&event, &mut current_state, store).await {
                Ok(Some(message)) => {
                    result.decrypted_messages.push(message);
                    result.successful.push(event.id);
                }
                Ok(None) => {
                    result.successful.push(event.id);
                }
                Err(e) => {
                    result.failed.push((event.id, e));
                }
            }
        }
        
        // Store updated state if changed
        if let Some(state) = current_state {
            // Serialize and store the updated state
            match serde_json::to_vec(&state) {
                Ok(state_bytes) => {
                    if let Err(e) = store.cache_mls_state(
                        &group_id_bytes,
                        MlsStateType::GroupStateCache,
                        state_bytes
                    ).await {
                        // Log error but don't fail the processing
                        eprintln!("Failed to cache updated state: {}", e);
                    }
                }
                Err(e) => {
                    eprintln!("Failed to serialize state: {}", e);
                }
            }
            result.updated_states.push((group_id_bytes, state));
        }
        
        result
    }
    
    /// Process events that don't belong to a group (key packages, etc.)
    async fn process_non_group_events(
        &self,
        events: Vec<Event>,
        store: &UnifiedEventStore,
    ) -> ProcessingResult {
        let mut result = ProcessingResult::new();
        
        for event in events {
            match event.kind {
                Kind::MlsKeyPackage => {
                    // Key packages are just stored, no processing needed
                    result.successful.push(event.id);
                }
                Kind::GiftWrap => {
                    // Try to unwrap gift wrap
                    // For now, just mark gift wraps as processed
                    // TODO: Implement actual gift wrap processing without recursion
                    result.successful.push(event.id);
                }
                _ => {
                    result.failed.push((event.id, format!("Unsupported event kind: {:?}", event.kind)));
                }
            }
        }
        
        result
    }
    
    /// Process a single event
    async fn process_single_event(
        &self,
        event: &Event,
        current_state: &mut Option<MlsGroupState>,
        store: &UnifiedEventStore,
    ) -> Result<Option<DecryptedMessage>, String> {
        match event.kind {
            Kind::MlsWelcome => {
                // Process welcome to establish group state
                let processed = MlsOperations::process_welcome(event, &self.user_keys)?;
                
                // Convert to MlsGroupState
                let new_state = MlsGroupState {
                    group_id: processed.group_id,
                    epoch: processed.epoch,
                    members: processed.members,
                    admin_public_keys: processed.admin_public_keys,
                    relays: processed.relays,
                    last_processed_event: Some(event.id),
                    // Convert exporter secrets to expected format
                    exporter_secrets: processed.exporter_secrets
                        .into_iter()
                        .enumerate()
                        .map(|(i, secret)| (i as u64, secret))
                        .collect(),
                };
                
                *current_state = Some(new_state);
                Ok(None)
            }
            Kind::MlsGroupMessage => {
                // Decrypt message using current state
                let state = current_state.as_ref()
                    .ok_or("No group state available")?;
                
                let decrypted = MlsOperations::decrypt_message(event, state)?;
                
                // Create the message before updating state
                let message = DecryptedMessage {
                    event_id: event.id,
                    group_id: state.group_id.clone(),
                    sender: decrypted.sender.clone(),
                    content: decrypted.content.clone(),
                    timestamp: event.created_at,
                    sequence_number: decrypted.sequence_number,
                };
                
                // Update state after we're done using the old state
                if let Some(updated) = decrypted.updated_state {
                    *current_state = Some(updated);
                }
                
                Ok(Some(message))
            }
            _ => Err(format!("Unexpected event kind in group: {:?}", event.kind))
        }
    }
    
    /// Create a new group
    pub async fn create_group(
        &self,
        name: &str,
        members: Vec<PublicKey>,
        relays: Vec<String>,
        store: &UnifiedEventStore,
    ) -> Result<(Vec<u8>, Vec<Event>), String> {
        let (group_state, welcome_events) = MlsOperations::create_group(
            name,
            members,
            &self.user_keys,
            relays,
        )?;
        
        // Cache the group state
        let state_bytes = serde_json::to_vec(&group_state).map_err(|e| e.to_string())?;
        
        store.cache_mls_state(
            &group_state.group_id,
            MlsStateType::GroupStateCache,
            state_bytes
        ).await.map_err(|e| e.to_string())?;
        
        // Sign the welcome events
        let mut signed_events = Vec::new();
        for unsigned in welcome_events {
            let signed = unsigned.sign_with_keys(&self.user_keys).map_err(|e| e.to_string())?;
            signed_events.push(signed);
        }
        
        Ok((group_state.group_id, signed_events))
    }
    
    /// Send a message to a group
    pub async fn send_message(
        &self,
        group_id: &[u8],
        content: &str,
        store: &UnifiedEventStore,
    ) -> Result<Event, String> {
        // Get current group state
        let state = store
            .get_cached_mls_state(group_id, MlsStateType::GroupStateCache)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("Group not found")?;
        
        let group_state: MlsGroupState = serde_json::from_slice(&state)
            .map_err(|e| format!("Invalid group state: {}", e))?;
        
        // Encrypt the message
        let unsigned = MlsOperations::encrypt_message(content, &group_state, &self.user_keys)?;
        
        // Sign it
        let signed = unsigned.sign_with_keys(&self.user_keys).map_err(|e| e.to_string())?;
        
        Ok(signed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::create_test_event;
    
    #[tokio::test]
    async fn test_process_batch_empty() {
        let keys = Keys::generate();
        let pipeline = ProcessingPipeline::new(keys.clone());
        let (store, _temp_dir) = UnifiedEventStore::new_temp(keys).unwrap();
        
        let result = pipeline.process_batch(vec![], &store).await;
        
        assert!(result.successful.is_empty());
        assert!(result.failed.is_empty());
        assert!(result.decrypted_messages.is_empty());
    }
    
    #[tokio::test]
    async fn test_process_key_package() {
        let keys = Keys::generate();
        let pipeline = ProcessingPipeline::new(keys.clone());
        let (store, _temp_dir) = UnifiedEventStore::new_temp(keys.clone()).unwrap();
        
        let key_package = MlsOperations::generate_key_package(&keys, 30).unwrap()
            .sign_with_keys(&keys).unwrap();
        
        let result = pipeline.process_batch(vec![key_package.clone()], &store).await;
        
        assert_eq!(result.successful.len(), 1);
        assert_eq!(result.successful[0], key_package.id);
        assert!(result.failed.is_empty());
    }
    
    #[tokio::test]
    async fn test_create_and_send_message() {
        let creator = Keys::generate();
        let member = Keys::generate();
        let pipeline = ProcessingPipeline::new(creator.clone());
        let (store, _temp_dir) = UnifiedEventStore::new_temp(creator.clone()).unwrap();
        
        // Create group
        let (group_id, welcomes) = pipeline.create_group(
            "Test Group",
            vec![member.public_key()],
            vec!["wss://relay.example.com".to_string()],
            &store,
        ).await.unwrap();
        
        assert_eq!(welcomes.len(), 1);
        
        // Send message
        let message = pipeline.send_message(
            &group_id,
            "Hello, group!",
            &store,
        ).await.unwrap();
        
        assert_eq!(message.kind, Kind::MlsGroupMessage);
        assert!(message.content.contains("Hello, group!"));
    }
    
    #[tokio::test]
    async fn test_process_welcome_and_message() {
        let keys = Keys::generate();
        let pipeline = ProcessingPipeline::new(keys.clone());
        let (store, _temp_dir) = UnifiedEventStore::new_temp(keys.clone()).unwrap();
        
        // Create a welcome event
        let mut welcome = create_test_event("w1", Kind::MlsWelcome);
        let group_id_hex = "abcdef123456";
        welcome.tags.push(Tag::hashtag(group_id_hex));
        welcome.tags.push(Tag::public_key(keys.public_key()));
        
        // Process welcome
        let result = pipeline.process_batch(vec![welcome.clone()], &store).await;
        assert_eq!(result.successful.len(), 1);
        assert_eq!(result.updated_states.len(), 1);
        
        // Cache the state for next test
        let (group_id_bytes, state) = &result.updated_states[0];
        store.cache_mls_state(
            group_id_bytes,
            MlsStateType::GroupStateCache,
            serde_json::to_vec(&state).unwrap()
        ).await.unwrap();
        
        // Create a message for the group
        let mut message = create_test_event("m1", Kind::MlsGroupMessage);
        message.tags.push(Tag::hashtag(group_id_hex));
        message.content = "Test message".to_string();
        
        // Process message
        let result2 = pipeline.process_batch(vec![message], &store).await;
        assert_eq!(result2.successful.len(), 1);
        assert_eq!(result2.decrypted_messages.len(), 1);
        assert_eq!(result2.decrypted_messages[0].content, "Test message");
    }
}