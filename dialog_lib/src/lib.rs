pub mod types;
pub mod errors;
pub mod service;
pub mod config;
pub mod debug;
pub mod unified_store;
pub mod mls_events;
pub mod mls_events_extended;
pub mod mls; // New consolidated MLS module
pub mod mls_service; // Renamed from mls_service_sqlite
pub mod mls_service_init;
pub mod storage_debug;
pub mod event_kinds;
pub mod relay_sync;

#[cfg(test)]
mod test_utils;

#[cfg(test)]
mod tests;

// Re-export commonly used types
pub use types::*;
pub use errors::*;
pub use config::DialogConfig;
use mls_service::MlsService;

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

use std::sync::Arc;
use std::path::{Path, PathBuf};
use nostr_sdk::Client;
use nostr::{Tag, TagKind, EventBuilder, Kind, Filter, Metadata, SingleLetterTag};
use tokio::sync::{mpsc, RwLock, Mutex};
use std::time::Duration;
use home::home_dir;
use chrono;

/// Main interface for the dialog library
pub struct DialogLib {
    mls_service: Arc<MlsService>,
    keys: Keys,
    client: Arc<Client>,
    relay_url: String,
    connection_status: Arc<RwLock<ConnectionStatus>>,
    active_conversation: Arc<RwLock<Option<String>>>,
    contacts: Arc<RwLock<Vec<Contact>>>,
    conversations: Arc<RwLock<Vec<Conversation>>>,
    pending_invites: Arc<RwLock<Vec<PendingInvite>>>,
    subscription_handle: Arc<Mutex<Option<tokio::task::JoinHandle<()>>>>,
    store: Arc<UnifiedEventStore>,
}

impl DialogLib {
    /// Create a new DialogLib instance with a custom MLS backend
    pub async fn new_with_backend(
        mls_service: Arc<MlsService>,
        keys: Keys,
        relay_url: String,
        store: Arc<UnifiedEventStore>,
    ) -> Result<Self> {
        Self::new_internal_with_backend(mls_service, keys, relay_url, store).await
    }
    
    /// Create a new DialogLib instance with generated keys (legacy - creates memory backend)
    pub async fn new() -> Result<Self> {
        let keys = Keys::generate();
        let config = DialogConfig::new();
        let relay_url = config.relay_urls.first()
            .ok_or_else(|| DialogError::General("No relay URLs configured".into()))?
            .clone();
        
        Self::new_internal(keys, relay_url, None).await
    }
    
    /// Create a new DialogLib instance with specific keys (legacy - creates memory backend)
    pub async fn new_with_keys(keys: Keys) -> Result<Self> {
        let config = DialogConfig::new();
        let relay_url = config.relay_urls.first()
            .ok_or_else(|| DialogError::General("No relay URLs configured".into()))?
            .clone();
        
        Self::new_internal(keys, relay_url, None).await
    }
    
    /// Create a new DialogLib instance with persistent storage (legacy - creates memory backend)
    pub async fn new_with_storage(keys: Keys, relay_url: impl Into<String>, storage_path: impl AsRef<Path>) -> Result<Self> {
        Self::new_internal(keys, relay_url.into(), Some(storage_path.as_ref().to_path_buf())).await
    }
    
    /// Internal constructor
    async fn new_internal(keys: Keys, relay_url: String, storage_path: Option<PathBuf>) -> Result<Self> {
        // Clone storage_path for later use
        let storage_path_cloned = storage_path.clone();
        // Create storage - either ephemeral or persistent
        let store = if let Some(path) = storage_path {
            // Create directory if it doesn't exist
            std::fs::create_dir_all(&path)
                .map_err(|e| DialogError::General(format!("Failed to create storage directory: {}", e)))?;
            
            UnifiedEventStore::new(&path, keys.clone())
                .map_err(|e| DialogError::General(format!("Failed to create event store: {}", e)))?
        } else {
            // Use in-memory storage
            UnifiedEventStore::new_in_memory(keys.clone())
                .map_err(|e| DialogError::General(format!("Failed to create in-memory event store: {}", e)))?
        };
        
        let store = Arc::new(store);
        
        // Create MLS service (SQLite only now)
        // Use per-identity database path
        let mls_db_path = if let Some(ref path) = storage_path_cloned {
            path.join(format!("mls_{}.db", keys.public_key().to_hex()))
        } else {
            // Use temp directory for in-memory event store cases
            std::env::temp_dir().join(format!("dialog_mls_{}.db", keys.public_key().to_hex()))
        };
        let mls_service = Arc::new(
            mls_service::MlsService::new_with_restoration(store.clone(), keys.clone(), mls_db_path).await
                .map_err(|e| DialogError::General(format!("Failed to create MLS service: {}", e)))?
        );
        
        // Create nostr client
        debug_log!("DialogLib: Creating client for relay: {}", relay_url);
        let client = Client::new(keys.clone());
        
        debug_log!("DialogLib: Adding relay: {}", relay_url);
        client.add_relay(&relay_url).await
            .map_err(|e| DialogError::General(format!("Failed to add relay: {}", e)))?;
        
        // Connect to the relay
        debug_log!("DialogLib: Connecting to relay...");
        client.connect().await;
        debug_log!("DialogLib: Waiting for connection to establish...");
        client.wait_for_connection(Duration::from_secs(2)).await;
        
        // Verify connection
        let relays = client.relays().await;
        debug_log!("DialogLib: After connect, have {} relays", relays.len());
        for (url, info) in &relays {
            debug_log!("DialogLib: - {} (status: {:?})", url, info.status());
        }
        
        // Load contacts from storage
        debug_log!("DialogLib: Loading contacts from storage...");
        let stored_contacts = store.load_contacts().await
            .unwrap_or_else(|e| {
                debug_log!("DialogLib: Failed to load contacts: {}", e);
                Vec::new()
            });
        debug_log!("DialogLib: Loaded {} contacts from storage", stored_contacts.len());
        
        Ok(Self {
            mls_service,
            keys,
            client: Arc::new(client),
            relay_url,
            connection_status: Arc::new(RwLock::new(ConnectionStatus::Disconnected)),
            active_conversation: Arc::new(RwLock::new(None)),
            contacts: Arc::new(RwLock::new(stored_contacts)),
            conversations: Arc::new(RwLock::new(Vec::new())),
            pending_invites: Arc::new(RwLock::new(Vec::new())),
            subscription_handle: Arc::new(Mutex::new(None)),
            store: store.clone(),
        })
    }
    
    /// Internal constructor with custom backend
    async fn new_internal_with_backend(
        mls_service: Arc<MlsService>,
        keys: Keys,
        relay_url: String,
        store: Arc<UnifiedEventStore>,
    ) -> Result<Self> {
        // Create nostr client
        debug_log!("DialogLib: Creating client for relay: {}", relay_url);
        let client = Client::new(keys.clone());
        
        debug_log!("DialogLib: Adding relay: {}", relay_url);
        client.add_relay(&relay_url).await
            .map_err(|e| DialogError::General(format!("Failed to add relay: {}", e)))?;
        
        // Connect to the relay
        debug_log!("DialogLib: Connecting to relay...");
        client.connect().await;
        debug_log!("DialogLib: Waiting for connection to establish...");
        client.wait_for_connection(Duration::from_secs(2)).await;
        
        // Verify connection
        let relays = client.relays().await;
        debug_log!("DialogLib: After connect, have {} relays", relays.len());
        for (url, info) in &relays {
            debug_log!("DialogLib: - {} (status: {:?})", url, info.status());
        }
        
        // Load contacts from storage
        debug_log!("DialogLib: Loading contacts from storage...");
        let stored_contacts = store.load_contacts().await
            .unwrap_or_else(|e| {
                debug_log!("DialogLib: Failed to load contacts: {}", e);
                Vec::new()
            });
        debug_log!("DialogLib: Loaded {} contacts from storage", stored_contacts.len());
        
        Ok(Self {
            mls_service,
            keys,
            client: Arc::new(client),
            relay_url,
            connection_status: Arc::new(RwLock::new(ConnectionStatus::Disconnected)),
            active_conversation: Arc::new(RwLock::new(None)),
            contacts: Arc::new(RwLock::new(stored_contacts)),
            conversations: Arc::new(RwLock::new(Vec::new())),
            pending_invites: Arc::new(RwLock::new(Vec::new())),
            subscription_handle: Arc::new(Mutex::new(None)),
            store,
        })
    }
    
    /// Get a reference to the underlying store
    pub fn store(&self) -> &Arc<UnifiedEventStore> {
        &self.store
    }
    
    /// Get all contacts
    pub async fn get_contacts(&self) -> Result<Vec<Contact>> {
        Ok(self.contacts.read().await.clone())
    }
    
    /// Add a contact
    pub async fn add_contact(&self, pubkey: &str) -> Result<()> {
        let pk = PublicKey::parse(pubkey)
            .map_err(|e| DialogError::General(format!("Invalid public key: {}", e)))?;
        
        let mut contacts = self.contacts.write().await;
        
        // Check if already exists
        if contacts.iter().any(|c| c.pubkey == pk) {
            return Ok(());
        }
        
        // Load profile from relay if connected
        let profile = if *self.connection_status.read().await == ConnectionStatus::Connected {
            self.load_profile(&pk).await.ok().flatten()
        } else {
            None
        };
        
        let contact = Contact {
            pubkey: pk,
            name: profile.as_ref().and_then(|p| p.display_name.clone()),
            profile,
        };
        
        contacts.push(contact);
        
        // Save contacts to storage
        debug_log!("DialogLib: Saving {} contacts to storage", contacts.len());
        if let Err(e) = self.store.store_contacts(&contacts).await {
            debug_log!("DialogLib: Failed to save contacts: {}", e);
            // Don't fail the operation if storage fails
        }
        
        Ok(())
    }

    /// Remove a contact
    pub async fn remove_contact(&self, pubkey: &str) -> Result<()> {
        let pk = PublicKey::parse(pubkey)
            .map_err(|e| DialogError::General(format!("Invalid public key: {}", e)))?;
        
        let mut contacts = self.contacts.write().await;
        
        // Find and remove the contact
        let initial_len = contacts.len();
        contacts.retain(|c| c.pubkey != pk);
        
        // Only save if something was actually removed
        if contacts.len() < initial_len {
            // Save contacts to storage
            debug_log!("DialogLib: Saving {} contacts to storage after removal", contacts.len());
            if let Err(e) = self.store.store_contacts(&contacts).await {
                debug_log!("DialogLib: Failed to save contacts: {}", e);
                // Don't fail the operation if storage fails
            }
        }
        
        Ok(())
    }
    
    /// Get all conversations
    pub async fn get_conversations(&self) -> Result<Vec<Conversation>> {
        let mut conversations = Vec::new();
        
        // Get all groups from MLS service
        let group_states = self.mls_service.list_groups().await?;
        
        for group_state in group_states {
            // For now, we'll create basic conversation info
            // Get group metadata to have proper name and Nostr group ID
            let (name, id) = match self.mls_service.get_group_metadata(&group_state.group_id).await {
                Ok(metadata) => {
                    // Use the Nostr group ID (32 bytes) from the extension
                    (metadata.name().to_string(), hex::encode(&metadata.nostr_group_id))
                },
                Err(_) => {
                    // Fallback if metadata fetch fails
                    let mls_id_hex = hex::encode(&group_state.group_id);
                    (format!("Group {}", &mls_id_hex[..8]), mls_id_hex)
                }
            };
            
            let conversation = Conversation {
                id,
                name,
                participants: vec![], // TODO: Extract from group state
                last_message: None, // TODO: Implement last message fetching
                unread_count: 0,   // TODO: Implement unread tracking
            };
            
            conversations.push(conversation);
        }
        
        // Update cache
        *self.conversations.write().await = conversations.clone();
        
        Ok(conversations)
    }
    
    /// Get connection status
    pub async fn get_connection_status(&self) -> Result<ConnectionStatus> {
        Ok(*self.connection_status.read().await)
    }
    
    /// Toggle connection
    pub async fn toggle_connection(&self) -> Result<ConnectionStatus> {
        let current = *self.connection_status.read().await;
        
        match current {
            ConnectionStatus::Connected => {
                self.client.disconnect().await;
                *self.connection_status.write().await = ConnectionStatus::Disconnected;
                Ok(ConnectionStatus::Disconnected)
            }
            ConnectionStatus::Disconnected | ConnectionStatus::Connecting => {
                self.client.connect().await;
                self.client.wait_for_connection(Duration::from_secs(2)).await;
                *self.connection_status.write().await = ConnectionStatus::Connected;
                Ok(ConnectionStatus::Connected)
            }
        }
    }
    
    /// Send a message to a conversation
    pub async fn send_message(&self, group_id: &[u8], content: &str) -> Result<()> {
        debug_log!("DialogLib send_message called for group {}", hex::encode(group_id));
        
        // Ensure we're connected before sending
        let connection_status = *self.connection_status.read().await;
        debug_log!("Initial connection status: {:?}", connection_status);
        
        if connection_status != ConnectionStatus::Connected {
            debug_log!("Not connected, attempting to connect...");
            self.toggle_connection().await?;
            
            // Connection is already established by wait_for_connection above
            
            let new_status = *self.connection_status.read().await;
            debug_log!("Connection status after toggle: {:?}", new_status);
            
            if new_status != ConnectionStatus::Connected {
                return Err(DialogError::General("Failed to establish relay connection".to_string()));
            }
        }
        
        // PHASE 3 FLATTENING: Load group state and get signature keypair
        // Previously hidden behind trait abstraction
        let group_state = self.mls_service.load_group(group_id).await?
            .ok_or_else(|| DialogError::General("Group not found".to_string()))?;
        
        // Get the signature keypair that's associated with this group
        let signature_scheme = openmls::prelude::SignatureScheme::try_from(group_state.our_signature_scheme)
            .map_err(|e| DialogError::General(format!("Invalid signature scheme: {:?}", e)))?;
        
        // Access the MLS provider storage to get the keypair
        // NOTE: This is a temporary workaround - in a flattened architecture,
        // we would have direct access to the storage
        let signature_keypair = {
            let mls = self.mls_service.mls.lock().unwrap();
            let provider = mls.provider();
            openmls_basic_credential::SignatureKeyPair::read(
                provider.storage(),
                &group_state.our_signature_public_key,
                signature_scheme
            ).ok_or_else(|| DialogError::General("Failed to load signature keypair for group".to_string()))?
        };
        
        // Send MLS message
        let (_ciphertext, event_id) = self.mls_service.send_message(&group_state, &signature_keypair, content).await?;
        debug_log!("MLS service created event with ID: {}", event_id);
        
        // Publish to relay (we're now connected)
        if *self.connection_status.read().await == ConnectionStatus::Connected {
            // Get the event from storage and send it to the relay
            debug_log!("Attempting to fetch event {} from storage", event_id);
            if let Some(event) = self.store.get_event(event_id).await? {
                debug_log!("Publishing message event {} to relay", event_id);
                debug_log!("  Event kind: {}", event.kind);
                debug_log!("  Event author: {}", event.pubkey);
                debug_log!("  Event tags: {:?}", event.tags);
                
                match self.client.send_event(&event).await {
                    Ok(output) => {
                        debug_log!("Message event {} published successfully", event_id);
                        debug_log!("  Relay output: {:?}", output);
                    }
                    Err(e) => {
                        debug_log!("Failed to publish message event {}: {}", event_id, e);
                        return Err(DialogError::General(format!("Failed to publish message: {}", e)));
                    }
                }
            } else {
                debug_log!("Warning: Message event {} not found in storage after creation", event_id);
            }
        } else {
            debug_log!("Not publishing to relay - not connected");
        }
        
        // Store our own message locally for complete conversation history
        let local_message = crate::unified_store::LocalMessage {
            group_id: group_id.to_vec(),
            sender_pubkey: self.keys.public_key().to_hex(),
            content: content.to_string(),
            timestamp: Self::get_message_timestamp(),
            nostr_event_id: Some(event_id.to_hex()),
        };
        
        if let Err(e) = self.store.store_local_message(local_message).await {
            debug_log!("Warning: Failed to store local message: {}", e);
            // Don't fail the entire send operation if local storage fails
        } else {
            debug_log!("Successfully stored local message for group {}", hex::encode(group_id));
        }
        
        Ok(())
    }
    
    /// Create a new conversation
    pub async fn create_conversation(&self, name: &str, participants: Vec<PublicKey>) -> Result<String> {
        // Create group config
        let config = mls::NostrGroupConfigData {
            name: name.to_string(),
            description: format!("Group chat: {}", name),
            admins: vec![self.keys.public_key()],
            relays: vec![self.relay_url.clone()],
            image_url: None,
            image_key: None,
        };
        
        // PHASE 3 FLATTENING: Generate key package first (required for group creation)
        // Previously hidden behind trait abstraction
        let kp_result = self.mls_service.generate_key_package().await?;
        
        // Create the group
        let result = self.mls_service.create_group(&config, &kp_result).await?;
        let group_id = hex::encode(&result.group_state.group_id);
        
        // Add members if any
        if !participants.is_empty() {
            // Fetch key packages for each participant
            let mut key_packages = Vec::new();
            
            for pubkey in &participants {
                debug_log!("Fetching key packages for user: {}", pubkey.to_hex());
                
                // Fetch key packages from relay
                let filter = nostr::Filter::new()
                    .author(*pubkey)
                    .kind(Kind::Custom(443)) // MLS key package kind
                    .limit(10); // Get up to 10 key packages per user
                
                debug_log!("Sending filter to relay: {:?}", filter);
                
                let events = self.client.fetch_events(filter, Duration::from_secs(30)).await
                    .map_err(|e| DialogError::General(format!("Failed to fetch key packages: {}", e)))?;
                
                debug_log!("Found {} events for user {}", events.len(), pubkey.to_hex());
                
                if let Some(event) = events.first() {
                    // Use the most recent key package
                    debug_log!("Using key package from event ID: {}", event.id);
                    let key_package_data = hex::decode(&event.content)
                        .map_err(|e| DialogError::General(format!("Invalid key package hex: {}", e)))?;
                    key_packages.push((*pubkey, key_package_data));
                } else {
                    debug_log!("No key packages found for user {}", pubkey.to_hex());
                    return Err(DialogError::General(format!(
                        "No key packages found for user {}. They may need to publish key packages first.", 
                        pubkey.to_hex()
                    )));
                }
            }
            
            // TODO: Add members to the group
            // Currently skipped due to cross-session group loading limitations in dialog_mls
            // The group is created successfully but without initial members
        }
        
        // Refresh conversations
        self.get_conversations().await?;
        
        Ok(group_id)
    }
    
    /// Switch to a conversation
    pub async fn switch_conversation(&self, conversation_id: &str) -> Result<()> {
        *self.active_conversation.write().await = Some(conversation_id.to_string());
        Ok(())
    }
    
    /// Get the active conversation ID
    pub async fn get_active_conversation(&self) -> Result<Option<String>> {
        Ok(self.active_conversation.read().await.clone())
    }
    
    /// Get the number of pending invites
    pub async fn get_pending_invites_count(&self) -> Result<usize> {
        Ok(self.pending_invites.read().await.len())
    }
    
    /// Get the user's own public key
    pub async fn get_own_pubkey(&self) -> Result<PublicKey> {
        Ok(self.keys.public_key())
    }
    
    /// Load a user's profile from the relay
    pub async fn load_profile(&self, pubkey: &PublicKey) -> Result<Option<crate::types::Profile>> {
        if *self.connection_status.read().await != ConnectionStatus::Connected {
            return Ok(None);
        }
        
        let filter = nostr::Filter::new()
            .author(*pubkey)
            .kind(nostr::Kind::Metadata);
        
        let events = self.client.fetch_events(filter, Duration::from_secs(30)).await
            .map_err(|e| DialogError::General(format!("Failed to fetch profile: {}", e)))?;
        
        if let Some(event) = events.first() {
            let profile: crate::types::Profile = serde_json::from_str(&event.content)
                .map_err(|e| DialogError::General(format!("Failed to parse profile: {}", e)))?;
            Ok(Some(profile))
        } else {
            Ok(None)
        }
    }
    
    /// Publish our profile to the relay
    pub async fn publish_profile(&self, profile: &crate::types::Profile) -> Result<()> {
        let mut metadata = Metadata::new();
        if let Some(name) = &profile.display_name {
            metadata = metadata.display_name(name);
        }
        if let Some(name) = &profile.name {
            metadata = metadata.name(name);
        }
        if let Some(about) = &profile.about {
            metadata = metadata.about(about);
        }
        if let Some(pic) = &profile.picture {
            if let Ok(url) = nostr::Url::parse(pic) {
                metadata = metadata.picture(url);
            }
        }
        if let Some(banner) = &profile.banner {
            if let Ok(url) = nostr::Url::parse(banner) {
                metadata = metadata.banner(url);
            }
        }
        if let Some(website) = &profile.website {
            if let Ok(url) = nostr::Url::parse(website) {
                metadata = metadata.website(url);
            }
        }
        if let Some(lud16) = &profile.lud16 {
            metadata = metadata.lud16(lud16);
        }
            
        let event = EventBuilder::metadata(&metadata)
            .sign_with_keys(&self.keys)
            .map_err(|e| DialogError::General(format!("Failed to create profile event: {}", e)))?;
        
        self.client.send_event(&event).await
            .map_err(|e| DialogError::General(format!("Failed to publish profile: {}", e)))?;
        
        Ok(())
    }
    
    /// Publish a simple profile with just a display name
    pub async fn publish_simple_profile(&self, name: &str) -> Result<()> {
        let profile = crate::types::Profile::with_name(name);
        self.publish_profile(&profile).await
    }
    
    /// Get the relay URL
    pub async fn get_relay_url(&self) -> Result<String> {
        Ok(self.relay_url.clone())
    }
    
    /// Get the Nostr client for relay operations
    pub fn client(&self) -> &Client {
        &self.client
    }
    
    /// Get the MLS service for direct group operations
    pub fn mls_service(&self) -> &Arc<MlsService> {
        &self.mls_service
    }
    
    /// Publish key packages to the relay
    pub async fn publish_key_packages(&self, count: u32) -> Result<Vec<String>> {
        eprintln!("🟢 DialogLib@{:p} - publish_key_packages called with count: {}", self, count);
        eprintln!("🟢 DialogLib using MLS service: {:p}", &*self.mls_service);
        let mut event_ids = Vec::new();
        
        // Generate multiple key packages
        for i in 0..count {
            debug_log!("🟢 DialogLib - Generating key package {} of {}", i + 1, count);
            let kp_result = self.mls_service.generate_key_package().await?;
            
            // Extract information from the key package for tags
            let key_package = &kp_result.key_package;
            let ciphersuite = key_package.ciphersuite();
            let extensions = key_package.leaf_node().capabilities().extensions();
            
            // Format extensions as a comma-separated string
            let extensions_str = extensions.iter()
                .map(|ext| match ext {
                    openmls::extensions::ExtensionType::RequiredCapabilities => "RequiredCapabilities".to_string(),
                    openmls::extensions::ExtensionType::LastResort => "LastResort".to_string(),
                    openmls::extensions::ExtensionType::RatchetTree => "RatchetTree".to_string(),
                    openmls::extensions::ExtensionType::Unknown(id) => format!("Unknown({})", id),
                    _ => format!("{:?}", ext),
                })
                .collect::<Vec<_>>()
                .join(",");
            
            // Create key package event with all required tags per NIP-EE
            let event = EventBuilder::new(
                Kind::Custom(443),
                hex::encode(&kp_result.serialized_key_package)
            )
            .tags([
                Tag::custom(TagKind::custom("mls_protocol_version"), vec!["1.0".to_string()]),
                Tag::custom(TagKind::custom("mls_ciphersuite"), vec![(ciphersuite as u16).to_string()]),
                Tag::custom(TagKind::custom("mls_extensions"), vec![extensions_str]),
                Tag::custom(TagKind::custom("relays"), vec![self.relay_url.clone()]),
            ])
            .sign_with_keys(&self.keys)
            .map_err(|e| DialogError::General(format!("Failed to create key package event: {}", e)))?;
            
            // Send to relay
            debug_log!("Publishing key package {} to relay", i);
            let output = self.client.send_event(&event).await
                .map_err(|e| {
                    debug_error!("Failed to publish key package: {}", e);
                    DialogError::General(format!("Failed to publish key package: {}", e))
                })?;
            
            debug_log!("Key package {} published with event ID: {}", i, output.id());
            event_ids.push(output.id().to_hex());
        }
        
        Ok(event_ids)
    }
    
    /// List pending group invites
    pub async fn list_pending_invites(&self) -> Result<InviteListResult> {
        debug_log!("Fetching invites for pubkey: {}", self.keys.public_key().to_hex());
        debug_log!("Relay URL: {}", self.relay_url);
        
        // Ensure we're connected
        self.client.connect().await;
        self.client.wait_for_connection(Duration::from_secs(2)).await;
        
        // Fetch welcome messages from relay
        // Note: GiftWrap events are sent to ephemeral pubkeys, so we need to fetch all recent ones
        let filter = nostr::Filter::new()
            .kind(nostr::Kind::GiftWrap); // No time restriction to find all
        
        debug_log!("Using filter - kind: GiftWrap, no time limit");
        
        // Check we're connected to a relay
        let relays = self.client.relays().await;
        debug_log!("Connected to {} relay(s)", relays.len());
        for (url, info) in &relays {
            debug_log!("- {} (status: {:?})", url, info.status());
        }
        
        let events = self.client.fetch_events(filter, Duration::from_secs(30)).await
            .map_err(|e| DialogError::General(format!("Failed to fetch invites: {}", e)))?;
        
        debug_log!("Found {} GiftWrap events", events.len());
        
        let mut invites = Vec::new();
        
        for event in events {
            debug_log!("Processing GiftWrap event {}", event.id);
            
            // Try to decrypt the gift wrap event
            match nostr::nips::nip59::UnwrappedGift::from_gift_wrap(&self.keys, &event).await {
                Ok(unwrapped) => {
                    debug_log!("Successfully unwrapped gift. Rumor kind: {:?}", unwrapped.rumor.kind);
                    
                    // Check if this is a welcome message
                    if unwrapped.rumor.kind == Kind::MlsWelcome {
                        debug_log!("Found welcome message!");
                    // Parse the welcome message content
                    let welcome_data = hex::decode(&unwrapped.rumor.content).ok();
                    
                    // Extract group info from tags
                    let mut group_id = None;
                    let mut group_name = None;
                    let mut member_count = None;
                    
                    debug_log!("Rumor tags: {:?}", unwrapped.rumor.tags);
                    
                    for tag in unwrapped.rumor.tags.iter() {
                        debug_log!("Processing tag: {:?}", tag);
                        
                        if tag.kind() == TagKind::SingleLetter(SingleLetterTag::lowercase(nostr::Alphabet::H)) {
                            let values = tag.as_slice();
                            if values.len() > 1 {
                                group_id = hex::decode(&values[1]).ok();
                            }
                        } else if tag.kind() == TagKind::Custom("group_id".into()) {
                            let values: Vec<&str> = tag.as_slice().iter().skip(1).map(|s| s.as_str()).collect();
                            if !values.is_empty() {
                                group_id = hex::decode(values[0]).ok();
                            }
                        } else if tag.kind() == TagKind::Custom("group_name".into()) {
                            let values: Vec<&str> = tag.as_slice().iter().skip(1).map(|s| s.as_str()).collect();
                            if !values.is_empty() {
                                group_name = Some(values[0].to_string());
                            }
                        } else if tag.kind() == TagKind::Custom("member_count".into()) {
                            let values: Vec<&str> = tag.as_slice().iter().skip(1).map(|s| s.as_str()).collect();
                            if !values.is_empty() {
                                member_count = values[0].parse().ok();
                            }
                        }
                    }
                    
                    debug_log!("group_id: {:?}, welcome_data: {} bytes", 
                        group_id.as_ref().map(|g| hex::encode(g)), 
                        welcome_data.as_ref().map(|w| w.len()).unwrap_or(0));
                    
                    if let (Some(group_id), Some(welcome_data)) = (group_id, welcome_data) {
                        debug_log!("Creating pending invite for group {}", hex::encode(&group_id));
                        invites.push(PendingInvite {
                            group_id,
                            group_name: group_name.unwrap_or_else(|| "Unknown Group".to_string()),
                            inviter: Some(unwrapped.sender),
                            member_count: member_count.unwrap_or(0),
                            timestamp: unwrapped.rumor.created_at.as_u64() as i64,
                            welcome_data,
                        });
                    }
                    } else {
                        debug_log!("Not a welcome message, kind: {:?}", unwrapped.rumor.kind);
                    }
                }
                Err(e) => {
                    debug_log!("Failed to unwrap gift: {}", e);
                }
            }
        }
        
        let total_count = invites.len();
        
        // Update cache
        *self.pending_invites.write().await = invites.clone();
        
        Ok(InviteListResult {
            invites,
            total_count,
        })
    }
    
    /// Accept a group invite
    pub async fn accept_invite(&self, group_id: &str) -> Result<()> {
        debug_log!("🎭 DIALOGLIB: accept_invite called for group: {}", group_id);
        eprintln!("🟢 DialogLib@{:p} using MLS service: {:p}", self, &*self.mls_service);
        
        // Find the invite in our cache
        let invites = self.pending_invites.read().await;
        debug_log!("🔍 DIALOGLIB: Looking for invite in {} cached invites", invites.len());
        
        let group_id_bytes = hex::decode(group_id)
            .map_err(|e| DialogError::General(format!("Invalid group ID hex: {}", e)))?;
        
        let invite = invites.iter()
            .find(|i| i.group_id == group_id_bytes)
            .ok_or_else(|| DialogError::General("Invite not found".into()))?;
        
        debug_log!("✅ DIALOGLIB: Found invite - welcome data: {} bytes", invite.welcome_data.len());
        
        // Process the welcome message
        debug_log!("🎁 DIALOGLIB: Processing welcome message via MlsService...");
        eprintln!("🟢 About to call process_welcome on MLS service: {:p}", &*self.mls_service);
        let _join_result = self.mls_service.process_welcome(&invite.welcome_data).await?;
        debug_log!("✅ DIALOGLIB: Welcome processing completed successfully");
        
        // Remove the invite from pending
        drop(invites);
        let mut invites_mut = self.pending_invites.write().await;
        invites_mut.retain(|i| i.group_id != group_id_bytes);
        
        // Refresh conversations to include the new group
        self.get_conversations().await?;
        
        Ok(())
    }
    
    /// Fetch and process group events
    pub async fn fetch_and_process_group_events(&self, _group_id: &GroupId) -> Result<()> {
        // TODO: Implement group event fetching and processing
        Ok(())
    }
    

    /// Unified message fetching with better deduplication and ordering (Phase 2)
    /// 
    /// This method implements the BETTER_FETCH.md plan for unified message handling:
    /// 1. Load our own sent messages from local storage
    /// 2. Load received messages from local storage  
    /// 3. Fetch messages from relay (if connected)
    /// 4. Deduplicate and sort chronologically
    pub async fn fetch_all_messages(&self, group_id: &GroupId) -> Result<MessageFetchResult> {
        debug_log!("Starting unified message fetch for group: {}", hex::encode(group_id));
        
        let mut all_messages = Vec::new();
        
        // 1. Get our own sent messages
        let own_messages = self.load_own_messages(group_id).await?;
        debug_log!("Found {} own messages", own_messages.len());
        all_messages.extend(own_messages);
        
        // 2. Get messages from others (local storage)
        let received_messages = self.load_received_messages(group_id).await?;
        debug_log!("Found {} received messages", received_messages.len());
        all_messages.extend(received_messages);
        
        // 3. Get messages from relay (if connected)
        if self.is_connected().await {
            let relay_messages = self.fetch_from_relay(group_id).await?;
            debug_log!("Found {} relay messages", relay_messages.len());
            
            // Store relay messages locally for offline access
            for _msg in &relay_messages {
                // Only store if we can create a proper event for it
                // This is handled in fetch_from_relay() method now
            }
            
            all_messages.extend(relay_messages);
        } else {
            debug_log!("Not connected - using only local messages");
        }
        
        // 4. Deduplicate and sort
        let final_messages = self.dedupe_and_sort_messages(all_messages)?;
        debug_log!("Final message count after dedup: {}", final_messages.len());
        
        Ok(MessageFetchResult {
            messages: final_messages,
            has_more: false, // TODO: Implement pagination if needed  
        })
    }
    
    /// Subscribe to real-time updates for all groups (Phase 3 implementation)
    pub async fn subscribe_to_groups(&self, ui_sender: mpsc::Sender<UiUpdate>) -> Result<()> {
        use crate::event_kinds;
        use nostr_sdk::RelayPoolNotification;
        
        // Cancel any existing subscription
        if let Some(handle) = self.subscription_handle.lock().await.take() {
            handle.abort();
        }
        
        debug_log!("Starting real-time subscription for all groups");
        
        // Create subscription for group messages and invites
        let client = self.client.clone();
        let _mls_service = self.mls_service.clone();
        let keys = self.keys.clone();
        
        let handle = tokio::spawn(async move {
            // Subscribe to relevant event kinds
            let filter = Filter::new()
                .kinds(vec![
                    Kind::PrivateDirectMessage,  // Memory backend (4)
                    Kind::Custom(10553),         // SQLite backend  
                    event_kinds::MLS_GROUP_MESSAGE, // Standard MLS kind (445)
                    Kind::GiftWrap,              // Invitations (1059)
                ])
                .since(nostr::Timestamp::now()); // Only new events
                
            debug_log!("Subscribing with filter: kinds=[4, 10553, 445, 1059], since=now");
            
            match client.subscribe(filter, None).await {
                Ok(_subscription_id) => {
                    debug_log!("Successfully subscribed to relay events");
                    
                    // Process incoming events
                    loop {
                        match client.notifications().recv().await {
                            Ok(notification) => {
                                match notification {
                                    RelayPoolNotification::Event { event, .. } => {
                                        debug_log!("Received event {} (kind: {})", event.id, event.kind);
                                        
                                        // Handle different event types
                                        if event.kind == Kind::GiftWrap {
                                            // Handle invitations
                                            match nostr::nips::nip59::UnwrappedGift::from_gift_wrap(&keys, &event).await {
                                                Ok(unwrapped) => {
                                                    if unwrapped.rumor.kind == Kind::MlsWelcome {
                                                        debug_log!("Received new invitation");
                                                        // Send invitation update
                                                        let _ = ui_sender.send(UiUpdate::GroupHasNewMessages { 
                                                            group_id: b"invites".to_vec() 
                                                        }).await;
                                                    }
                                                }
                                                Err(e) => {
                                                    debug_log!("Failed to unwrap gift: {}", e);
                                                }
                                            }
                                        } else if matches!(event.kind, Kind::PrivateDirectMessage | Kind::Custom(10553)) || 
                                                  event.kind == event_kinds::MLS_GROUP_MESSAGE {
                                            // Handle group messages
                                            // Extract group ID from h-tag
                                            let mut group_id = None;
                                            for tag in event.tags.iter() {
                                                if let nostr::TagKind::SingleLetter(nostr::SingleLetterTag { character, .. }) = tag.kind() {
                                                    if character == nostr::Alphabet::H {
                                                        if let Some(h_value) = tag.content() {
                                                            if let Ok(gid_bytes) = hex::decode(h_value) {
                                                                group_id = Some(gid_bytes);
                                                                break;
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                            
                                            if let Some(gid) = group_id {
                                                debug_log!("New message for group: {}", hex::encode(&gid));
                                                // Notify TUI that this group has new messages
                                                let _ = ui_sender.send(UiUpdate::GroupHasNewMessages { 
                                                    group_id: gid 
                                                }).await;
                                            } else {
                                                debug_log!("Message event missing h-tag group ID");
                                            }
                                        }
                                    }
                                    RelayPoolNotification::Message { message, .. } => {
                                        debug_log!("Relay message: {:?}", message);
                                    }
                                    RelayPoolNotification::Shutdown => {
                                        debug_log!("Relay shutdown");
                                        break;
                                    }
                                }
                            }
                            Err(e) => {
                                debug_log!("Notification channel error: {}", e);
                                break;
                            }
                        }
                    }
                }
                Err(e) => {
                    debug_log!("Failed to subscribe to relay: {}", e);
                }
            }
        });
        
        *self.subscription_handle.lock().await = Some(handle);
        debug_log!("Real-time subscription started");
        Ok(())
    }
    
    /// Add members to an existing group
    pub async fn add_members_to_group(&self, group_id: &[u8], member_pubkeys: Vec<PublicKey>) -> Result<()> {
        // Fetch key packages for members
        let mut members_with_kp = Vec::new();
        
        for pubkey in member_pubkeys {
            // Fetch key packages for this member - ensure we get the most recent one
            let filter = Filter::new()
                .kind(Kind::Custom(443))
                .author(pubkey)
                .limit(10); // Fetch more to ensure we get the most recent
            
            let events = self.client.fetch_events(filter, Duration::from_secs(5)).await
                .map_err(|e| DialogError::General(format!("Failed to fetch key packages: {}", e)))?;
            
            // Convert to Vec and sort by created_at timestamp to ensure we get the most recent
            let mut events_vec: Vec<_> = events.into_iter().collect();
            events_vec.sort_by(|a, b| b.created_at.cmp(&a.created_at));
            
            if let Some(kp_event) = events_vec.first() {
                let kp_bytes = hex::decode(&kp_event.content)
                    .map_err(|e| DialogError::Serialization(format!("Invalid key package hex: {}", e)))?;
                
                // Debug: Log key package event ID
                debug_log!("Alice fetched key package from event {}", kp_event.id);
                
                members_with_kp.push((pubkey, kp_bytes));
            } else {
                return Err(DialogError::ContactNotFound(format!("No key package found for {}", pubkey)));
            }
        }
        
        // PHASE 3 FLATTENING: Load group state first
        // Previously hidden behind trait abstraction
        let group_state = self.mls_service.load_group(group_id).await?
            .ok_or_else(|| DialogError::General("Group not found".to_string()))?;
        
        // TODO: Get group metadata from events instead of non-existent methods
        let _group_name = "Group"; // Placeholder
        let _member_count = members_with_kp.len() + 1; // Members we're adding + us
        
        // Add members using MLS service
        let result = self.mls_service.add_members(&group_state, members_with_kp).await?;
        
        // Send welcome messages as gift-wrapped invites
        for (recipient_pubkey, welcome_data) in result.welcome_messages {
            // Create the rumor (unsigned event) with welcome data
            let rumor = EventBuilder::new(
                Kind::MlsWelcome, // Kind 444 - standard MLS welcome
                hex::encode(&welcome_data)
            )
            .tag(Tag::custom(
                TagKind::SingleLetter(SingleLetterTag::lowercase(nostr::Alphabet::H)), 
                vec![hex::encode(group_id)] // Standard "h" tag per NIP-EE
            ))
            .tag(Tag::custom(
                TagKind::Custom("type".into()),
                vec!["welcome".to_string()]
            ))
            .build(self.keys.public_key());
            
            // Create gift-wrapped event
            let gift_wrapped = EventBuilder::gift_wrap(
                &self.keys,
                &recipient_pubkey,
                rumor,
                None
            ).await
            .map_err(|e| DialogError::General(format!("Failed to create gift wrap: {}", e)))?;
            
            eprintln!("    DEBUG: Created gift wrap event: {}", gift_wrapped.id);
            eprintln!("    DEBUG: Gift wrap pubkey: {}", gift_wrapped.pubkey);
            
            // Check relay status before sending
            let relays = self.client.relays().await;
            debug_log!("    DialogLib connected to {} relay(s) before send", relays.len());
            for (url, info) in &relays {
                debug_log!("    - {} (status: {:?})", url, info.status());
            }
            
            // Send the gift-wrapped welcome message
            debug_log!("    Attempting to send event to relay...");
            
            // Double-check we're connected before sending
            let pre_send_relays = self.client.relays().await;
            debug_log!("    Pre-send relay count: {}", pre_send_relays.len());
            for (url, info) in &pre_send_relays {
                debug_log!("    Pre-send relay {} status: {:?}", url, info.status());
            }
            
            let output = self.client.send_event(&gift_wrapped).await
                .map_err(|e| {
                    debug_error!("    Failed to send gift wrap: {}", e);
                    DialogError::NostrSdk(e)
                })?;
            
            debug_info!("    ✓ Welcome message sent: {}", output.id());
            debug_log!("    Output details: {:?}", output);
            
            // Event is already sent and stored
        }
        
        // Send the commit message to the group
        if !result.commit_message.is_empty() {
            let commit_event = EventBuilder::new(
                Kind::Custom(104), // MLS commit message kind
                hex::encode(&result.commit_message)
            )
            .tag(Tag::hashtag(hex::encode(group_id)))
            .sign_with_keys(&self.keys)
            .map_err(|e| DialogError::General(format!("Failed to sign commit event: {}", e)))?;
            
            self.client.send_event(&commit_event).await
                .map_err(|e| DialogError::NostrSdk(e))?;
        }
        
        Ok(())
    }

    // Helper methods for unified message fetching (Phase 2)
    
    /// Load our own sent messages from local storage
    async fn load_own_messages(&self, group_id: &GroupId) -> Result<Vec<Message>> {
        let local_messages = self.store.load_local_messages(group_id).await
            .map_err(|e| DialogError::General(format!("Failed to load local messages: {}", e)))?;
            
        let messages = local_messages.into_iter().map(|local_msg| Message {
            sender: PublicKey::from_hex(&local_msg.sender_pubkey)
                .unwrap_or_else(|_| self.keys.public_key()),
            content: local_msg.content,
            timestamp: local_msg.timestamp,
            id: local_msg.nostr_event_id,
        }).collect();
        
        Ok(messages)
    }
    
    /// Load received messages from local storage (simplified - reuses existing logic)
    async fn load_received_messages(&self, group_id: &GroupId) -> Result<Vec<Message>> {
        use crate::event_kinds;
        use nostr::{SingleLetterTag, Alphabet};
        
        // Get the Nostr group ID from the extension
        let group_metadata = self.mls_service.get_group_metadata(group_id).await?;
        let nostr_group_id_hex = hex::encode(&group_metadata.nostr_group_id);
        
        let filter = Filter::new()
            .kinds(vec![
                Kind::PrivateDirectMessage,  // Memory backend (4)
                Kind::Custom(10553),         // SQLite backend  
                event_kinds::MLS_GROUP_MESSAGE, // Standard MLS kind (445)
            ])
            .custom_tag(
                SingleLetterTag::lowercase(Alphabet::H), 
                nostr_group_id_hex
            )
            .limit(50);
        
        // Query events from local storage only
        let events = self.store.query_events(filter).await
            .map_err(|e| DialogError::General(format!("Failed to query local events: {}", e)))?;
            
        // Process and decrypt events (reuse existing logic)
        let messages = self.process_message_events(events, group_id).await?;
        Ok(messages)
    }
    
    /// Check if we're connected to relay
    async fn is_connected(&self) -> bool {
        *self.connection_status.read().await == ConnectionStatus::Connected
    }
    
    /// Fetch messages from relay (simplified - reuses existing logic)
    async fn fetch_from_relay(&self, group_id: &GroupId) -> Result<Vec<Message>> {
        use crate::event_kinds;
        use nostr::{SingleLetterTag, Alphabet};
        use std::time::Duration;
        
        // Get the Nostr group ID from the extension
        let group_metadata = self.mls_service.get_group_metadata(group_id).await?;
        let nostr_group_id_hex = hex::encode(&group_metadata.nostr_group_id);
        
        let filter = Filter::new()
            .kinds(vec![
                Kind::PrivateDirectMessage,  // Memory backend (4)
                Kind::Custom(10553),         // SQLite backend  
                event_kinds::MLS_GROUP_MESSAGE, // Standard MLS kind (445)
            ])
            .custom_tag(
                SingleLetterTag::lowercase(Alphabet::H), 
                nostr_group_id_hex
            )
            .limit(50);
        
        // Query from relay
        match self.client.fetch_events(filter, Duration::from_secs(5)).await {
            Ok(relay_events) => {
                let relay_event_vec: Vec<nostr::Event> = relay_events.into_iter().collect();
                debug_log!("Found {} events from relay", relay_event_vec.len());
                
                // Store relay events locally for future offline access
                for event in &relay_event_vec {
                    if let Err(e) = self.store.store_event(event.clone()).await {
                        debug_log!("Failed to store relay event locally: {}", e);
                    }
                }
                
                // Process and decrypt events
                let messages = self.process_message_events(relay_event_vec, group_id).await?;
                Ok(messages)
            }
            Err(e) => {
                debug_log!("Failed to query relay: {}", e);
                Ok(Vec::new()) // Return empty instead of failing
            }
        }
    }
    
    /// Deduplicate and sort messages chronologically
    fn dedupe_and_sort_messages(&self, mut messages: Vec<Message>) -> Result<Vec<Message>> {
        // Sort by timestamp (oldest first)
        messages.sort_by_key(|msg| msg.timestamp);
        
        // Deduplicate by message ID and content+timestamp for messages without IDs
        let mut seen_ids = std::collections::HashSet::new();
        let mut seen_content = std::collections::HashSet::new();
        
        messages.retain(|msg| {
            // If message has an event ID, use that for deduplication
            if let Some(ref id) = msg.id {
                seen_ids.insert(id.clone())
            } else {
                // For messages without IDs (like local messages), dedupe by content+timestamp+sender
                let key = format!("{}:{}:{}", msg.sender.to_hex(), msg.timestamp, msg.content);
                seen_content.insert(key)
            }
        });
        
        Ok(messages)
    }
    
    /// Process and decrypt Nostr events into messages (extracted from fetch_messages)
    async fn process_message_events(&self, events: Vec<nostr::Event>, group_id: &GroupId) -> Result<Vec<Message>> {
        use crate::event_kinds;
        use nostr::base64::Engine;
        
        let mut messages = Vec::new();
        
        for (idx, event) in events.into_iter().enumerate() {
            debug_log!("Processing event #{} {} (kind: {})", idx + 1, event.id, event.kind);
            
            // Decode the ciphertext based on the event kind (same logic as fetch_messages)
            let ciphertext = if event.kind == Kind::PrivateDirectMessage {
                // Memory backend: base64 encoded
                match nostr::base64::engine::general_purpose::STANDARD.decode(&event.content) {
                    Ok(data) => data,
                    Err(e) => {
                        debug_log!("Failed to decode base64 content from event {}: {}", event.id, e);
                        continue;
                    }
                }
            } else if event.kind == Kind::Custom(10553) {
                // SQLite backend: hex encoded
                match hex::decode(&event.content) {
                    Ok(data) => data,
                    Err(e) => {
                        debug_log!("Failed to decode hex content from event {}: {}", event.id, e);
                        continue;
                    }
                }
            } else if event.kind == event_kinds::MLS_GROUP_MESSAGE {
                // Standard MLS: NIP-44 encrypted MLS content
                debug_log!("Processing NIP-44 encrypted MLS message from event {}", event.id);
                
                // Load the group state first to get exporter secrets
                let group_state = match self.mls_service.load_group(group_id).await? {
                    Some(state) => state,
                    None => {
                        debug_log!("Group not found for NIP-44 decryption, skipping");
                        continue;  
                    }
                };
                
                // Try to decrypt NIP-44 layer using each epoch's exporter secret
                let mut nip44_decrypted = None;
                
                for (epoch, exporter_secret) in group_state.exporter_secrets.iter().rev() {
                    debug_log!("Trying to decrypt NIP-44 with epoch {} exporter secret", epoch);
                    
                    if let Ok(secret_key) = nostr::secp256k1::SecretKey::from_slice(exporter_secret) {
                        let nip44_keys = nostr::Keys::new(secret_key.into());
                        
                        match nostr::nips::nip44::decrypt_to_bytes(
                            nip44_keys.secret_key(),
                            &nip44_keys.public_key(),
                            event.content.clone()
                        ) {
                            Ok(mls_ciphertext) => {
                                debug_log!("Successfully decrypted NIP-44 layer with epoch {}", epoch);
                                nip44_decrypted = Some(mls_ciphertext);
                                break;
                            }
                            Err(_) => {
                                // Try next epoch
                                continue;
                            }
                        }
                    }
                }
                
                match nip44_decrypted {
                    Some(data) => data,
                    None => {
                        debug_log!("Failed to decrypt NIP-44 layer for event {}", event.id);
                        continue;
                    }
                }
            } else {
                debug_log!("Unexpected event kind {} for event {}", event.kind, event.id);
                continue;
            };
            
            // Get the group state for decryption
            let group_state = match self.mls_service.load_group(group_id).await? {
                Some(state) => state,
                None => {
                    debug_log!("Group not found for message, skipping");
                    continue;
                }
            };
            
            // Attempt to decrypt the message using the MLS service
            match self.mls_service.decrypt_message(&group_state, &ciphertext).await {
                Ok(decryption_result) => {
                    let content = String::from_utf8_lossy(&decryption_result.plaintext);
                    
                    // Create message object
                    let message = Message {
                        sender: decryption_result.sender,
                        content: content.to_string(),
                        timestamp: Self::normalize_timestamp(event.created_at.as_u64() as i64),
                        id: Some(event.id.to_hex()),
                    };
                    
                    debug_log!("Added message from {}: {}", message.sender.to_hex(), content);
                    messages.push(message);
                }
                Err(e) => {
                    debug_log!("Failed to decrypt message from event {}: {}", event.id, e);
                    // Don't fail the entire operation for one bad message
                    continue;
                }
            }
        }
        
        Ok(messages)
    }
    
    /// Get current timestamp in consistent format for message storage
    fn get_message_timestamp() -> i64 {
        chrono::Utc::now().timestamp()
    }
    
    /// Normalize timestamp from various sources to consistent i64 format
    fn normalize_timestamp(timestamp: i64) -> i64 {
        // Ensure timestamp is in seconds, not milliseconds
        if timestamp > 1_000_000_000_000 {
            timestamp / 1000  // Convert from milliseconds to seconds
        } else {
            timestamp
        }
    }
}

/// Get the storage path for a given public key, with DIALOG_PATH environment variable support
/// 
/// This function provides consistent storage path logic across CLI and TUI:
/// 1. If DIALOG_PATH env var is set, use that directly (for testing)
/// 2. Otherwise, use ~/.dialog/<pubkey_hex>/ (default)
pub fn get_user_storage_path(pubkey: &PublicKey) -> Result<PathBuf> {
    // First check if DIALOG_PATH env var is set (for testing/compatibility)
    if let Ok(dialog_path) = std::env::var("DIALOG_PATH") {
        return Ok(PathBuf::from(dialog_path));
    }
    
    // Default: ~/.dialog/<pubkey_hex>
    let home = home_dir().ok_or_else(|| DialogError::General("Could not find home directory".into()))?;
    let pubkey_hex = pubkey.to_hex();
    Ok(home.join(".dialog").join(pubkey_hex))
}
