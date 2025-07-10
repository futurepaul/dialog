use dialog_lib::{UnifiedEventStore, MlsStateType};
use nostr_sdk::prelude::*;
use tempfile::TempDir;

#[tokio::test]
#[ignore] // Run with: cargo test -p dialog_lib test_with_local_relay -- --ignored
async fn test_with_local_relay() {
    println!("Testing with local relay...");
    println!("Make sure you have started: nak serve --verbose");
    
    let relay_url = "ws://localhost:10547";
    let keys = Keys::generate();
    
    // Create client and connect to relay
    let client = Client::new(&keys);
    client.add_relay(relay_url).await.unwrap();
    client.connect().await;
    
    // Wait for connection
    tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
    
    // Create unified store
    let temp_dir = TempDir::new().unwrap();
    let store = UnifiedEventStore::new(temp_dir.path(), keys.clone()).unwrap();
    
    // Create and store a test event locally
    let event = EventBuilder::new(Kind::TextNote, "test with local relay")
        .sign_with_keys(&keys)
        .unwrap();
    
    store.store_event(event.clone()).await.unwrap();
    println!("✓ Stored event locally: {}", event.id);
    
    // Publish to relay
    client.send_event(event.clone()).await.unwrap();
    println!("✓ Published event to relay");
    
    // Subscribe and fetch back
    let filter = Filter::new()
        .author(keys.public_key())
        .kind(Kind::TextNote)
        .since(Timestamp::now() - 60); // Last minute
    
    let events = client.get_events_of(vec![filter], None).await.unwrap();
    assert!(!events.is_empty());
    assert_eq!(events[0].id, event.id);
    println!("✓ Retrieved event from relay");
    
    client.disconnect().await.unwrap();
}

#[tokio::test]
async fn test_mls_event_flow_simulation() {
    println!("\nTesting MLS event flow simulation...");
    
    let alice_keys = Keys::generate();
    let bob_keys = Keys::generate();
    
    // Create stores for Alice and Bob
    let alice_temp = TempDir::new().unwrap();
    let bob_temp = TempDir::new().unwrap();
    let alice_store = UnifiedEventStore::new(alice_temp.path(), alice_keys.clone()).unwrap();
    let bob_store = UnifiedEventStore::new(bob_temp.path(), bob_keys.clone()).unwrap();
    
    let group_id = b"test_group_123";
    
    // Alice creates group-related events
    println!("\nAlice creating group...");
    
    // 1. Key package
    let alice_key_package = EventBuilder::new(Kind::MlsKeyPackage, "alice key package")
        .tags([Tag::parse(["h", &hex::encode(group_id)]).unwrap()])
        .sign_with_keys(&alice_keys)
        .unwrap();
    
    alice_store.store_event(alice_key_package.clone()).await.unwrap();
    println!("✓ Alice stored key package");
    
    // 2. Welcome message for Bob
    let welcome_tag_h = Tag::parse(["h", &hex::encode(group_id)]).unwrap();
    let welcome_tag_p = Tag::event(bob_keys.public_key());
    
    let welcome = EventBuilder::new(Kind::MlsWelcome, "welcome to group")
        .tags([welcome_tag_h, welcome_tag_p])
        .sign_with_keys(&alice_keys)
        .unwrap();
    
    alice_store.store_event(welcome.clone()).await.unwrap();
    println!("✓ Alice created welcome for Bob");
    
    // Cache group state
    alice_store.cache_mls_state(
        group_id,
        MlsStateType::GroupStateCache,
        b"alice_group_state".to_vec()
    ).await.unwrap();
    println!("✓ Alice cached group state");
    
    // Simulate Bob receiving events (in a real scenario, these would come from relay)
    println!("\nBob processing events...");
    
    // Bob stores received events
    bob_store.store_event(alice_key_package).await.unwrap();
    bob_store.store_event(welcome).await.unwrap();
    
    // Bob queries MLS events for the group
    let bob_events = bob_store.get_mls_events_for_group(group_id).await.unwrap();
    assert_eq!(bob_events.len(), 2);
    println!("✓ Bob received {} MLS events", bob_events.len());
    
    // Bob caches his group state after processing
    bob_store.cache_mls_state(
        group_id,
        MlsStateType::GroupStateCache,
        b"bob_group_state".to_vec()
    ).await.unwrap();
    println!("✓ Bob cached group state");
    
    // Verify both have the group in their list
    let alice_groups = alice_store.get_all_groups().await.unwrap();
    let bob_groups = bob_store.get_all_groups().await.unwrap();
    
    assert!(alice_groups.contains(&group_id.to_vec()));
    assert!(bob_groups.contains(&group_id.to_vec()));
    println!("✓ Both Alice and Bob have the group");
    
    println!("\n✅ MLS event flow simulation completed!");
}

#[tokio::test]
async fn test_lmdb_persistence() {
    println!("\nTesting LMDB persistence...");
    
    let temp_dir = TempDir::new().unwrap();
    let db_path = temp_dir.path().join("test_db");
    let keys = Keys::generate();
    
    // Create events in first store instance
    {
        let store = UnifiedEventStore::new(&db_path, keys.clone()).unwrap();
        
        for i in 0..5 {
            let event = EventBuilder::new(Kind::TextNote, format!("message {}", i))
                .sign_with_keys(&keys)
                .unwrap();
            store.store_event(event).await.unwrap();
        }
        
        let group_id = b"persistent_group";
        store.cache_mls_state(
            group_id,
            MlsStateType::GroupStateCache,
            b"persisted_state".to_vec()
        ).await.unwrap();
        
        println!("✓ Stored 5 events and cached state");
    }
    
    // Open new store instance and verify persistence
    {
        let store = UnifiedEventStore::new(&db_path, keys).unwrap();
        
        let events = store.query_events(Filter::new().kind(Kind::TextNote)).await.unwrap();
        assert_eq!(events.len(), 5);
        println!("✓ Retrieved {} persisted events", events.len());
        
        let cached_state = store.get_cached_mls_state(
            b"persistent_group",
            MlsStateType::GroupStateCache
        ).await.unwrap();
        assert_eq!(cached_state, Some(b"persisted_state".to_vec()));
        println!("✓ Retrieved persisted MLS state");
    }
    
    println!("\n✅ LMDB persistence test completed!");
}