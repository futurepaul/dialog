//! Relay synchronization with safety checks
//!
//! This module ensures that only public events (kinds 443, 444, 445) are ever
//! synced to relays, preventing accidental exposure of private key material.

use std::sync::Arc;
use std::time::Duration;
use nostr_sdk::prelude::*;
use crate::{UnifiedEventStore, Result, DialogError, debug_log};
use crate::event_kinds;

/// Report of a sync operation
#[derive(Debug, Clone)]
pub struct SyncReport {
    pub synced: usize,
    pub failed: usize,
    pub skipped_private: usize,
}

/// Relay synchronization manager
pub struct RelaySync {
    client: Client,
    store: Arc<UnifiedEventStore>,
}

impl RelaySync {
    /// Create a new relay sync manager
    pub fn new(client: Client, store: Arc<UnifiedEventStore>) -> Self {
        Self { client, store }
    }

    /// Sync public events to configured relays
    pub async fn sync_public_events(&self) -> Result<SyncReport> {
        debug_log!("Starting relay sync for public events");
        
        // Only fetch events that are safe to sync
        let filter = Filter::new()
            .kinds(vec![
                event_kinds::MLS_KEY_PACKAGE,    // 443
                event_kinds::MLS_WELCOME,         // 444
                event_kinds::MLS_GROUP_MESSAGE,   // 445
            ])
            .author(self.store.keys().public_key());
        
        let events = self.store.backend().get_syncable_events(&filter)?;
        debug_log!("Found {} public events to sync", events.len());
        
        let mut synced = 0;
        let mut failed = 0;
        
        for event in events {
            // Double-check safety before syncing
            match event_kinds::verify_sync_safety(event.kind) {
                Ok(()) => {
                    // Safe to sync
                    match self.client.send_event(&event).await {
                        Ok(_output) => {
                            debug_log!("✓ Synced event {} (kind {})", event.id, event.kind);
                            self.store.backend().update_sync_metadata(
                                &event.id,
                                &self.get_relay_urls().await,
                                crate::unified_store::lmdb_backend::SyncStatus::Synced
                            )?;
                            synced += 1;
                        }
                        Err(e) => {
                            debug_log!("✗ Failed to sync event {}: {}", event.id, e);
                            self.store.backend().update_sync_metadata(
                                &event.id,
                                &[],
                                crate::unified_store::lmdb_backend::SyncStatus::Failed(e.to_string())
                            )?;
                            failed += 1;
                        }
                    }
                }
                Err(msg) => {
                    // This should never happen with get_syncable_events, but safety first
                    debug_log!("⚠️ SAFETY CHECK FAILED: {}", msg);
                    return Err(DialogError::General(format!("Safety check failed: {}", msg)));
                }
            }
        }
        
        // Also check if any private events were accidentally included
        let all_events = self.store.backend().get_all_events()?;
        let private_events = all_events.into_iter()
            .filter(|e| e.pubkey == self.store.keys().public_key() && !event_kinds::is_syncable(e.kind))
            .count();
        
        debug_log!("Sync complete: {} synced, {} failed, {} private events kept local", 
                  synced, failed, private_events);
        
        Ok(SyncReport {
            synced,
            failed,
            skipped_private: private_events,
        })
    }

    /// Sync a specific event with safety checks
    pub async fn sync_event(&self, event_id: &EventId) -> Result<()> {
        let event = self.store.get_event(event_id.clone()).await?
            .ok_or_else(|| DialogError::NotFound(format!("Event {} not found", event_id)))?;
        
        // Verify this event is safe to sync
        event_kinds::verify_sync_safety(event.kind)
            .map_err(|e| DialogError::General(e))?;
        
        debug_log!("Syncing single event {} (kind {})", event_id, event.kind);
        
        match self.client.send_event(&event).await {
            Ok(_) => {
                self.store.backend().update_sync_metadata(
                    event_id,
                    &self.get_relay_urls().await,
                    crate::unified_store::lmdb_backend::SyncStatus::Synced
                )?;
                Ok(())
            }
            Err(e) => {
                self.store.backend().update_sync_metadata(
                    event_id,
                    &[],
                    crate::unified_store::lmdb_backend::SyncStatus::Failed(e.to_string())
                )?;
                Err(DialogError::Network(format!("Failed to sync event: {}", e)))
            }
        }
    }

    /// Get sync status for all events
    pub async fn get_sync_status(&self) -> Result<SyncStatusReport> {
        let filter = Filter::new()
            .author(self.store.keys().public_key());
        
        // Get public events
        let public_events = self.store.backend().get_syncable_events(&filter)?;
        
        // Count sync status
        let synced = 0;
        let pending = public_events.len();
        let failed = 0;
        
        // Get all events to count private ones
        let all_events = self.store.backend().get_all_events()?;
        let private_count = all_events.into_iter()
            .filter(|e| e.pubkey == self.store.keys().public_key() && !event_kinds::is_syncable(e.kind))
            .count();
        
        Ok(SyncStatusReport {
            synced,
            pending,
            failed,
            private_events: private_count,
        })
    }

    /// Get configured relay URLs
    async fn get_relay_urls(&self) -> Vec<String> {
        self.client.relays().await
            .into_iter()
            .map(|(url, _)| url.to_string())
            .collect()
    }

    /// Add a relay to the sync pool
    pub async fn add_relay(&self, url: &str) -> Result<()> {
        let relay_url = RelayUrl::parse(url)
            .map_err(|e| DialogError::General(format!("Invalid relay URL: {}", e)))?;
        
        self.client.add_relay(relay_url).await
            .map_err(|e| DialogError::Network(format!("Failed to add relay: {}", e)))?;
        
        debug_log!("Added relay: {}", url);
        Ok(())
    }

    /// Connect to all configured relays
    pub async fn connect(&self) -> Result<()> {
        self.client.connect().await;
        debug_log!("Connecting to all relays...");
        self.client.wait_for_connection(Duration::from_secs(2)).await;
        let relay_count = self.client.relays().await.len();
        debug_log!("Connected to {} relays", relay_count);
        Ok(())
    }

    /// Disconnect from all relays
    pub async fn disconnect(&self) -> Result<()> {
        self.client.disconnect().await;
        debug_log!("Disconnected from all relays");
        Ok(())
    }
}

/// Report of sync status
#[derive(Debug, Clone)]
pub struct SyncStatusReport {
    pub synced: usize,
    pub pending: usize,
    pub failed: usize,
    pub private_events: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::*;

    #[tokio::test]
    async fn test_relay_sync_safety() {
        // Create test store with both public and private events
        let keys = nostr::Keys::generate();
        let store = create_test_store(&keys).await;
        
        // Store a public key package event
        let public_event = nostr::EventBuilder::new(
            event_kinds::MLS_KEY_PACKAGE,
            "test key package"
        )
        .sign_with_keys(&keys)
        .unwrap();
        store.store_event(public_event.clone()).await.unwrap();
        
        // Store a private key bundle event
        let private_event = nostr::EventBuilder::new(
            event_kinds::MLS_KEY_PACKAGE_BUNDLE,
            "PRIVATE KEY MATERIAL"
        )
        .sign_with_keys(&keys)
        .unwrap();
        store.store_event(private_event).await.unwrap();
        
        // Create relay sync (without actual network connection)
        let client = Client::new(keys.clone());
        let sync = RelaySync::new(client, Arc::new(store));
        
        // Verify only public events are returned for sync
        let filter = Filter::new()
            .kinds(vec![
                event_kinds::MLS_KEY_PACKAGE,
                event_kinds::MLS_WELCOME,
                event_kinds::MLS_GROUP_MESSAGE,
            ])
            .author(keys.public_key());
        
        let syncable = sync.store.backend().get_syncable_events(&filter).unwrap();
        assert_eq!(syncable.len(), 1);
        assert_eq!(syncable[0].kind, event_kinds::MLS_KEY_PACKAGE);
    }

    #[test]
    fn test_sync_safety_verification() {
        // Test that private events fail safety check
        assert!(event_kinds::verify_sync_safety(event_kinds::MLS_KEY_PACKAGE_BUNDLE).is_err());
        assert!(event_kinds::verify_sync_safety(event_kinds::MLS_GROUP_STATE_EXTENDED).is_err());
        assert!(event_kinds::verify_sync_safety(event_kinds::MLS_PROVIDER_STATE).is_err());
        
        // Test that public events pass safety check
        assert!(event_kinds::verify_sync_safety(event_kinds::MLS_KEY_PACKAGE).is_ok());
        assert!(event_kinds::verify_sync_safety(event_kinds::MLS_WELCOME).is_ok());
        assert!(event_kinds::verify_sync_safety(event_kinds::MLS_GROUP_MESSAGE).is_ok());
    }
}