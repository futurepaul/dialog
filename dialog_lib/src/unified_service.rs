use async_trait::async_trait;
use nostr_sdk::prelude::*;
use nostr_sdk::TagStandard;
use crate::{GroupId, debug_error};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use tokio::sync::{Mutex, RwLock};
use serde_json;

use crate::{
    errors::{DialogError, Result},
    mls_processor::{MlsGroupManager, ProcessingResult},
    service::MlsService,
    types::{Contact, Conversation, ConnectionStatus, UiUpdate, Profile, PendingInvite, Message, InviteListResult, MessageFetchResult},
    unified_store::{UnifiedEventStore, DecryptedMessage, MlsStateType},
};
use dialog_mls::MlsGroupState;

pub struct UnifiedMlsService {
    keys: Keys,
    relay_url: String,
    client: Client,
    store: Arc<UnifiedEventStore>,
    group_manager: Arc<Mutex<MlsGroupManager>>,
    mls_service: Arc<crate::mls_service::MlsService>,
    displayed_messages: Arc<RwLock<HashMap<GroupId, HashSet<String>>>>,
    active_conversation: Arc<RwLock<Option<String>>>,
    connection_status: Arc<RwLock<ConnectionStatus>>,
    ui_sender: Arc<RwLock<Option<tokio::sync::mpsc::Sender<UiUpdate>>>>,
    subscription_id: Arc<RwLock<Option<SubscriptionId>>>,
}

impl UnifiedMlsService {
    pub async fn new(keys: Keys, relay_url: String) -> Result<Self> {
        let client = Client::new(keys.clone());
        client.add_relay(&relay_url).await
            .map_err(|e| DialogError::NostrSdk(e))?;

        let (store, _temp_dir) = UnifiedEventStore::new_temp(keys.clone())
            .map_err(|e| DialogError::Storage(e.to_string()))?;
        let store = Arc::new(store);

        let mls_service = Arc::new(crate::mls_service::MlsService::new(
            store.clone(),
            keys.clone()
        ));
        
        let mut group_manager = MlsGroupManager::new(keys.clone(), client.clone()).await
            .map_err(|e| DialogError::MlsProcessor(e.to_string()))?;
        group_manager.set_mls_service(mls_service.clone());
        let group_manager = Arc::new(Mutex::new(group_manager));

        Ok(Self {
            keys,
            relay_url,
            client,
            store,
            group_manager,
            mls_service,
            displayed_messages: Arc::new(RwLock::new(HashMap::new())),
            active_conversation: Arc::new(RwLock::new(None)),
            connection_status: Arc::new(RwLock::new(ConnectionStatus::Disconnected)),
            ui_sender: Arc::new(RwLock::new(None)),
            subscription_id: Arc::new(RwLock::new(None)),
        })
    }

    pub async fn new_with_storage<P: AsRef<Path>>(
        keys: Keys,
        relay_url: String,
        storage_path: P,
    ) -> Result<Self> {
        let client = Client::new(keys.clone());
        client.add_relay(&relay_url).await
            .map_err(|e| DialogError::NostrSdk(e))?;

        let store = Arc::new(
            UnifiedEventStore::new(storage_path, keys.clone())
                .map_err(|e| DialogError::Storage(e.to_string()))?
        );

        let mls_service = Arc::new(crate::mls_service::MlsService::new(
            store.clone(),
            keys.clone()
        ));
        
        let mut group_manager = MlsGroupManager::new(keys.clone(), client.clone()).await
            .map_err(|e| DialogError::MlsProcessor(e.to_string()))?;
        group_manager.set_mls_service(mls_service.clone());
        let group_manager = Arc::new(Mutex::new(group_manager));

        Ok(Self {
            keys,
            relay_url,
            client,
            store,
            group_manager,
            mls_service,
            displayed_messages: Arc::new(RwLock::new(HashMap::new())),
            active_conversation: Arc::new(RwLock::new(None)),
            connection_status: Arc::new(RwLock::new(ConnectionStatus::Disconnected)),
            ui_sender: Arc::new(RwLock::new(None)),
            subscription_id: Arc::new(RwLock::new(None)),
        })
    }

    pub async fn connect(&self) -> Result<()> {
        {
            let mut status = self.connection_status.write().await;
            *status = ConnectionStatus::Connecting;
        }

        self.client.connect().await;
        
        // Test connection
        tokio::time::sleep(tokio::time::Duration::from_millis(200)).await;
        
        let test_result = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            self.client.fetch_events(Filter::new().limit(1), std::time::Duration::from_secs(1))
        ).await;
        
        match test_result {
            Ok(Ok(_)) => {
                let mut status = self.connection_status.write().await;
                *status = ConnectionStatus::Connected;
                Ok(())
            }
            Ok(Err(e)) => {
                let mut status = self.connection_status.write().await;
                *status = ConnectionStatus::Disconnected;
                Err(DialogError::General(format!("Failed to connect to relay: {}", e).into()))
            }
            Err(_) => {
                let mut status = self.connection_status.write().await;
                *status = ConnectionStatus::Disconnected;
                Err(DialogError::General("Connection timeout - relay may not be running".into()))
            }
        }
    }

    pub async fn disconnect(&self) -> Result<()> {
        self.client.disconnect().await;
        
        let mut status = self.connection_status.write().await;
        *status = ConnectionStatus::Disconnected;
        
        Ok(())
    }

    async fn process_events_for_group(&self, group_id: &[u8]) -> Result<ProcessingResult> {
        let events = self.store.get_mls_events_for_group(group_id).await
            .map_err(|e| DialogError::Storage(e.to_string()))?;

        let cached_state = self.store
            .get_cached_mls_state(group_id, MlsStateType::GroupStateCache)
            .await
            .map_err(|e| DialogError::Storage(e.to_string()))?
            .and_then(|data| serde_json::from_slice::<MlsGroupState>(&data).ok());

        let group_manager = self.group_manager.lock().await;
        let processor = group_manager.get_processor();
        let result = processor.process_events(events, &self.store).await;

        // The updated states are already cached by process_events
        
        // Cache decrypted messages
        if !result.decrypted_messages.is_empty() {
            let messages_data = serde_json::to_vec(&result.decrypted_messages)
                .map_err(|e| DialogError::General(e.to_string()))?;
            
            self.store
                .cache_mls_state(group_id, MlsStateType::DecryptedMessageCache, messages_data)
                .await
                .map_err(|e| DialogError::Storage(e.to_string()))?;
        }

        Ok(result)
    }

    async fn sync_groups(&self) -> Result<()> {
        let groups = self.store.get_all_groups().await
            .map_err(|e| DialogError::Storage(e.to_string()))?;

        for group_id in groups {
            self.process_events_for_group(&group_id).await?;
        }

        Ok(())
    }

    async fn handle_new_event(&self, event: Event) -> Result<()> {
        self.store.store_event(event.clone()).await
            .map_err(|e| DialogError::Storage(e.to_string()))?;

        match event.kind {
            Kind::MlsWelcome | Kind::GiftWrap => {
                // Process welcome/gift wrap events
                if let Ok(group_id) = self.extract_group_id_from_event(&event) {
                    self.process_events_for_group(&group_id).await?;
                }
            }
            Kind::MlsGroupMessage => {
                if let Ok(group_id) = self.extract_group_id_from_event(&event) {
                    self.process_events_for_group(&group_id).await?;
                }
            }
            _ => {}
        }

        Ok(())
    }

    fn extract_group_id_from_event(&self, event: &Event) -> Result<Vec<u8>> {
        event.tags
            .iter()
            .find(|tag| matches!(tag.as_standardized(), Some(TagStandard::Hashtag(_))))
            .and_then(|tag| tag.content())
            .and_then(|hex| hex::decode(hex).ok())
            .ok_or_else(|| DialogError::General("No group ID in event".to_string().into()))
    }

    async fn refresh_subscriptions(&self) -> Result<()> {
        let ui_sender = {
            let sender_guard = self.ui_sender.read().await;
            match sender_guard.as_ref() {
                Some(sender) => sender.clone(),
                None => return Ok(()),
            }
        };

        let client = self.client.clone();
        let groups = self.store.get_all_groups().await
            .map_err(|e| DialogError::Storage(e.to_string()))?;

        // Cancel existing subscription
        if let Some(old_sub_id) = self.subscription_id.read().await.as_ref() {
            let _ = client.unsubscribe(old_sub_id).await;
        }

        // Create a combined filter for all relevant event types
        let filter = Filter::new()
            .kinds(vec![Kind::MlsGroupMessage, Kind::MlsWelcome, Kind::GiftWrap]);
        
        // Subscribe to all MLS-related events
        let output = client.subscribe(filter, None).await
            .map_err(|e| DialogError::General(e.to_string()))?;
        
        let sub_id = output.val;

        // Store the new subscription ID
        {
            let mut sub_id_guard = self.subscription_id.write().await;
            *sub_id_guard = Some(sub_id);
        }

        Ok(())
    }
    
    pub async fn add_members_to_group(&self, group_id: &[u8], member_pubkeys: Vec<PublicKey>) -> Result<()> {
        // Fetch key packages for members
        let mut members_with_kp = Vec::new();
        
        for pubkey in member_pubkeys {
            // Fetch key packages for this member
            let filter = Filter::new()
                .kind(Kind::Custom(443))
                .author(pubkey)
                .limit(1);
            
            let events = self.client.get_events_of(vec![filter], Some(Duration::from_secs(5))).await
                .map_err(|e| DialogError::NostrError(format!("Failed to fetch key packages: {}", e)))?;
            
            if let Some(kp_event) = events.first() {
                let kp_bytes = hex::decode(kp_event.content())
                    .map_err(|e| DialogError::DeserializationError(format!("Invalid key package hex: {}", e)))?;
                
                members_with_kp.push((pubkey, kp_bytes));
            } else {
                return Err(DialogError::NotFound(format!("No key package found for {}", pubkey)));
            }
        }
        
        // Add members using MLS service
        let mls_service = self.mls_service.lock().await;
        let mls_service = mls_service.as_ref()
            .ok_or(DialogError::NotFound("MLS service not initialized".to_string()))?;
        
        mls_service.add_members(group_id, members_with_kp).await?;
        
        // Refresh subscriptions to include the new group members
        self.refresh_subscriptions().await?;
        
        Ok(())
    }
}

#[derive(Debug)]
struct UnifiedMlsServiceDebug;

impl std::fmt::Debug for UnifiedMlsService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UnifiedMlsService")
            .field("relay_url", &self.relay_url)
            .finish()
    }
}

#[async_trait]
impl MlsService for UnifiedMlsService {
    async fn get_contacts(&self) -> Result<Vec<Contact>> {
        let filter = Filter::new()
            .kind(Kind::Metadata)
            .limit(100);

        let events = self.store.query_events(filter).await
            .map_err(|e| DialogError::Storage(e.to_string()))?;

        let contacts: Vec<Contact> = events
            .into_iter()
            .filter_map(|event| {
                serde_json::from_str::<Profile>(&event.content).ok()
                    .map(|profile| Contact {
                        name: profile.display_name()
                            .unwrap_or(&event.pubkey.to_bech32().unwrap_or_default())
                            .to_string(),
                        pubkey: event.pubkey,
                        online: false, // We don't track online status in this implementation
                    })
            })
            .collect();

        Ok(contacts)
    }

    async fn get_conversations(&self) -> Result<Vec<Conversation>> {
        let groups = self.store.get_all_groups().await
            .map_err(|e| DialogError::Storage(e.to_string()))?;

        let mut conversations = Vec::new();

        for group_id_bytes in groups {
            let cached_messages = self.store
                .get_cached_mls_state(&group_id_bytes, MlsStateType::DecryptedMessageCache)
                .await
                .map_err(|e| DialogError::Storage(e.to_string()))?
                .and_then(|data| serde_json::from_slice::<Vec<DecryptedMessage>>(&data).ok())
                .unwrap_or_default();

            let group_state = self.store
                .get_cached_mls_state(&group_id_bytes, MlsStateType::GroupStateCache)
                .await
                .map_err(|e| DialogError::Storage(e.to_string()))?
                .and_then(|data| serde_json::from_slice::<MlsGroupState>(&data).ok());

            let group_id = GroupId::from_slice(&group_id_bytes);
            let group_id_hex = hex::encode(&group_id_bytes);
            let name = group_state.as_ref()
                .and_then(|_| Some(format!("Group {}", &group_id_hex[..8])))
                .unwrap_or_else(|| "Unknown Group".to_string());

            let last_message = cached_messages.last()
                .map(|m| m.content.clone());

            let participants = group_state.as_ref()
                .map(|s| s.members.iter()
                    .filter_map(|m| PublicKey::from_hex(m).ok())
                    .collect())
                .unwrap_or_default();

            let displayed = self.displayed_messages.read().await;
            let group_displayed = displayed.get(&group_id);
            
            let unread_count = cached_messages.iter()
                .filter(|m| {
                    group_displayed.map(|set| !set.contains(&m.event_id.to_string()))
                        .unwrap_or(true)
                })
                .count();

            conversations.push(Conversation {
                id: group_id_hex,
                group_id: Some(group_id),
                name,
                participants,
                last_message,
                unread_count,
                is_group: true,
            });
        }

        conversations.sort_by(|a, b| {
            // Sort by last message presence, then by ID
            match (&a.last_message, &b.last_message) {
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                _ => a.id.cmp(&b.id),
            }
        });

        Ok(conversations)
    }

    async fn get_connection_status(&self) -> Result<ConnectionStatus> {
        let status = self.connection_status.read().await;
        Ok(*status)
    }

    async fn send_message(&self, group_id: &GroupId, content: &str) -> Result<()> {
        // First sync the group state
        self.process_events_for_group(group_id.as_slice()).await?;
        
        let group_manager = self.group_manager.lock().await;
        let processor = group_manager.get_processor();
        
        // Create and send the message
        let event = processor.send_message(group_id, content, &self.store).await
            .map_err(|e| DialogError::MlsProcessor(e.to_string()))?;
        
        // Store locally first
        self.store.store_event(event.clone()).await
            .map_err(|e| DialogError::Storage(e.to_string()))?;
        
        // Process our own message to update MLS state
        self.process_events_for_group(group_id.as_slice()).await?;
        
        // Send to relay
        self.client.send_event(&event).await
            .map_err(|e| DialogError::NostrSdk(e))?;

        Ok(())
    }

    async fn create_conversation(&self, name: &str, participants: Vec<PublicKey>) -> Result<String> {
        let group_manager = self.group_manager.lock().await;
        let processor = group_manager.get_processor();
        
        // Create the group
        let (group_id, welcome_events) = processor.create_group(name, participants, &self.store).await
            .map_err(|e| DialogError::MlsProcessor(e.to_string()))?;
        
        // Store and send welcome events
        for event in welcome_events {
            self.store.store_event(event.clone()).await
                .map_err(|e| DialogError::Storage(e.to_string()))?;
            
            self.client.send_event(&event).await
                .map_err(|e| DialogError::NostrSdk(e))?;
        }
        
        // Store initial group state
        let state = MlsGroupState {
            group_id: group_id.as_slice().to_vec(),
            epoch: 0,
            members: vec![self.keys.public_key().to_string()],
            admin_public_keys: vec![self.keys.public_key().to_string()],
            relays: vec![self.relay_url.clone()],
            last_processed_event: None,
            exporter_secrets: std::collections::BTreeMap::new(),
        };
        
        let state_data = serde_json::to_vec(&state)
            .map_err(|e| DialogError::General(e.to_string()))?;
        
        self.store
            .cache_mls_state(group_id.as_slice(), MlsStateType::GroupStateCache, state_data)
            .await
            .map_err(|e| DialogError::Storage(e.to_string()))?;
        
        // Refresh subscriptions to include the new group
        self.refresh_subscriptions().await?;
        
        Ok(hex::encode(group_id.as_slice()))
    }

    async fn add_contact(&self, pubkey: &str) -> Result<()> {
        let filter = Filter::new()
            .author(PublicKey::from_hex(pubkey).map_err(|e| DialogError::NostrSdk(nostr_sdk::client::Error::ImpossibleToZap(e.to_string())))?)
            .kind(Kind::Metadata)
            .limit(1);

        let events = self.client.fetch_events(filter, std::time::Duration::from_secs(5)).await
            .map_err(|e| DialogError::NostrSdk(e))?;

        for event in events {
            self.store.store_event(event).await
                .map_err(|e| DialogError::Storage(e.to_string()))?;
        }

        Ok(())
    }

    async fn switch_conversation(&self, conversation_id: &str) -> Result<()> {
        let mut active = self.active_conversation.write().await;
        *active = Some(conversation_id.to_string());

        let group_id = hex::decode(conversation_id)
            .map_err(|e| DialogError::General(e.to_string()))?;

        self.process_events_for_group(&group_id).await?;

        Ok(())
    }

    async fn get_active_conversation(&self) -> Result<Option<String>> {
        let active = self.active_conversation.read().await;
        Ok(active.clone())
    }

    async fn get_pending_invites_count(&self) -> Result<usize> {
        // Process any pending welcome events first
        let welcome_filter = Filter::new()
            .kind(Kind::MlsWelcome);
        let giftwrap_filter = Filter::new()
            .kind(Kind::GiftWrap)
            .pubkey(self.keys.public_key());

        let welcome_events = self.client.fetch_events(welcome_filter, std::time::Duration::from_secs(5)).await
            .map_err(|e| DialogError::NostrSdk(e))?;
        let giftwrap_events = self.client.fetch_events(giftwrap_filter, std::time::Duration::from_secs(5)).await
            .map_err(|e| DialogError::NostrSdk(e))?;

        // Count unprocessed welcomes
        let mut count = 0;
        for event in welcome_events.into_iter().chain(giftwrap_events) {
            if self.store.get_event(event.id).await
                .map_err(|e| DialogError::Storage(e.to_string()))?
                .is_none()
            {
                count += 1;
            }
        }

        Ok(count)
    }

    async fn toggle_connection(&self) -> Result<ConnectionStatus> {
        let status = self.get_connection_status().await?;
        
        match status {
            ConnectionStatus::Connected => self.disconnect().await?,
            _ => self.connect().await?,
        }

        self.get_connection_status().await
    }

    async fn get_own_pubkey(&self) -> Result<PublicKey> {
        Ok(self.keys.public_key())
    }

    async fn load_profile(&self, pubkey: &PublicKey) -> Result<Option<Profile>> {
        let filter = Filter::new()
            .author(*pubkey)
            .kind(Kind::Metadata)
            .limit(1);

        let events = self.store.query_events(filter).await
            .map_err(|e| DialogError::Storage(e.to_string()))?;

        if let Some(event) = events.first() {
            let profile = serde_json::from_str(&event.content)
                .map_err(|e| DialogError::General(e.to_string()))?;
            Ok(Some(profile))
        } else {
            Ok(None)
        }
    }

    async fn publish_profile(&self, profile: &Profile) -> Result<()> {
        let content = serde_json::to_string(profile)
            .map_err(|e| DialogError::General(e.to_string()))?;

        let event = EventBuilder::new(Kind::Metadata, content)
            .sign_with_keys(&self.keys)
            .map_err(|e| DialogError::NostrSdk(nostr_sdk::client::Error::EventBuilder(e)))?;

        self.store.store_event(event.clone()).await
            .map_err(|e| DialogError::Storage(e.to_string()))?;

        self.client.send_event(&event).await
            .map_err(|e| DialogError::NostrSdk(e))?;

        Ok(())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    async fn get_relay_url(&self) -> Result<String> {
        Ok(self.relay_url.clone())
    }

    async fn publish_key_packages(&self) -> Result<Vec<String>> {
        let group_manager = self.group_manager.lock().await;
        
        // Create and publish 3 key packages
        let events = group_manager.publish_key_packages(3).await
            .map_err(|e| DialogError::MlsProcessor(e.to_string()))?;
        
        let mut event_ids = Vec::new();
        
        for event in events {
            let event_id = event.id.to_string();
            
            // Store locally
            self.store.store_event(event.clone()).await
                .map_err(|e| DialogError::Storage(e.to_string()))?;
            
            // Send to relay
            self.client.send_event(&event).await
                .map_err(|e| DialogError::NostrSdk(e))?;
            
            event_ids.push(event_id);
        }
        
        Ok(event_ids)
    }

    async fn list_pending_invites(&self) -> Result<InviteListResult> {
        let mut processing_errors = Vec::new();
        let mut pending_invites = Vec::new();

        // Fetch welcome events
        let welcome_filter = Filter::new().kind(Kind::MlsWelcome);
        let welcome_events = self.client.fetch_events(welcome_filter, std::time::Duration::from_secs(5)).await
            .map_err(|e| DialogError::NostrSdk(e))?;

        for event in welcome_events {
            // Check if we've already processed this welcome
            if let Ok(Some(_)) = self.store.get_event(event.id).await {
                continue; // Already processed
            }

            // Try to extract group info from the welcome
            match self.extract_group_id_from_event(&event) {
                Ok(group_id) => {
                    pending_invites.push(PendingInvite {
                        group_id: GroupId::from_slice(&group_id),
                        group_name: format!("Group {}", hex::encode(&group_id[..8])),
                        inviter: Some(event.pubkey),
                        member_count: 2, // Default, we can't know without processing
                        timestamp: event.created_at.as_u64() as i64,
                    });
                }
                Err(e) => {
                    processing_errors.push(format!("Failed to process welcome: {}", e));
                }
            }
        }

        Ok(InviteListResult {
            invites: pending_invites,
            processing_errors,
        })
    }

    async fn accept_invite(&self, group_id: &str) -> Result<()> {
        let group_id_bytes = hex::decode(group_id)
            .map_err(|e| DialogError::General(e.to_string()))?;

        // Process events for this group to accept the invite
        self.process_events_for_group(&group_id_bytes).await?;
        
        // Refresh subscriptions to include the new group
        self.refresh_subscriptions().await?;

        Ok(())
    }

    async fn fetch_and_process_group_events(&self, group_id: &GroupId) -> Result<()> {
        let filter = Filter::new()
            .kinds(vec![
                Kind::MlsKeyPackage,
                Kind::MlsGroupMessage,
                Kind::MlsWelcome,
                Kind::GiftWrap,
            ])
            .custom_tag(SingleLetterTag::lowercase(Alphabet::H), hex::encode(group_id.as_slice()));

        let events = self.client.fetch_events(filter, std::time::Duration::from_secs(5)).await
            .map_err(|e| DialogError::NostrSdk(e))?;

        for event in events {
            self.store.store_event(event).await
                .map_err(|e| DialogError::Storage(e.to_string()))?;
        }

        self.process_events_for_group(group_id.as_slice()).await?;

        Ok(())
    }

    async fn fetch_messages(&self, group_id: &GroupId) -> Result<MessageFetchResult> {
        self.fetch_and_process_group_events(group_id).await?;

        let cached_messages = self.store
            .get_cached_mls_state(group_id.as_slice(), MlsStateType::DecryptedMessageCache)
            .await
            .map_err(|e| DialogError::Storage(e.to_string()))?
            .and_then(|data| serde_json::from_slice::<Vec<DecryptedMessage>>(&data).ok())
            .unwrap_or_default();

        let messages: Vec<Message> = cached_messages
            .into_iter()
            .map(|dm| Message {
                sender: PublicKey::from_hex(&dm.sender).unwrap_or_else(|_| self.keys.public_key()),
                content: dm.content,
                timestamp: dm.timestamp.as_u64() as i64,
                id: Some(dm.event_id.to_string()),
            })
            .collect();

        // Mark messages as displayed
        let mut displayed = self.displayed_messages.write().await;
        let group_displayed = displayed.entry(group_id.clone()).or_insert_with(HashSet::new);
        for msg in &messages {
            if let Some(id) = &msg.id {
                group_displayed.insert(id.clone());
            }
        }

        Ok(MessageFetchResult {
            messages,
            processing_errors: Vec::new(),
        })
    }

    async fn subscribe_to_groups(&self, ui_sender: tokio::sync::mpsc::Sender<UiUpdate>) -> Result<()> {
        // Store the UI sender
        {
            let mut sender_guard = self.ui_sender.write().await;
            *sender_guard = Some(ui_sender.clone());
        }

        // Set up subscriptions
        self.refresh_subscriptions().await?;

        let mut notifications = self.client.notifications();
        
        let store = self.store.clone();
        let sender_clone = ui_sender.clone();
        let keys = self.keys.clone();

        tokio::spawn(async move {
            while let Ok(notification) = notifications.recv().await {
                match notification {
                    RelayPoolNotification::Event { event, .. } => {
                        if let Err(e) = store.store_event(*event.clone()).await {
                            debug_error!("Failed to store event: {}", e);
                            continue;
                        }

                        match event.kind {
                            Kind::MlsWelcome | Kind::GiftWrap => {
                                // Extract group info and send invite notification
                                if let Some(group_id_bytes) = event.tags
                                    .iter()
                                    .find(|tag| matches!(tag.as_standardized(), Some(TagStandard::Hashtag(_))))
                                    .and_then(|tag| tag.content())
                                    .and_then(|hex| hex::decode(hex).ok())
                                {
                                    let invite = PendingInvite {
                                        group_id: GroupId::from_slice(&group_id_bytes),
                                        group_name: format!("Group {}", hex::encode(&group_id_bytes[..8])),
                                        inviter: Some(event.pubkey),
                                        member_count: 2,
                                        timestamp: event.created_at.as_u64() as i64,
                                    };
                                    let _ = sender_clone.send(UiUpdate::NewInvite(invite)).await;
                                }
                            }
                            Kind::MlsGroupMessage => {
                                // Extract group ID and send message notification
                                if let Some(group_id_bytes) = event.tags
                                    .iter()
                                    .find(|tag| matches!(tag.as_standardized(), Some(TagStandard::Hashtag(_))))
                                    .and_then(|tag| tag.content())
                                    .and_then(|hex| hex::decode(hex).ok())
                                {
                                    let group_id = GroupId::from_slice(&group_id_bytes);
                                    let _ = sender_clone.send(UiUpdate::GroupHasNewMessages { group_id }).await;
                                }
                            }
                            _ => {}
                        }
                    }
                    // Connection status updates are handled differently in this version
                    _ => {}
                }
            }
        });

        Ok(())
    }
    
    async fn refresh_subscriptions(&self) -> Result<()> {
        UnifiedMlsService::refresh_subscriptions(self).await
    }
    
    async fn add_members_to_group(&self, group_id: &[u8], member_pubkeys: Vec<PublicKey>) -> Result<()> {
        UnifiedMlsService::add_members_to_group(self, group_id, member_pubkeys).await
    }
}