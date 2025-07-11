pub mod types;
pub mod errors;
pub mod service;
pub mod config;
pub mod unified_store;
// pub mod mls_processor; // Temporarily disabled for compilation
// pub mod unified_service; // Temporarily disabled for compilation
pub mod mls_events;
pub mod mls_service;

#[cfg(test)]
mod test_utils;

// Re-export commonly used types
pub use types::*;
pub use errors::*;
pub use service::MlsService;
// pub use unified_service::UnifiedMlsService; // Temporarily disabled
pub use config::DialogConfig;

// Re-export unified store types
pub use unified_store::{UnifiedEventStore, MlsStateType};

// Re-export core types from nostr crate
pub use nostr::{PublicKey, Keys};

// Re-export GroupId type alias
pub type GroupId = Vec<u8>;

// Re-export nostr utilities
pub use nostr::nips::nip19::ToBech32;

// Re-export hex utilities
pub use hex;

// use std::sync::Arc; // Temporarily not needed

/// Main interface for the dialog library
#[derive(Debug)]
pub struct DialogLib {
    // service: Arc<dyn MlsService>, // Temporarily disabled
}

/*
impl DialogLib {
    /// Create a new DialogLib instance with generated keys
    pub async fn new() -> Result<Self> {
        let keys = Keys::generate();
        let config = DialogConfig::new();
        let relay_url = config.relay_urls.first()
            .ok_or_else(|| DialogError::General("No relay URLs configured".into()))?
            .clone();
        let service: Arc<dyn MlsService> = Arc::new(
            UnifiedMlsService::new(keys, relay_url).await?
        );
        Ok(Self { service })
    }
    
    /// Create a new DialogLib instance with specific keys
    pub async fn new_with_keys(keys: Keys) -> Result<Self> {
        let config = DialogConfig::new();
        let relay_url = config.relay_urls.first()
            .ok_or_else(|| DialogError::General("No relay URLs configured".into()))?
            .clone();
        let service: Arc<dyn MlsService> = Arc::new(
            UnifiedMlsService::new(keys, relay_url).await?
        );
        Ok(Self { service })
    }
    
    /// Create a new DialogLib instance with custom relay URL
    pub async fn new_with_relay(relay_url: impl Into<String>) -> Result<Self> {
        let keys = Keys::generate();
        let service: Arc<dyn MlsService> = Arc::new(
            UnifiedMlsService::new(keys, relay_url.into()).await?
        );
        Ok(Self { service })
    }
    
    /// Create a new DialogLib instance with specific keys and relay URL
    pub async fn new_with_keys_and_relay(keys: Keys, relay_url: impl Into<String>) -> Result<Self> {
        let service: Arc<dyn MlsService> = Arc::new(
            UnifiedMlsService::new(keys, relay_url.into()).await?
        );
        Ok(Self { service })
    }
    
    /// Create a new DialogLib instance with persistent storage
    pub async fn new_with_storage(keys: Keys, relay_url: impl Into<String>, storage_path: impl AsRef<std::path::Path>) -> Result<Self> {
        let service: Arc<dyn MlsService> = Arc::new(
            UnifiedMlsService::new_with_storage(keys, relay_url.into(), storage_path).await?
        );
        Ok(Self { service })
    }
    
    
    /// Get all contacts
    pub async fn get_contacts(&self) -> Result<Vec<Contact>> {
        self.service.get_contacts().await
    }
    
    /// Get all conversations
    pub async fn get_conversations(&self) -> Result<Vec<Conversation>> {
        self.service.get_conversations().await
    }
    
    /// Get connection status
    pub async fn get_connection_status(&self) -> Result<ConnectionStatus> {
        self.service.get_connection_status().await
    }
    
    /// Send a message to a conversation
    pub async fn send_message(&self, group_id: &[u8], content: &str) -> Result<()> {
        self.service.send_message(group_id, content).await
    }
    
    /// Create a new conversation
    pub async fn create_conversation(&self, name: &str, participants: Vec<PublicKey>) -> Result<String> {
        self.service.create_conversation(name, participants).await
    }
    
    /// Add a contact
    pub async fn add_contact(&self, pubkey: &str) -> Result<()> {
        self.service.add_contact(pubkey).await
    }
    
    /// Switch to a conversation
    pub async fn switch_conversation(&self, conversation_id: &str) -> Result<()> {
        self.service.switch_conversation(conversation_id).await
    }
    
    /// Get the active conversation ID
    pub async fn get_active_conversation(&self) -> Result<Option<String>> {
        self.service.get_active_conversation().await
    }
    
    /// Get the number of pending invites
    pub async fn get_pending_invites_count(&self) -> Result<usize> {
        self.service.get_pending_invites_count().await
    }
    
    /// Toggle connection status
    pub async fn toggle_connection(&self) -> Result<ConnectionStatus> {
        self.service.toggle_connection().await
    }
    
    /// Get access to the underlying service (for advanced operations)
    pub fn service(&self) -> &Arc<dyn MlsService> {
        &self.service
    }
    
    
    /// Get the user's own public key
    pub async fn get_own_pubkey(&self) -> Result<PublicKey> {
        self.service.get_own_pubkey().await
    }
    
    /// Load a user's profile from the relay
    pub async fn load_profile(&self, pubkey: &PublicKey) -> Result<Option<Profile>> {
        self.service.load_profile(pubkey).await
    }
    
    /// Publish our profile to the relay
    pub async fn publish_profile(&self, profile: &Profile) -> Result<()> {
        self.service.publish_profile(profile).await
    }
    
    /// Publish a simple profile with just a display name
    pub async fn publish_simple_profile(&self, name: &str) -> Result<()> {
        let profile = Profile::with_name(name);
        self.service.publish_profile(&profile).await
    }
    
    /// Connect to the relay
    pub async fn connect(&self) -> Result<()> {
        // We need to access the concrete service, not the trait
        if let Some(unified_service) = self.service.as_any().downcast_ref::<UnifiedMlsService>() {
            unified_service.connect().await
        } else {
            Err(DialogError::General("Service does not support connection".into()))
        }
    }
    
    /// Get the relay URL
    pub async fn get_relay_url(&self) -> Result<String> {
        self.service.get_relay_url().await
    }

    /// Publish key packages to the relay
    /// Returns the event IDs of the published key packages for observability
    pub async fn publish_key_packages(&self) -> Result<Vec<String>> {
        self.service.publish_key_packages().await
    }

    /// List pending group invites
    pub async fn list_pending_invites(&self) -> Result<InviteListResult> {
        self.service.list_pending_invites().await
    }

    /// Accept a group invite
    pub async fn accept_invite(&self, group_id: &str) -> Result<()> {
        self.service.accept_invite(group_id).await
    }

    /// Fetch and process group events (for synchronization)
    pub async fn fetch_and_process_group_events(&self, group_id: &GroupId) -> Result<()> {
        self.service.fetch_and_process_group_events(group_id).await
    }

    /// Fetch messages for a conversation
    pub async fn fetch_messages(&self, group_id: &GroupId) -> Result<MessageFetchResult> {
        self.service.fetch_messages(group_id).await
    }

    /// Subscribe to real-time updates for all groups
    pub async fn subscribe_to_groups(&self, ui_sender: tokio::sync::mpsc::Sender<UiUpdate>) -> Result<()> {
        self.service.subscribe_to_groups(ui_sender).await
    }
}
*/
