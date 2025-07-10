use nostr_sdk::prelude::*;
use nostr_mls::prelude::GroupId;
use nostr_mls::Error as NostrMlsError;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use thiserror::Error;

use crate::unified_store::{DecryptedMessage, MlsGroupState};

#[derive(Debug, Error)]
pub enum ProcessorError {
    #[error("MLS error: {0}")]
    Mls(#[from] NostrMlsError),
    #[error("Invalid event: {0}")]
    InvalidEvent(String),
    #[error("Group not found: {0}")]
    GroupNotFound(String),
    #[error("Processing error: {0}")]
    Processing(String),
    #[error("Nostr error: {0}")]
    Nostr(String),
}

type Result<T> = std::result::Result<T, ProcessorError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessingResult {
    pub decrypted_messages: Vec<DecryptedMessage>,
    pub new_state: Option<MlsGroupState>,
    pub errors: Vec<ProcessingError>,
    pub processed_events: HashSet<EventId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessingError {
    pub event_id: EventId,
    pub error: String,
}

impl ProcessingResult {
    pub fn new() -> Self {
        Self {
            decrypted_messages: Vec::new(),
            new_state: None,
            errors: Vec::new(),
            processed_events: HashSet::new(),
        }
    }

    pub fn add_message(&mut self, message: DecryptedMessage) {
        self.decrypted_messages.push(message);
    }

    pub fn add_error(&mut self, event_id: EventId, error: String) {
        self.errors.push(ProcessingError { event_id, error });
    }

    pub fn mark_processed(&mut self, event_id: EventId) {
        self.processed_events.insert(event_id);
    }
}

pub struct MlsProcessor {
    keys: Keys,
    client: Client,
}

impl MlsProcessor {
    pub async fn new(keys: Keys, client: Client) -> Result<Self> {
        Ok(Self {
            keys,
            client,
        })
    }

    pub async fn process_events(
        &self,
        events: Vec<Event>,
        cached_state: Option<MlsGroupState>,
    ) -> ProcessingResult {
        let mut result = ProcessingResult::new();
        let mut state = cached_state.unwrap_or_else(|| MlsGroupState {
            group_id: Vec::new(),
            epoch: 0,
            members: Vec::new(),
            admin_public_keys: Vec::new(),
            relays: Vec::new(),
            last_processed_event: None,
            exporter_secrets: Vec::new(),
        });

        let sorted_events = self.sort_events_by_dependency(events);

        for event in sorted_events {
            if result.processed_events.contains(&event.id) {
                continue;
            }

            match self.process_single_event(&mut state, &event).await {
                Ok(output) => {
                    result.mark_processed(event.id);
                    if let Some(message) = output {
                        result.add_message(message);
                    }
                    state.last_processed_event = Some(event.id);
                }
                Err(e) => {
                    result.add_error(event.id, e.to_string());
                }
            }
        }

        result.new_state = Some(state);
        result
    }

    async fn process_single_event(
        &self,
        state: &mut MlsGroupState,
        event: &Event,
    ) -> Result<Option<DecryptedMessage>> {
        match event.kind() {
            Kind::MlsWelcome => {
                self.process_welcome(state, event).await?;
                Ok(None)
            }
            Kind::MlsGroupMessage => {
                self.process_group_message(state, event).await
            }
            Kind::MlsKeyPackage => {
                Ok(None)
            }
            Kind::GiftWrap => {
                self.process_gift_wrap(state, event).await
            }
            _ => Err(ProcessorError::InvalidEvent(format!(
                "Unsupported event kind: {:?}",
                event.kind()
            ))),
        }
    }

    async fn process_welcome(
        &self,
        state: &mut MlsGroupState,
        event: &Event,
    ) -> Result<()> {
        // TODO: Implement actual welcome processing
        // For now, just extract basic info from the event
        
        // Extract group ID from event tags
        if let Some(group_id_hex) = event.tags
            .iter()
            .find(|tag| tag.as_standardized() == Some(TagStandard::Hashtag))
            .and_then(|tag| tag.content())
        {
            state.group_id = hex::decode(group_id_hex)
                .map_err(|e| ProcessorError::Nostr(e.to_string()))?;
        }
        
        state.epoch = 0;
        
        // Extract relay information from event tags
        if let Some(relay_url) = event.tags
            .iter()
            .find(|tag| tag.as_standardized() == Some(TagStandard::Relay))
            .and_then(|tag| tag.content())
        {
            if !state.relays.contains(&relay_url.to_string()) {
                state.relays.push(relay_url.to_string());
            }
        }

        Ok(())
    }

    async fn process_group_message(
        &self,
        state: &mut MlsGroupState,
        event: &Event,
    ) -> Result<Option<DecryptedMessage>> {
        // TODO: Implement actual MLS message decryption
        // For now, just return a placeholder
        
        // Extract group ID from event tags
        let group_id_hex = event.tags
            .iter()
            .find(|tag| tag.as_standardized() == Some(TagStandard::Hashtag))
            .and_then(|tag| tag.content())
            .ok_or_else(|| ProcessorError::InvalidEvent("No group ID in message".to_string()))?;
        
        let group_id = hex::decode(group_id_hex)
            .map_err(|e| ProcessorError::Nostr(e.to_string()))?;
        
        // For demo purposes, treat the content as the message
        let decrypted = DecryptedMessage {
            event_id: event.id,
            group_id: state.group_id.clone(),
            sender: event.pubkey.to_string(),
            content: event.content.clone(),
            timestamp: event.created_at,
            sequence_number: state.epoch,
        };
        
        // Update state epoch
        state.epoch += 1;
        
        Ok(Some(decrypted))
    }

    async fn process_gift_wrap(
        &self,
        state: &mut MlsGroupState,
        event: &Event,
    ) -> Result<Option<DecryptedMessage>> {
        // TODO: Implement gift wrap processing
        // For now, just return None
        Ok(None)
    }

    pub async fn create_group(
        &self,
        name: &str,
        members: Vec<PublicKey>,
    ) -> Result<(GroupId, Vec<Event>)> {
        // TODO: Implement actual group creation
        // For now, return a dummy group ID and empty welcome events
        let group_id = GroupId::from_slice(&[0u8; 32]);
        Ok((group_id, Vec::new()))
    }
    
    pub async fn send_message(
        &self,
        group_id: &GroupId,
        content: &str,
    ) -> Result<Event> {
        // TODO: Implement actual MLS message encryption
        // For now, just create a plain event
        let event = EventBuilder::new(Kind::MlsGroupMessage, content)
            .tag(Tag::hashtag(hex::encode(group_id.as_slice())))
            .sign_with_keys(&self.keys)
            .map_err(|e| ProcessorError::Nostr(e.to_string()))?;
        
        Ok(event)
    }

    fn sort_events_by_dependency(&self, mut events: Vec<Event>) -> Vec<Event> {
        events.sort_by(|a, b| {
            let a_priority = match a.kind() {
                Kind::MlsKeyPackage => 0,
                Kind::MlsWelcome => 1,
                Kind::GiftWrap => 2,
                Kind::MlsGroupMessage => 3,
                _ => 4,
            };
            
            let b_priority = match b.kind() {
                Kind::MlsKeyPackage => 0,
                Kind::MlsWelcome => 1,
                Kind::GiftWrap => 2,
                Kind::MlsGroupMessage => 3,
                _ => 4,
            };

            a_priority.cmp(&b_priority)
                .then_with(|| a.created_at.cmp(&b.created_at))
        });

        events
    }
}

pub struct MlsGroupManager {
    processor: MlsProcessor,
}

impl MlsGroupManager {
    pub async fn new(keys: Keys, client: Client) -> Result<Self> {
        Ok(Self {
            processor: MlsProcessor::new(keys, client).await?,
        })
    }

    pub fn get_processor(&self) -> &MlsProcessor {
        &self.processor
    }

    pub async fn list_groups(&self) -> Result<Vec<GroupId>> {
        // TODO: Implement actual group listing
        Ok(Vec::new())
    }
    
    pub async fn publish_key_packages(&self, count: usize) -> Result<Vec<Event>> {
        // TODO: Implement actual key package creation
        // For now, create dummy key package events
        let mut events = Vec::new();
        
        for i in 0..count {
            let content = format!("key_package_{}", i);
            let event = EventBuilder::new(Kind::MlsKeyPackage, content)
                .sign_with_keys(&self.processor.keys)
                .map_err(|e| ProcessorError::Nostr(e.to_string()))?;
            events.push(event);
        }
        
        Ok(events)
    }
}