use dialog_cli::CliStorage;
use dialog_cli::commands::{connection, identity, contact, group, message};
use nostr::Keys;
use std::time::Duration;
use tokio::time::sleep;
use tempfile::TempDir;

/// Integration test that requires a relay running on localhost:10547
/// Start with: nak serve --verbose
#[tokio::test]
#[ignore = "Requires local relay running on port 10547"]
async fn test_full_relay_messaging_flow() -> Result<(), Box<dyn std::error::Error>> {
    println!("Starting full relay integration test...");
    println!("NOTE: This test requires 'nak serve --verbose' running on port 10547");
    
    let relay_url = "ws://localhost:10547";
    
    // Create temporary directories for Alice and Bob
    let temp_dir = TempDir::new()?;
    
    // Set environment variables to use these directories
    std::env::set_var("HOME", temp_dir.path());
    
    // Create Alice and Bob with new keys
    let alice_keys = Keys::generate();
    let bob_keys = Keys::generate();
    
    println!("\n=== Creating users ===");
    println!("Alice pubkey: {}", alice_keys.public_key());
    println!("Bob pubkey: {}", bob_keys.public_key());
    
    // Create storage instances
    let mut alice_storage = CliStorage::new(alice_keys.clone())?;
    let mut bob_storage = CliStorage::new(bob_keys.clone())?;
    
    // Connect to relay
    println!("\n=== Connecting to relay ===");
    connection::connect(&mut alice_storage, Some(relay_url.to_string())).await?;
    connection::connect(&mut bob_storage, Some(relay_url.to_string())).await?;
    
    // Give connections time to establish
    sleep(Duration::from_secs(1)).await;
    
    // Publish key packages
    println!("\n=== Publishing key packages ===");
    identity::publish_keypackages(&alice_storage, Some(10)).await?;
    println!("Alice published 10 key packages");
    
    identity::publish_keypackages(&bob_storage, Some(10)).await?;
    println!("Bob published 10 key packages");
    
    // Give key packages time to propagate
    sleep(Duration::from_secs(5)).await;
    
    // Add each other as contacts
    println!("\n=== Adding contacts ===");
    contact::add_contact(&alice_storage, &bob_keys.public_key().to_string(), false).await?;
    println!("Alice added Bob as contact");
    
    contact::add_contact(&bob_storage, &alice_keys.public_key().to_string(), false).await?;
    println!("Bob added Alice as contact");
    
    // Alice creates a group
    println!("\n=== Creating group ===");
    group::create_group_with_members(
        &alice_storage,
        "Test Group",
        Some("A test group for integration testing"),
        Some(&bob_keys.public_key().to_string())
    ).await?;
    
    // Get the group ID from Alice's groups
    let alice_groups = alice_storage.mls_service.list_groups().await?;
    assert!(!alice_groups.is_empty(), "Alice should have created a group");
    let group_id = alice_groups[0].clone();
    let group_id_hex = hex::encode(&group_id);
    println!("Alice created group: {}", group_id_hex);
    
    // Give invite time to propagate
    sleep(Duration::from_secs(3)).await;
    
    // Bob checks for invites
    println!("\n=== Checking invites ===");
    group::list_pending_invites(&bob_storage).await?;
    
    // Get the invite group ID from Bob's perspective
    // IMPORTANT: Use same storage path as MLS service to ensure same LMDB backend
    let storage_path = bob_storage.get_storage_path();
    let dialog_lib = dialog_lib::DialogLib::new_with_storage(
        bob_storage.keys.clone(),
        bob_storage.relay_url.clone(),
        storage_path
    ).await?;
    let invite_result = dialog_lib.list_pending_invites().await?;
    
    if invite_result.invites.is_empty() {
        return Err("No invites found for Bob".into());
    }
    
    let invite_group_id = nostr::util::hex::encode(&invite_result.invites[0].group_id);
    println!("Bob found invite for group: {}", invite_group_id);
    
    // Bob accepts the invite
    println!("\n=== Accepting invite ===");
    group::accept_invite(&bob_storage, &invite_group_id).await?;
    println!("Bob accepted invite to group");
    
    // Give acceptance time to propagate and sync
    sleep(Duration::from_secs(2)).await;
    
    // Exchange messages using MLS service directly
    println!("\n=== Exchanging messages ===");
    
    // Alice sends first message
    let msg1_id = alice_storage.mls_service.send_message(&group_id, "Hello Bob! 👋").await?;
    println!("Alice sent: Hello Bob! 👋 (ID: {})", msg1_id);
    sleep(Duration::from_secs(1)).await;
    
    // Bob sends reply
    let msg2_id = bob_storage.mls_service.send_message(&group_id, "Hi Alice! 🎉").await?;
    println!("Bob sent: Hi Alice! 🎉 (ID: {})", msg2_id);
    sleep(Duration::from_secs(1)).await;
    
    // More messages
    let msg3_id = alice_storage.mls_service.send_message(&group_id, "How are you doing?").await?;
    println!("Alice sent: How are you doing? (ID: {})", msg3_id);
    sleep(Duration::from_secs(1)).await;
    
    let msg4_id = bob_storage.mls_service.send_message(&group_id, "Great! This MLS stuff is cool!").await?;
    println!("Bob sent: Great! This MLS stuff is cool! (ID: {})", msg4_id);
    sleep(Duration::from_secs(1)).await;
    
    let msg5_id = alice_storage.mls_service.send_message(&group_id, "Indeed it is! 🔐").await?;
    println!("Alice sent: Indeed it is! 🔐 (ID: {})", msg5_id);
    
    // Give messages time to sync
    sleep(Duration::from_secs(2)).await;
    
    // Fetch and verify messages
    println!("\n=== Fetching messages ===");
    println!("Alice's view:");
    message::fetch_messages(&alice_storage, &group_id_hex, 10, None).await?;
    
    println!("\nBob's view:");
    message::fetch_messages(&bob_storage, &group_id_hex, 10, None).await?;
    
    // Note: The fetch_messages command prints to stdout, so we can't easily verify
    // the messages programmatically. In a real test, we'd need to modify the
    // command to return the messages.
    
    // Disconnect
    println!("\n=== Disconnecting ===");
    connection::disconnect(&mut alice_storage).await?;
    connection::disconnect(&mut bob_storage).await?;
    
    println!("\n✅ Full relay integration test completed successfully!");
    
    Ok(())
}

#[tokio::test]
#[ignore = "Requires local relay running on port 10547"]
async fn test_simple_messaging_with_relay() -> Result<(), Box<dyn std::error::Error>> {
    println!("Starting simple messaging test...");
    
    let relay_url = "ws://localhost:10547";
    let temp_dir = TempDir::new()?;
    std::env::set_var("HOME", temp_dir.path());
    
    // Create two users
    let alice_keys = Keys::generate();
    let bob_keys = Keys::generate();
    
    println!("Alice: {}", alice_keys.public_key());
    println!("Bob: {}", bob_keys.public_key());
    
    // Create storage and connect
    let mut alice_storage = CliStorage::new(alice_keys.clone())?;
    let mut bob_storage = CliStorage::new(bob_keys.clone())?;
    
    connection::connect(&mut alice_storage, Some(relay_url.to_string())).await?;
    connection::connect(&mut bob_storage, Some(relay_url.to_string())).await?;
    sleep(Duration::from_secs(1)).await;
    
    // Publish key packages using the identity command
    identity::publish_keypackages(&alice_storage, Some(5)).await?;
    identity::publish_keypackages(&bob_storage, Some(5)).await?;
    
    sleep(Duration::from_secs(2)).await;
    
    // Alice creates a simple group
    let config = dialog_mls::NostrGroupConfigData {
        name: "Simple Test".to_string(),
        description: "Testing messaging".to_string(),
        admins: vec![alice_keys.public_key()],
        relays: vec![relay_url.to_string()],
        image_url: None,
        image_key: None,
    };
    
    let group_result = alice_storage.mls_service.create_group(config).await?;
    let group_id = group_result.group_state.group_id.clone();
    println!("Created group: {}", hex::encode(&group_id));
    
    // Send a few messages
    alice_storage.mls_service.send_message(&group_id, "Test message 1").await?;
    alice_storage.mls_service.send_message(&group_id, "Test message 2").await?;
    alice_storage.mls_service.send_message(&group_id, "Test message 3").await?;
    
    println!("✅ Simple messaging test completed!");
    
    connection::disconnect(&mut alice_storage).await?;
    connection::disconnect(&mut bob_storage).await?;
    
    Ok(())
}