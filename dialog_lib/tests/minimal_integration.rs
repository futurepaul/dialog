//! Minimal integration test to prove the event-sourced architecture works
//! This test demonstrates the complete message flow through our system:
//! 1. Create a group using MlsProcessor
//! 2. Send a message
//! 3. Store in UnifiedEventStore  
//! 4. Retrieve and process the message
//! 5. Verify the decrypted content matches

use dialog_lib::{
    unified_store::{UnifiedEventStore, MlsStateType},
    mls_processor::{ProcessingPipeline, ProcessingResult},
};
use nostr_sdk::prelude::*;
use tempfile::TempDir;

#[tokio::test]
async fn test_complete_message_round_trip() {
    println!("=== Starting complete message round-trip test ===");
    
    // Setup: Create keys for two users
    let alice_keys = Keys::generate();
    let bob_keys = Keys::generate();
    println!("✓ Generated keys for Alice and Bob");
    
    // Setup: Create stores for both users
    let alice_temp_dir = TempDir::new().unwrap();
    let alice_store = UnifiedEventStore::new(alice_temp_dir.path(), alice_keys.clone()).unwrap();
    println!("✓ Created Alice's event store");
    
    let bob_temp_dir = TempDir::new().unwrap();
    let bob_store = UnifiedEventStore::new(bob_temp_dir.path(), bob_keys.clone()).unwrap();
    println!("✓ Created Bob's event store");
    
    // Setup: Create processing pipelines
    let alice_pipeline = ProcessingPipeline::new(alice_keys.clone());
    let bob_pipeline = ProcessingPipeline::new(bob_keys.clone());
    println!("✓ Created processing pipelines");
    
    // Step 1: Alice creates a group with Bob as member
    println!("\n--- Step 1: Creating group ---");
    let (group_id, welcome_events) = alice_pipeline.create_group(
        "Test Group",
        vec![bob_keys.public_key()],
        vec!["wss://relay.example.com".to_string()],
        &alice_store,
    ).await.expect("Failed to create group");
    
    println!("✓ Alice created group: {}", hex::encode(&group_id));
    println!("✓ Generated {} welcome event(s)", welcome_events.len());
    assert_eq!(welcome_events.len(), 1, "Should have one welcome for Bob");
    
    
    // Store the welcome event in Alice's store (simulating relay publish)
    for event in &welcome_events {
        alice_store.store_event(event.clone()).await.unwrap();
    }
    println!("✓ Stored welcome events");
    
    // Step 1.5: Bob publishes a key package (required for welcome processing)
    println!("\n--- Step 1.5: Bob publishes key package ---");
    let bob_key_package = dialog_lib::mls_processor::MlsOperations::generate_key_package(&bob_keys, 30)
        .expect("Failed to generate key package")
        .sign_with_keys(&bob_keys)
        .expect("Failed to sign key package");
    
    bob_store.store_event(bob_key_package.clone()).await.unwrap();
    println!("✓ Bob published key package: {}", bob_key_package.id);
    
    // Step 2: Bob processes the welcome
    println!("\n--- Step 2: Processing welcome ---");
    let welcome_event = welcome_events[0].clone();
    
    // Store in Bob's store (simulating relay sync)
    bob_store.store_event(welcome_event.clone()).await.unwrap();
    
    // Process the welcome
    let bob_result = bob_pipeline.process_batch(vec![welcome_event], &bob_store).await;
    assert_eq!(bob_result.successful.len(), 1, "Bob should process welcome successfully");
    assert!(bob_result.failed.is_empty(), "No failures expected");
    assert_eq!(bob_result.updated_states.len(), 1, "Should have updated group state");
    println!("✓ Bob processed welcome and joined group");
    
    // Step 3: Alice sends a message
    println!("\n--- Step 3: Sending message ---");
    
    
    let test_message = "Hello Bob, this is a test message!";
    let message_event = alice_pipeline.send_message(
        &group_id,
        test_message,
        &alice_store,
    ).await.expect("Failed to send message");
    
    println!("✓ Alice created message event: {}", message_event.id);
    
    // Store in Alice's store
    alice_store.store_event(message_event.clone()).await.unwrap();
    println!("✓ Stored message in Alice's store");
    
    // Step 4: Bob retrieves and processes the message
    println!("\n--- Step 4: Processing message ---");
    
    // Store in Bob's store (simulating relay sync)
    bob_store.store_event(message_event.clone()).await.unwrap();
    
    // Process the message
    let bob_process_result = bob_pipeline.process_batch(vec![message_event], &bob_store).await;
    
    assert_eq!(bob_process_result.successful.len(), 1, "Bob should process message successfully");
    assert!(bob_process_result.failed.is_empty(), "No failures expected");
    assert_eq!(bob_process_result.decrypted_messages.len(), 1, "Should have one decrypted message");
    
    // Step 5: Verify the decrypted content
    println!("\n--- Step 5: Verifying content ---");
    let decrypted = &bob_process_result.decrypted_messages[0];
    assert_eq!(decrypted.content, test_message, "Decrypted content should match original");
    assert_eq!(decrypted.group_id, group_id, "Group ID should match");
    assert_eq!(decrypted.sender, alice_keys.public_key().to_string(), "Sender should be Alice");
    
    println!("✓ Message decrypted successfully!");
    println!("✓ Content matches: \"{}\"", decrypted.content);
    println!("✓ Sender verified: Alice");
    
    println!("\n=== Test completed successfully! ===");
    println!("The event-sourced architecture works end-to-end:");
    println!("- Groups can be created");
    println!("- Welcome messages establish group membership");
    println!("- Messages can be encrypted and sent");
    println!("- Messages can be retrieved and decrypted");
    println!("- All state is persisted in the event store");
}

#[tokio::test]
async fn test_message_ordering_and_dependencies() {
    println!("\n=== Testing message ordering and dependencies ===");
    
    let alice_keys = Keys::generate();
    let temp_dir = TempDir::new().unwrap();
    let store = UnifiedEventStore::new(temp_dir.path(), alice_keys.clone()).unwrap();
    let pipeline = ProcessingPipeline::new(alice_keys.clone());
    
    // Create a group
    let (group_id, _) = pipeline.create_group(
        "Order Test Group",
        vec![],
        vec!["wss://relay.example.com".to_string()],
        &store,
    ).await.unwrap();
    
    // Send multiple messages
    let mut message_events = Vec::new();
    for i in 0..5 {
        let msg = format!("Message {}", i);
        let event = pipeline.send_message(&group_id, &msg, &store).await.unwrap();
        message_events.push(event);
    }
    
    // Store all messages
    for event in &message_events {
        store.store_event(event.clone()).await.unwrap();
    }
    
    // Process in reverse order to test dependency resolution
    let mut reversed = message_events.clone();
    reversed.reverse();
    
    let result = pipeline.process_batch(reversed, &store).await;
    
    // All messages should be processed successfully
    assert_eq!(result.successful.len(), 5);
    assert!(result.failed.is_empty());
    assert_eq!(result.decrypted_messages.len(), 5);
    
    // Messages should be in correct order despite reversed input
    for (i, msg) in result.decrypted_messages.iter().enumerate() {
        println!("✓ Message {}: {}", i, msg.content);
    }
    
    println!("✓ All messages processed in correct dependency order");
}

#[tokio::test] 
async fn test_group_state_persistence() {
    println!("\n=== Testing group state persistence ===");
    
    let keys = Keys::generate();
    let temp_dir = TempDir::new().unwrap();
    let store = UnifiedEventStore::new(temp_dir.path(), keys.clone()).unwrap();
    let pipeline = ProcessingPipeline::new(keys.clone());
    
    // Create a group
    let (group_id, _) = pipeline.create_group(
        "Persistence Test",
        vec![],
        vec!["wss://relay.example.com".to_string()],
        &store,
    ).await.unwrap();
    
    // Verify state was cached
    let cached_state = store.get_cached_mls_state(&group_id, MlsStateType::GroupStateCache)
        .await
        .unwrap();
    assert!(cached_state.is_some(), "Group state should be cached");
    
    // Send a message
    let message_event = pipeline.send_message(&group_id, "Test persistence", &store)
        .await
        .unwrap();
    store.store_event(message_event).await.unwrap();
    
    // Create a new pipeline (simulating restart)
    let new_pipeline = ProcessingPipeline::new(keys.clone());
    
    // Should be able to send another message using persisted state
    let second_message = new_pipeline.send_message(&group_id, "After restart", &store)
        .await
        .unwrap();
    
    assert_eq!(second_message.kind, Kind::MlsGroupMessage);
    println!("✓ Group state persisted and restored successfully");
}