//! Welcome message types and processing state tracking
//! 
//! Based on Whitenoise patterns for structured welcome handling and error tracking

use std::time::{SystemTime, UNIX_EPOCH};
use nostr::EventId;
use openmls::prelude::StagedWelcome;
use crate::{Error, NostrGroupDataExtension};

/// Timestamp type for processed welcome tracking
#[derive(Debug, Clone, Copy)]
pub struct Timestamp(u64);

impl Timestamp {
    /// Create a timestamp for the current time
    pub fn now() -> Self {
        Self(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs()
        )
    }
    
    /// Get the timestamp as seconds since epoch
    pub fn as_secs(&self) -> u64 {
        self.0
    }
}

/// State of a processed welcome message
#[derive(Debug, Clone)]
pub enum ProcessedWelcomeState {
    /// Processing succeeded
    Success,
    /// Processing failed
    Failed,
}

/// Record of a welcome processing attempt
/// This mirrors Whitenoise's ProcessedWelcome for debugging
#[derive(Debug, Clone)]
pub struct ProcessedWelcome {
    /// ID of the wrapper event containing the welcome
    pub wrapper_event_id: EventId,
    /// ID of the welcome event itself
    pub welcome_event_id: EventId,
    /// When this processing attempt occurred
    pub processed_at: Timestamp,
    /// Whether processing succeeded or failed
    pub state: ProcessedWelcomeState,
    /// Failure reason if processing failed
    pub failure_reason: Option<String>,
}

/// State of a welcome message
#[derive(Debug, Clone)]
pub enum WelcomeState {
    /// Welcome received but not yet processed
    Pending,
    /// Welcome accepted and user joined group
    Accepted,
    /// Welcome declined by user  
    Declined,
}

/// A welcome message with metadata
#[derive(Debug, Clone)]
pub struct Welcome {
    /// ID of the wrapper event containing the welcome
    pub wrapper_event_id: EventId,
    /// The welcome event itself
    pub event: nostr::UnsignedEvent,
    /// Current state of this welcome
    pub state: WelcomeState,
}

/// Preview of a welcome message before accepting
/// Contains validated staged welcome and group metadata
#[derive(Debug)]
pub struct WelcomePreview {
    /// The staged welcome ready for acceptance
    pub staged_welcome: StagedWelcome,
    /// Nostr group metadata extracted from the welcome
    pub nostr_group_data: NostrGroupDataExtension,
}

/// Result of previewing a welcome message
pub type PreviewResult = Result<WelcomePreview, Error>;

/// In-memory storage for processed welcome tracking
/// In a real implementation, this would persist to storage
#[derive(Debug, Default)]
pub struct ProcessedWelcomeStore {
    /// Map from welcome event ID to processed welcome record
    processed: std::collections::HashMap<EventId, ProcessedWelcome>,
}

impl ProcessedWelcomeStore {
    /// Create a new empty store
    pub fn new() -> Self {
        Self::default()
    }
    
    /// Save a processed welcome record
    pub fn save_processed_welcome(&mut self, processed: ProcessedWelcome) -> Result<(), Error> {
        self.processed.insert(processed.welcome_event_id, processed);
        Ok(())
    }
    
    /// Get a processed welcome record by event ID
    pub fn get_processed_welcome(&self, event_id: &EventId) -> Option<&ProcessedWelcome> {
        self.processed.get(event_id)
    }
    
    /// Check if a welcome has been processed
    pub fn is_processed(&self, event_id: &EventId) -> bool {
        self.processed.contains_key(event_id)
    }
    
    /// Get all failed processing attempts for debugging
    pub fn get_failed_attempts(&self) -> Vec<&ProcessedWelcome> {
        self.processed
            .values()
            .filter(|p| matches!(p.state, ProcessedWelcomeState::Failed))
            .collect()
    }
}