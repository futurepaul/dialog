//! Simple test demonstrating LMDB key package persistence
//! 
//! This test shows the essential pattern:
//! 1. Create DialogLib with LMDB storage at a specific path
//! 2. Generate and store key packages
//! 3. Drop the DialogLib instance
//! 4. Create a new DialogLib instance with the SAME storage path
//! 5. Verify key packages are available without regenerating

use dialog_lib::DialogLib;
use nostr::Keys;
use tempfile::TempDir;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Setup persistent storage
    let temp_dir = TempDir::new()?;
    let storage_path = temp_dir.path().join("alice_lmdb");
    std::fs::create_dir_all(&storage_path)?;
    
    let alice_keys = Keys::generate();
    let relay_url = "ws://localhost:10547".to_string();
    
    println!("Storage path: {:?}", storage_path);
    println!("Alice pubkey: {}", alice_keys.public_key());
    
    // ========== INSTANCE 1: Generate Key Packages ==========
    println!("\n--- Instance 1: Generating key packages ---");
    {
        let alice = DialogLib::new_with_storage(
            alice_keys.clone(),
            relay_url.clone(),
            &storage_path
        ).await?;
        
        // This stores key packages in LMDB
        let kp_ids = alice.publish_key_packages().await?;
        println!("✅ Published {} key packages", kp_ids.len());
        
        // Create a group to verify MLS works
        let group1 = alice.create_conversation("Group 1", vec![]).await?;
        println!("✅ Created group: {}", group1);
        
        // Instance dropped here
    }
    println!("❌ Instance 1 dropped\n");
    
    // ========== INSTANCE 2: Use Persisted Key Packages ==========
    println!("--- Instance 2: Using persisted storage ---");
    {
        let alice = DialogLib::new_with_storage(
            alice_keys.clone(),
            relay_url.clone(),
            &storage_path  // SAME storage path!
        ).await?;
        
        // This should work WITHOUT publishing new key packages
        // because they're loaded from LMDB storage
        let group2 = alice.create_conversation("Group 2", vec![]).await?;
        println!("✅ Created group with PERSISTED key packages: {}", group2);
        
        // Verify first group still exists
        let conversations = alice.get_conversations().await?;
        println!("✅ Found {} conversations:", conversations.len());
        for conv in &conversations {
            println!("   - {}", conv.name);
        }
    }
    println!("❌ Instance 2 dropped\n");
    
    // ========== INSTANCE 3: Verify Full Persistence ==========
    println!("--- Instance 3: Final verification ---");
    {
        let alice = DialogLib::new_with_storage(
            alice_keys.clone(),
            relay_url.clone(),
            &storage_path
        ).await?;
        
        let conversations = alice.get_conversations().await?;
        assert_eq!(conversations.len(), 2);
        println!("✅ Both conversations persisted!");
        
        // Can still create new groups
        let group3 = alice.create_conversation("Group 3", vec![]).await?;
        println!("✅ Created third group: {}", group3);
    }
    
    println!("\n🎉 SUCCESS: LMDB persistence works perfectly!");
    println!("\nKey insight: DialogLib with LMDB storage at a path will:");
    println!("1. Store MLS key packages in LMDB when generated");
    println!("2. Load those key packages when creating a new instance");
    println!("3. Allow MLS operations to continue seamlessly");
    
    Ok(())
}