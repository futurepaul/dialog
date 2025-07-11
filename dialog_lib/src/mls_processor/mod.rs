//! MLS Processor Module
//! 
//! TODO: This module contains legacy complexity and should be significantly
//! simplified to use dialog_mls ergonomically rather than maintaining
//! compatibility layers. Most of this can be replaced with direct MlsService usage.

pub mod dependency_resolver;
pub mod operations;
pub mod pipeline;

use nostr_sdk::prelude::*;
use crate::GroupId;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use std::sync::Arc;

use crate::unified_store::{UnifiedEventStore, MlsStateType};
use dialog_mls::MlsGroupState;

// Re-export for convenience
pub use self::pipeline::ProcessingResult;
pub use self::dependency_resolver::DependencyResolver;
pub use self::operations::MlsOperations;
pub use self::pipeline::ProcessingPipeline;

#[derive(Debug, Error)]
pub enum ProcessorError {
    #[error("MLS error: {0}")]
    Mls(String),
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
pub struct ProcessingError {
    pub event_id: EventId,
    pub error: String,
}

pub struct MlsProcessor {
    keys: Keys,
    client: Client,
    pipeline: ProcessingPipeline,
}

impl MlsProcessor {
    pub async fn new(keys: Keys, client: Client) -> Result<Self> {
        let pipeline = pipeline::ProcessingPipeline::new(keys.clone());
        Ok(Self {
            keys,
            client,
            pipeline,
        })
    }
    
    pub fn set_mls_service(&mut self, mls_service: Arc<crate::mls_service::MlsService>) {
        self.pipeline.set_mls_service(mls_service);
    }

    pub async fn process_events(
        &self,
        events: Vec<Event>,
        store: &UnifiedEventStore,
    ) -> ProcessingResult {
        // Use the new pipeline for processing
        let pipeline_result = self.pipeline.process_batch(events, store).await;
        
        // Store updated states
        for (group_id, state) in &pipeline_result.updated_states {
            if let Ok(state_bytes) = serde_json::to_vec(&state) {
                let _ = store.cache_mls_state(
                    group_id,
                    MlsStateType::GroupStateCache,
                    state_bytes
                ).await;
            }
        }
        
        pipeline_result
    }

    // TODO: Remove this legacy compatibility method in favor of ergonomic dialog_mls usage
    #[deprecated(note = "Use MlsService directly for ergonomic dialog_mls operations")]
    pub async fn process_events_with_state(
        &self,
        _events: Vec<Event>,
        _cached_state: Option<MlsGroupState>,
    ) -> ProcessingResult {
        // Stub implementation - this legacy compatibility layer should be removed
        // in favor of using MlsService directly with dialog_mls ergonomic APIs
        ProcessingResult::new()
    }

    pub async fn create_group(
        &self,
        name: &str,
        members: Vec<PublicKey>,
        store: &UnifiedEventStore,
    ) -> Result<(GroupId, Vec<Event>)> {
        // Get relay URLs from the client
        let relays = self.client.relays()
            .await
            .into_iter()
            .map(|(url, _)| url.to_string())
            .collect();
        
        let (group_id_bytes, events) = self.pipeline.create_group(
            name,
            members,
            relays,
            store,
        ).await.map_err(|e| ProcessorError::Processing(e))?;
        
        // group_id_bytes is already our GroupId type (Vec<u8>)
        let group_id = group_id_bytes;
        
        Ok((group_id, events))
    }
    
    pub async fn send_message(
        &self,
        group_id: &GroupId,
        content: &str,
        store: &UnifiedEventStore,
    ) -> Result<Event> {
        self.pipeline.send_message(
            &group_id,
            content,
            store,
        ).await.map_err(|e| ProcessorError::Processing(e))
    }

    /// Get missing dependencies for a set of events
    pub async fn find_missing_dependencies(
        &self,
        events: Vec<Event>,
        store: &UnifiedEventStore,
    ) -> Vec<Filter> {
        let mut all_filters = Vec::new();
        
        for event in events {
            let filters = dependency_resolver::DependencyResolver::find_missing_dependencies(&event, store).await;
            all_filters.extend(filters);
        }
        
        // De-duplicate filters
        all_filters.dedup();
        all_filters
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
    
    pub fn set_mls_service(&mut self, mls_service: Arc<crate::mls_service::MlsService>) {
        self.processor.set_mls_service(mls_service);
    }

    pub fn get_processor(&self) -> &MlsProcessor {
        &self.processor
    }

    pub async fn list_groups(&self) -> Result<Vec<GroupId>> {
        // TODO: Implement actual group listing
        Ok(Vec::new())
    }
    
    pub async fn publish_key_packages(&self, _count: usize) -> Result<Vec<Event>> {
        // TODO: Implement key package publishing with dialog_mls
        // This will be handled by the MlsService
        Ok(Vec::new())
    }
}