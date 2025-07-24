// Minimal test: SQLite storage basic functionality

use dialog_mls_sql::{SqliteDialogMls, NostrGroupConfigData};
use nostr::Keys;
use tempfile::TempDir;

#[test] 
fn test_sqlite_storage_minimal() {
    println!("\n=== Minimal SQLite Storage Test ===\n");
    
    // Create temp directory for SQLite databases
    let temp_dir = TempDir::new().unwrap();
    let db_path = temp_dir.path().join("test.db");
    
    println!("Database: {:?}", db_path);
    
    // Create MLS instance with SQLite
    let mls = SqliteDialogMls::new(&db_path).unwrap();
    
    // Generate keys
    let keys = Keys::generate();
    println!("User: {}", keys.public_key());
    
    // Create key package
    println!("\n1. Creating key package...");
    match mls.generate_key_package(&keys.public_key()) {
        Ok(kp) => {
            println!("   ✅ Key package created successfully");
            println!("   Size: {} bytes", kp.serialized_key_package.len());
            
            // Try to create the same key package again to see if that's the issue
            println!("\n2. Creating second key package...");
            match mls.generate_key_package(&keys.public_key()) {
                Ok(kp2) => {
                    println!("   ✅ Second key package created");
                    println!("   Size: {} bytes", kp2.serialized_key_package.len());
                    
                    // Now test group creation
                    println!("\n3. Creating group...");
                    let config = NostrGroupConfigData {
                        name: "Test Group".to_string(),
                        description: "Testing SQLite".to_string(),
                        admins: vec![keys.public_key()],
                        relays: vec!["wss://relay.test.com".to_string()],
                        image_url: None,
                        image_key: None,
                    };
                    
                    match mls.create_group(&keys.public_key(), &kp.signature_keypair, &config) {
                        Ok(group) => {
                            println!("   ✅ Group created successfully!");
                            println!("   Group ID: {} bytes", group.group_state.group_id.len());
                            println!("   Epoch: {}", group.group_state.epoch);
                            
                            // Check database file
                            let metadata = std::fs::metadata(&db_path).unwrap();
                            println!("\n4. Database size: {} bytes", metadata.len());
                            
                            println!("\n🎉 SQLite storage is working!");
                        }
                        Err(e) => {
                            println!("   ❌ Failed to create group: {:?}", e);
                            panic!("Group creation failed");
                        }
                    }
                }
                Err(e) => {
                    println!("   ❌ Failed to create second key package: {:?}", e);
                    println!("   This might be due to duplicate key storage");
                    panic!("Second key package creation failed");
                }
            }
        }
        Err(e) => {
            println!("   ❌ Failed to create key package: {:?}", e);
            panic!("Key package creation failed");
        }
    }
}