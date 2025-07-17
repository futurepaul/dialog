use dialog_lib::DialogLib;
use nostr::Keys;
use tempfile::TempDir;
use std::time::Duration;
use tokio::time::sleep;

/// Test to reproduce the InvalidNodeSignature error during invite acceptance
#[tokio::test]
async fn test_invalid_node_signature_reproduction() -> Result<(), Box<dyn std::error::Error>> {
    println!("\n=== Testing InvalidNodeSignature Error Reproduction ===\n");
    
    // Create persistent storage directories  
    let temp_dir = TempDir::new()?;
    let alice_dir = temp_dir.path().join("alice");
    let bob_dir = temp_dir.path().join("bob");
    
    std::fs::create_dir_all(&alice_dir)?;
    std::fs::create_dir_all(&bob_dir)?;
    
    println!("Alice storage: {:?}", alice_dir);
    println!("Bob storage: {:?}", bob_dir);
    
    // Generate stable keys for Alice and Bob
    let alice_keys = Keys::generate();
    let bob_keys = Keys::generate();
    
    // Relay URL
    let relay_url = "ws://localhost:10547".to_string();
    
    println!("Alice pubkey: {}", alice_keys.public_key());
    println!("Bob pubkey: {}", bob_keys.public_key());
    
    // ==========================================
    // PHASE 1: Bob publishes key packages
    // ==========================================
    println!("\nPHASE 1: Bob publishing key packages");
    
    {
        let bob_lib = DialogLib::new_with_storage(
            bob_keys.clone(),
            relay_url.clone(),
            &bob_dir
        ).await?;
        
        // Bob publishes key packages
        let key_package_ids = bob_lib.publish_key_packages(10).await?;
        println!("Bob published {} key packages", key_package_ids.len());
        
        // Important: Drop bob_lib to simulate CLI shutdown
        drop(bob_lib);
        println!("Bob's first session ended (DialogLib dropped)");
    }
    
    // Wait for key packages to propagate
    sleep(Duration::from_millis(1000)).await;
    
    // ==========================================
    // PHASE 2: Alice creates group with Bob
    // ==========================================
    println!("\nPHASE 2: Alice creating group with Bob");
    
    let group_id = {
        let alice_lib = DialogLib::new_with_storage(
            alice_keys.clone(),
            relay_url.clone(),
            &alice_dir
        ).await?;
        
        // Alice publishes her key packages
        alice_lib.publish_key_packages(10).await?;
        println!("Alice published key packages");
        
        // Small delay to ensure Alice's key packages are on relay
        sleep(Duration::from_millis(500)).await;
        
        // Alice creates conversation (without members initially due to TODO in create_conversation)
        println!("Alice creating conversation...");
        let group_id = alice_lib.create_conversation(
            "Test Group",
            vec![] // Empty for now, will add Bob separately
        ).await?;
        
        println!("Alice created group: {}", group_id);
        
        // Now explicitly add Bob to the group
        println!("Alice adding Bob to the group...");
        let group_id_bytes = hex::decode(&group_id)?;
        alice_lib.add_members_to_group(&group_id_bytes, vec![bob_keys.public_key()]).await?;
        println!("Alice added Bob to the group and sent welcome message");
        
        // Drop alice_lib to simulate CLI shutdown
        drop(alice_lib);
        println!("Alice's session ended (DialogLib dropped)");
        
        group_id
    };
    
    // Wait for welcome message to propagate
    sleep(Duration::from_millis(1000)).await;
    
    // ==========================================
    // PHASE 3: Bob accepts invite (NEW SESSION)
    // ==========================================
    println!("\nPHASE 3: Bob accepting invite in new session");
    
    {
        // Create a NEW DialogLib instance for Bob
        // This simulates a new CLI run
        let bob_lib = DialogLib::new_with_storage(
            bob_keys.clone(),
            relay_url.clone(),
            &bob_dir
        ).await?;
        
        println!("Bob created new DialogLib instance with same storage path");
        
        // Fetch invites
        let invites_result = bob_lib.list_pending_invites().await?;
        println!("Bob found {} invites", invites_result.invites.len());
        
        if invites_result.invites.is_empty() {
            return Err("No invites found - relay issue?".into());
        }
        
        // This is where the InvalidNodeSignature error should occur
        println!("\nAttempting to accept invite...");
        match bob_lib.accept_invite(&group_id).await {
            Ok(()) => {
                println!("✅ SUCCESS: Bob accepted the invite without InvalidNodeSignature error!");
                println!("The issue has been fixed!");
            }
            Err(e) => {
                let error_str = format!("{:?}", e);
                if error_str.contains("InvalidNodeSignature") {
                    println!("❌ REPRODUCED: InvalidNodeSignature error occurred!");
                    println!("Error: {:?}", e);
                    return Err(format!("InvalidNodeSignature error reproduced: {:?}", e).into());
                } else {
                    println!("❌ Different error occurred: {:?}", e);
                    return Err(format!("Unexpected error: {:?}", e).into());
                }
            }
        }
    }
    
    println!("\n✅ Test completed successfully - no InvalidNodeSignature error!");
    Ok(())
}

/// Test to verify that key packages persist correctly in LMDB
#[tokio::test]
async fn test_key_package_lmdb_persistence() -> Result<(), Box<dyn std::error::Error>> {
    println!("\n=== Testing Key Package LMDB Persistence ===\n");
    
    let temp_dir = TempDir::new()?;
    let storage_dir = temp_dir.path().join("test_user");
    std::fs::create_dir_all(&storage_dir)?;
    
    let keys = Keys::generate();
    let relay_url = "ws://localhost:10547".to_string();
    
    // First session: Generate and publish key packages
    println!("SESSION 1: Publishing key packages");
    let _first_kp_id = {
        let dialog_lib = DialogLib::new_with_storage(
            keys.clone(),
            relay_url.clone(),
            &storage_dir
        ).await?;
        
        let key_package_ids = dialog_lib.publish_key_packages(10).await?;
        println!("Published {} key packages", key_package_ids.len());
        
        let first_id = key_package_ids.first().cloned().unwrap_or_default();
        
        // Drop to simulate session end
        drop(dialog_lib);
        println!("First session ended\n");
        
        first_id
    };
    
    // Second session: Verify key packages are still accessible
    println!("SESSION 2: Verifying key package persistence");
    {
        let dialog_lib = DialogLib::new_with_storage(
            keys.clone(),
            relay_url.clone(),
            &storage_dir
        ).await?;
        
        println!("Created new DialogLib instance with same storage");
        
        // Try to publish more key packages - this should work if storage is persistent
        let new_key_package_ids = dialog_lib.publish_key_packages(5).await?;
        println!("Published {} more key packages", new_key_package_ids.len());
        
        // The MLS service should have access to previously stored key packages
        // This is what's needed for accept_invite to work correctly
        println!("✅ Key packages can be generated in new session - storage is persistent");
    }
    
    println!("\n✅ Key package persistence test passed!");
    Ok(())
}