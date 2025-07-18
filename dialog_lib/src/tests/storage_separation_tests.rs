//! Tests for storage separation functionality
//!
//! These tests verify that private events are properly separated from public events
//! and that the sync safety mechanisms work correctly.

use crate::*;
use crate::test_utils::*;
use crate::event_kinds;
use nostr_sdk::prelude::*;

#[tokio::test]
async fn test_storage_separation_basic() {
    let keys = Keys::generate();
    let store = create_test_store(&keys).await;
    
    // Store a public event
    let public_event = EventBuilder::new(event_kinds::MLS_KEY_PACKAGE, "public key package")
        .sign_with_keys(&keys)
        .unwrap();
    store.store_event(public_event.clone()).await.unwrap();
    
    // Store a private event
    let private_event = EventBuilder::new(event_kinds::MLS_KEY_PACKAGE_BUNDLE, "private key bundle")
        .sign_with_keys(&keys)
        .unwrap();
    store.store_event(private_event.clone()).await.unwrap();
    
    // Verify only public events are returned by get_syncable_events
    let filter = Filter::new()
        .author(keys.public_key());
    
    let syncable = store.backend().get_syncable_events(&filter).unwrap();
    assert_eq!(syncable.len(), 1);
    assert_eq!(syncable[0].id, public_event.id);
    assert_eq!(syncable[0].kind, event_kinds::MLS_KEY_PACKAGE);
}

#[tokio::test]
async fn test_private_events_never_syncable() {
    let keys = Keys::generate();
    let store = create_test_store(&keys).await;
    
    // Store various private events
    let private_kinds = vec![
        event_kinds::MLS_KEY_PACKAGE_BUNDLE,
        event_kinds::MLS_GROUP_STATE_EXTENDED,
        event_kinds::MLS_PROVIDER_STATE,
        event_kinds::CACHE_DECRYPTED_MESSAGE,
        event_kinds::CACHE_GROUP_STATE,
    ];
    
    for kind in private_kinds {
        let event = EventBuilder::new(kind, format!("private data for kind {}", kind))
            .sign_with_keys(&keys)
            .unwrap();
        store.store_event(event).await.unwrap();
    }
    
    // Store one public event
    let public_event = EventBuilder::new(event_kinds::MLS_WELCOME, "welcome message")
        .sign_with_keys(&keys)
        .unwrap();
    store.store_event(public_event).await.unwrap();
    
    // Verify only the public event is syncable
    let filter = Filter::new()
        .author(keys.public_key());
    
    let syncable = store.backend().get_syncable_events(&filter).unwrap();
    assert_eq!(syncable.len(), 1);
    assert_eq!(syncable[0].kind, event_kinds::MLS_WELCOME);
}

#[tokio::test]
async fn test_all_public_kinds_syncable() {
    let keys = Keys::generate();
    let store = create_test_store(&keys).await;
    
    // Store all public event kinds
    let public_kinds = vec![
        (event_kinds::MLS_KEY_PACKAGE, "key package"),
        (event_kinds::MLS_WELCOME, "welcome"),
        (event_kinds::MLS_GROUP_MESSAGE, "group message"),
    ];
    
    for (kind, content) in &public_kinds {
        let event = EventBuilder::new(*kind, *content)
            .sign_with_keys(&keys)
            .unwrap();
        store.store_event(event).await.unwrap();
    }
    
    // Verify all are syncable
    let filter = Filter::new()
        .author(keys.public_key());
    
    let syncable = store.backend().get_syncable_events(&filter).unwrap();
    assert_eq!(syncable.len(), 3);
    
    // Verify all kinds are present
    let syncable_kinds: Vec<Kind> = syncable.iter().map(|e| e.kind).collect();
    for (kind, _) in public_kinds {
        assert!(syncable_kinds.contains(&kind));
    }
}

#[tokio::test]
async fn test_sync_metadata_tracking() {
    let keys = Keys::generate();
    let store = create_test_store(&keys).await;
    
    // Store an event
    let event = EventBuilder::new(event_kinds::MLS_KEY_PACKAGE, "test")
        .sign_with_keys(&keys)
        .unwrap();
    store.store_event(event.clone()).await.unwrap();
    
    // Update sync metadata
    let relay_urls = vec!["wss://relay1.example.com".to_string()];
    store.backend().update_sync_metadata(
        &event.id,
        &relay_urls,
        crate::unified_store::lmdb_backend::SyncStatus::Synced
    ).unwrap();
    
    // In a real implementation, we'd retrieve and verify the metadata
    // For now, just ensure the operation doesn't panic
}

#[test]
fn test_event_kind_classification() {
    // Test is_syncable
    assert!(event_kinds::is_syncable(event_kinds::MLS_KEY_PACKAGE));
    assert!(event_kinds::is_syncable(event_kinds::MLS_WELCOME));
    assert!(event_kinds::is_syncable(event_kinds::MLS_GROUP_MESSAGE));
    
    assert!(!event_kinds::is_syncable(event_kinds::MLS_KEY_PACKAGE_BUNDLE));
    assert!(!event_kinds::is_syncable(event_kinds::MLS_GROUP_STATE_EXTENDED));
    assert!(!event_kinds::is_syncable(event_kinds::MLS_PROVIDER_STATE));
    assert!(!event_kinds::is_syncable(event_kinds::CACHE_DECRYPTED_MESSAGE));
    
    // Test contains_private_keys
    assert!(event_kinds::contains_private_keys(event_kinds::MLS_KEY_PACKAGE_BUNDLE));
    assert!(event_kinds::contains_private_keys(event_kinds::MLS_GROUP_STATE_EXTENDED));
    assert!(event_kinds::contains_private_keys(event_kinds::MLS_PROVIDER_STATE));
    
    assert!(!event_kinds::contains_private_keys(event_kinds::MLS_KEY_PACKAGE));
    assert!(!event_kinds::contains_private_keys(event_kinds::CACHE_DECRYPTED_MESSAGE));
}

#[test]
fn test_verify_sync_safety() {
    // Public events should pass
    assert!(event_kinds::verify_sync_safety(event_kinds::MLS_KEY_PACKAGE).is_ok());
    assert!(event_kinds::verify_sync_safety(event_kinds::MLS_WELCOME).is_ok());
    assert!(event_kinds::verify_sync_safety(event_kinds::MLS_GROUP_MESSAGE).is_ok());
    
    // Private events should fail with appropriate messages
    let result = event_kinds::verify_sync_safety(event_kinds::MLS_KEY_PACKAGE_BUNDLE);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("CRITICAL"));
    
    let result = event_kinds::verify_sync_safety(event_kinds::CACHE_DECRYPTED_MESSAGE);
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("WARNING"));
}

#[tokio::test]
async fn test_storage_separation_with_filters() {
    let keys = Keys::generate();
    let store = create_test_store(&keys).await;
    
    // Store events of different kinds
    let events = vec![
        (event_kinds::MLS_KEY_PACKAGE, "public1"),
        (event_kinds::MLS_KEY_PACKAGE_BUNDLE, "private1"),
        (event_kinds::MLS_WELCOME, "public2"),
        (event_kinds::MLS_GROUP_STATE_EXTENDED, "private2"),
        (event_kinds::MLS_GROUP_MESSAGE, "public3"),
    ];
    
    for (kind, content) in events {
        let event = EventBuilder::new(kind, content)
            .sign_with_keys(&keys)
            .unwrap();
        store.store_event(event).await.unwrap();
    }
    
    // Test filter for specific public kinds
    let filter = Filter::new()
        .kinds(vec![event_kinds::MLS_KEY_PACKAGE, event_kinds::MLS_WELCOME])
        .author(keys.public_key());
    
    let syncable = store.backend().get_syncable_events(&filter).unwrap();
    assert_eq!(syncable.len(), 2);
    
    // Verify correct kinds
    let kinds: Vec<Kind> = syncable.iter().map(|e| e.kind).collect();
    assert!(kinds.contains(&event_kinds::MLS_KEY_PACKAGE));
    assert!(kinds.contains(&event_kinds::MLS_WELCOME));
    assert!(!kinds.contains(&event_kinds::MLS_GROUP_MESSAGE)); // Not in filter
}

#[tokio::test]
async fn test_addressable_event_separation() {
    let keys = Keys::generate();
    let store = create_test_store(&keys).await;
    
    // Store multiple addressable events with d-tags
    for i in 0..3 {
        let event = EventBuilder::new(event_kinds::MLS_KEY_PACKAGE_BUNDLE, format!("bundle {}", i))
            .tag(Tag::custom(TagKind::d(), vec![format!("bundle-{}", i)]))
            .sign_with_keys(&keys)
            .unwrap();
        store.store_event(event).await.unwrap();
    }
    
    // Verify none are syncable
    let filter = Filter::new()
        .author(keys.public_key());
    
    let syncable = store.backend().get_syncable_events(&filter).unwrap();
    assert_eq!(syncable.len(), 0);
    
    // Verify all are stored (in the all events query)
    let all_events = store.backend().get_all_events().unwrap();
    let bundle_events: Vec<_> = all_events.iter()
        .filter(|e| e.kind == event_kinds::MLS_KEY_PACKAGE_BUNDLE && e.pubkey == keys.public_key())
        .collect();
    assert_eq!(bundle_events.len(), 3);
}