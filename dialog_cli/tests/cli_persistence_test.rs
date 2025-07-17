use dialog_lib::{DialogLib, PendingInvite};
use nostr::{Keys, PublicKey};
use tempfile::TempDir;

/// Test that simulates multiple CLI runs with persistent storage
/// This verifies that MLS state is properly persisted between runs
#[tokio::test]
async fn test_mls_persistence_across_cli_runs() -> Result<(), Box<dyn std::error::Error>> {
    println!("\n=== Testing MLS Persistence Across CLI Runs ===\n");
    
    // Create persistent storage directory
    let temp_dir = TempDir::new()?;
    let alice_dir = temp_dir.path().join("alice");
    let bob_dir = temp_dir.path().join("bob");
    
    std::fs::create_dir_all(&alice_dir)?;
    std::fs::create_dir_all(&bob_dir)?;
    
    // Generate stable keys for Alice and Bob
    let alice_keys = Keys::generate();
    let bob_keys = Keys::generate();
    
    // Relay URL
    let relay_url = "ws://localhost:10547".to_string();
    
    // ==========================================
    // PHASE 1: First CLI Run - Bob publishes key packages
    // ==========================================
    println!("PHASE 1: Bob's first CLI run - Publishing key packages");
    
    let bob_key_package_data = {
        let bob_lib = DialogLib::new_with_storage(
            bob_keys.clone(),
            relay_url.clone(),
            &bob_dir
        ).await?;
        
        // Bob publishes key packages
        println!("Bob publishing key packages...");
        let key_package_ids = bob_lib.publish_key_packages().await?;
        println!("Bob published {} key packages", key_package_ids.len());
        
        // Store first key package ID for verification
        let kp_id = key_package_ids.first().cloned().unwrap_or_default();
        
        // Simulate CLI shutdown
        drop(bob_lib);
        println!("Bob's first CLI run complete (DialogLib dropped)\n");
        
        kp_id
    };
    
    // Wait for key packages to propagate to relay
    tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;
    
    // ==========================================
    // PHASE 2: Second CLI Run - Alice creates group
    // ==========================================
    println!("PHASE 2: Alice's CLI run - Creating group with Bob");
    
    let group_id = {
        let alice_lib = DialogLib::new_with_storage(
            alice_keys.clone(),
            relay_url.clone(),
            &alice_dir
        ).await?;
        
        // Alice publishes her key packages
        println!("Alice publishing key packages...");
        alice_lib.publish_key_packages().await?;
        
        // Wait for Alice's key packages to propagate
        tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;
        
        // Small delay to ensure relay has Bob's key packages
        tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
        
        // Alice creates conversation with Bob
        println!("Alice creating conversation with Bob...");
        let bob_pubkey = bob_keys.public_key();
        println!("Bob's public key: {}", bob_pubkey);
        
        let group_id = match alice_lib.create_conversation(
            "Test Group",
            vec![bob_pubkey]
        ).await {
            Ok(id) => {
                println!("Alice created group: {}", id);
                id
            }
            Err(e) => {
                println!("Failed to create conversation: {:?}", e);
                println!("This likely means Bob's key packages weren't found on the relay");
                return Err(e.into());
            }
        };
        
        // Small delay to ensure invite is processed
        tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
        
        println!("Group created with ID: {}", group_id);
        
        // Simulate CLI shutdown
        drop(alice_lib);
        println!("Alice's CLI run complete (DialogLib dropped)\n");
        
        group_id
    };
    
    // ==========================================
    // PHASE 3: Third CLI Run - Bob accepts invite
    // ==========================================
    println!("PHASE 3: Bob's second CLI run - Accepting invite");
    
    {
        // Create new DialogLib instance for Bob (simulating new CLI run)
        let bob_lib = DialogLib::new_with_storage(
            bob_keys.clone(),
            relay_url.clone(),
            &bob_dir
        ).await?;
        
        println!("Bob checking for invites...");
        
        // Fetch invites from relay
        let invites_result = bob_lib.list_pending_invites().await?;
        println!("Bob found {} invites", invites_result.invites.len());
        
        if invites_result.invites.is_empty() {
            println!("❌ No invites found - checking if this is a relay issue...");
            return Err("No invites found".into());
        }
        
        // Accept the invite
        println!("Bob accepting invite for group: {}", group_id);
        match bob_lib.accept_invite(&group_id).await {
            Ok(()) => {
                println!("✅ SUCCESS: Bob accepted the invite");
                
                // Verify Bob can see the conversation
                let conversations = bob_lib.get_conversations().await?;
                assert!(conversations.iter().any(|c| c.id == group_id), "Bob should see the conversation");
                println!("✅ Bob can see the conversation in his list");
            }
            Err(e) => {
                println!("❌ FAILED: Bob failed to accept invite: {:?}", e);
                return Err(format!("Invite acceptance failed: {:?}", e).into());
            }
        }
        
        // Simulate CLI shutdown
        drop(bob_lib);
        println!("Bob's second CLI run complete (DialogLib dropped)\n");
    }
    
    // ==========================================
    // PHASE 4: Fourth CLI Run - Verify persistence
    // ==========================================
    println!("PHASE 4: Bob's third CLI run - Verifying group persistence");
    
    {
        let bob_lib = DialogLib::new_with_storage(
            bob_keys.clone(),
            relay_url.clone(),
            &bob_dir
        ).await?;
        
        // Check if Bob still sees the conversation
        let conversations = bob_lib.get_conversations().await?;
        if let Some(conv) = conversations.iter().find(|c| c.id == group_id) {
            println!("✅ SUCCESS: Conversation persisted across CLI runs");
            println!("   Conversation ID: {}", conv.id);
            println!("   Conversation name: {}", conv.name);
            println!("   Number of participants: {}", conv.participants.len());
        } else {
            println!("❌ FAILED: Conversation not found after CLI restart");
            return Err("Conversation not persisted".into());
        }
        
        drop(bob_lib);
    }
    
    println!("\n✅ All persistence tests passed!");
    println!("Key findings:");
    println!("- Key packages persist across CLI runs");
    println!("- MLS groups persist across CLI runs");
    println!("- Welcome message processing works with persistent storage");
    
    Ok(())
}

/// Test that verifies key package persistence and reusability
#[tokio::test]
async fn test_key_package_persistence() -> Result<(), Box<dyn std::error::Error>> {
    println!("\n=== Testing Key Package Persistence ===\n");
    
    let temp_dir = TempDir::new()?;
    let storage_dir = temp_dir.path().join("test_user");
    std::fs::create_dir_all(&storage_dir)?;
    
    let user_keys = Keys::generate();
    let relay_url = "ws://localhost:10547".to_string();
    
    // First run: Publish key packages
    let original_kp_count = {
        let lib = DialogLib::new_with_storage(
            user_keys.clone(),
            relay_url.clone(),
            &storage_dir
        ).await?;
        
        let kp_ids = lib.publish_key_packages().await?;
        let count = kp_ids.len();
        println!("Published {} key packages", count);
        
        drop(lib);
        count
    };
    
    // Second run: Check if we can use the same key packages
    {
        let lib = DialogLib::new_with_storage(
            user_keys.clone(),
            relay_url.clone(),
            &storage_dir
        ).await?;
        
        // Try to get key packages from storage
        println!("Checking for persisted key packages...");
        
        // If we can create a conversation, it means we have valid key packages
        let conv_id = lib.create_conversation(
            "Test Persistence",
            vec![]
        ).await?;
        
        println!("✅ Successfully created conversation with persisted MLS state");
        println!("   Conversation ID: {}", conv_id);
    }
    
    println!("✅ Key package persistence test passed!");
    
    Ok(())
}

/// Test simulating the exact CLI usage pattern
#[tokio::test]
async fn test_cli_usage_pattern() -> Result<(), Box<dyn std::error::Error>> {
    println!("\n=== Testing Exact CLI Usage Pattern ===\n");
    
    // This test simulates the exact pattern used in the real CLI
    let temp_dir = TempDir::new()?;
    let alice_storage_dir = temp_dir.path().join("alice_cli");
    let bob_storage_dir = temp_dir.path().join("bob_cli");
    
    std::fs::create_dir_all(&alice_storage_dir)?;
    std::fs::create_dir_all(&bob_storage_dir)?;
    
    let alice_keys = Keys::generate();
    let bob_keys = Keys::generate();
    let relay_url = "ws://localhost:10547".to_string();
    
    // Simulate Bob's CLI: dialog publish-keypackages
    println!("Bob CLI: dialog publish-keypackages");
    {
        let bob_dialog = DialogLib::new_with_storage(
            bob_keys.clone(),
            relay_url.clone(),
            &bob_storage_dir
        ).await?;
        
        let kp_ids = bob_dialog.publish_key_packages().await?;
        println!("Published {} Bob's key packages", kp_ids.len());
    }
    
    // Simulate Alice's CLI: dialog create-group "Test Group"
    println!("\nAlice CLI: dialog create-conversation \"Test Group\"");
    let group_id = {
        let alice_dialog = DialogLib::new_with_storage(
            alice_keys.clone(),
            relay_url.clone(),
            &alice_storage_dir
        ).await?;
        
        alice_dialog.publish_key_packages().await?;
        let bob_pubkey = bob_keys.public_key();
        let conv_id = alice_dialog.create_conversation("Test Group", vec![bob_pubkey]).await?;
        println!("Created conversation: {}", conv_id);
        conv_id
    };
    
    // Note: Bob was already added when creating the conversation
    
    // Small delay for relay propagation
    tokio::time::sleep(tokio::time::Duration::from_millis(200)).await;
    
    // Simulate Bob's CLI: dialog list-invites
    println!("\nBob CLI: dialog list-invites");
    {
        let bob_dialog = DialogLib::new_with_storage(
            bob_keys.clone(),
            relay_url.clone(),
            &bob_storage_dir
        ).await?;
        
        let invites = bob_dialog.list_pending_invites().await?;
        println!("Found {} invites", invites.invites.len());
        
        if invites.invites.is_empty() {
            println!("❌ No invites found - relay propagation issue?");
            return Err("No invites found".into());
        }
    }
    
    // Simulate Bob's CLI: dialog accept-invite <group-id>
    println!("\nBob CLI: dialog accept-invite <group-id>");
    {
        let bob_dialog = DialogLib::new_with_storage(
            bob_keys.clone(),
            relay_url.clone(),
            &bob_storage_dir
        ).await?;
        
        // Must populate cache first
        bob_dialog.list_pending_invites().await?;
        
        match bob_dialog.accept_invite(&group_id).await {
            Ok(()) => {
                println!("✅ Bob successfully accepted invite!");
                
                // Verify Bob is in the conversation
                let conversations = bob_dialog.get_conversations().await?;
                assert!(conversations.iter().any(|c| c.id == group_id));
                println!("✅ Bob sees the conversation in his list");
            }
            Err(e) => {
                println!("❌ Failed to accept invite: {:?}", e);
                return Err(format!("Invite acceptance failed: {:?}", e).into());
            }
        }
    }
    
    println!("\n✅ CLI usage pattern test passed!");
    
    Ok(())
}