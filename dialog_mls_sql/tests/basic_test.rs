// Test to see if SQLite storage fixes the InvalidNodeSignature issue

use dialog_mls_sql::{SqliteDialogMls, NostrGroupConfigData};
use nostr::Keys;
use tempfile::TempDir;

#[test]
fn test_sqlite_storage_basic() {
    println!("\n=== SQLITE STORAGE TEST ===\n");
    
    // Create temporary directory for SQLite databases  
    let temp_dir = TempDir::new().unwrap();
    let alice_db = temp_dir.path().join("alice.db");
    let bob_db = temp_dir.path().join("bob.db");
    
    println!("Using SQLite databases:");
    println!("  Alice: {:?}", alice_db);
    println!("  Bob: {:?}", bob_db);
    
    // Create SQLite-backed MLS instances
    let alice_mls = SqliteDialogMls::new(&alice_db).unwrap();
    let bob_mls = SqliteDialogMls::new(&bob_db).unwrap();
    
    // Generate keys
    let alice_keys = Keys::generate();
    let bob_keys = Keys::generate();
    
    println!("\nAlice: {}", alice_keys.public_key());
    println!("Bob: {}", bob_keys.public_key());
    
    // Bob creates key package
    println!("\n1. Bob creates key package...");
    let bob_kp = bob_mls.generate_key_package(&bob_keys.public_key()).unwrap();
    println!("   Key package created");
    
    // Alice creates group
    println!("\n2. Alice creates group...");
    let config = NostrGroupConfigData {
        name: "Test SQL Group".to_string(),
        description: "Testing SQLite storage".to_string(),
        admins: vec![alice_keys.public_key()],
        relays: vec!["wss://relay.example.com".to_string()],
        image_url: None,
        image_key: None,
    };
    
    let alice_group = alice_mls.create_group(
        &alice_keys.public_key(),
        &[(bob_keys.public_key(), bob_kp.key_package.clone())],
        config
    ).unwrap();
    println!("   Group created with {} welcome messages", alice_group.welcome_messages.len());
    
    // Bob joins via welcome
    println!("\n3. Bob processes welcome...");
    let (_bob_pubkey, welcome_bytes) = &alice_group.welcome_messages[0];
    
    // Get the key package hash for bob
    let bob_kp_ref = bob_kp.key_package.hash_ref(bob_mls.provider().crypto()).unwrap();
    
    match bob_mls.join_group_from_welcome(welcome_bytes, &[bob_kp_ref]) {
        Ok(join_result) => {
            println!("   ✅ SUCCESS! Bob joined the group!");
            println!("   Group name: {}", join_result.group_metadata.name);
            println!("   Group epoch: {}", join_result.group_state.epoch);
            
            // Test is successful if we get here
            assert_eq!(join_result.group_metadata.name, "Test SQL Group");
        },
        Err(e) => {
            println!("   ❌ FAILED: {:?}", e);
            panic!("Failed to join group: {:?}", e);
        }
    }
    
    // Check if database files were created
    println!("\n4. Checking SQLite databases...");
    assert!(alice_db.exists());
    assert!(bob_db.exists());
    
    let alice_metadata = std::fs::metadata(&alice_db).unwrap();
    let bob_metadata = std::fs::metadata(&bob_db).unwrap();
    
    println!("   Alice DB: {} bytes", alice_metadata.len());
    println!("   Bob DB: {} bytes", bob_metadata.len());
    
    // Both databases should have content
    assert!(alice_metadata.len() > 0);
    assert!(bob_metadata.len() > 0);
}