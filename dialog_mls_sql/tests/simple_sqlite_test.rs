// Simple test to check if SQLite storage works

use dialog_mls_sql::{SqliteDialogMls, NostrGroupConfigData};
use nostr::Keys;
use tempfile::TempDir;

#[test]
fn test_sqlite_basic_flow() {
    println!("\n=== Testing SQLite Storage Basic Flow ===\n");
    
    // Create temp directory for SQLite databases
    let temp_dir = TempDir::new().unwrap();
    let alice_db = temp_dir.path().join("alice.db");
    let bob_db = temp_dir.path().join("bob.db");
    
    println!("Alice DB: {:?}", alice_db);
    println!("Bob DB: {:?}", bob_db);
    
    // Create MLS instances with SQLite
    let alice_mls = SqliteDialogMls::new(&alice_db).unwrap();
    let bob_mls = SqliteDialogMls::new(&bob_db).unwrap();
    
    // Generate keys
    let alice_keys = Keys::generate();
    let bob_keys = Keys::generate();
    
    println!("Alice: {}", alice_keys.public_key());
    println!("Bob: {}", bob_keys.public_key());
    
    // Bob creates key package
    println!("\n1. Bob creates key package...");
    let bob_kp = bob_mls.generate_key_package(&bob_keys.public_key()).unwrap();
    println!("   ✓ Key package created");
    
    // Alice creates her key package
    let alice_kp = alice_mls.generate_key_package(&alice_keys.public_key()).unwrap();
    
    // Alice creates group
    println!("\n2. Alice creates group...");
    let config = NostrGroupConfigData {
        name: "SQLite Test Group".to_string(),
        description: "Testing SQLite storage".to_string(),
        admins: vec![alice_keys.public_key()],
        relays: vec!["wss://relay.test.com".to_string()],
        image_url: None,
        image_key: None,
    };
    
    let group_result = alice_mls.create_group(
        &alice_keys.public_key(),
        &alice_kp.signature_keypair,
        &config
    ).unwrap();
    println!("   ✓ Group created");
    
    // Alice adds Bob
    println!("\n3. Alice adds Bob...");
    let add_result = alice_mls.add_members(
        &group_result.group_state,
        &alice_kp.signature_keypair,
        vec![(bob_keys.public_key(), bob_kp.serialized_key_package)]
    ).unwrap();
    println!("   ✓ Bob added to group");
    println!("   Welcome messages: {}", add_result.welcome_messages.len());
    
    // Bob processes welcome
    println!("\n4. Bob processes welcome...");
    let (_bob_pubkey, welcome_bytes) = &add_result.welcome_messages[0];
    
    match bob_mls.process_welcome(welcome_bytes) {
        Ok(join_result) => {
            println!("   ✅ SUCCESS! Bob joined the group!");
            println!("   Group: {}", join_result.group_metadata.name);
            println!("   Epoch: {}", join_result.group_state.epoch);
            println!("\n🎉 SQLite storage works correctly!");
            
            // Check database files
            assert!(alice_db.exists());
            assert!(bob_db.exists());
            let alice_size = std::fs::metadata(&alice_db).unwrap().len();
            let bob_size = std::fs::metadata(&bob_db).unwrap().len();
            println!("\nDatabase sizes:");
            println!("   Alice: {} bytes", alice_size);
            println!("   Bob: {} bytes", bob_size);
        }
        Err(e) => {
            panic!("❌ FAILED: Bob could not join - {:?}", e);
        }
    }
}