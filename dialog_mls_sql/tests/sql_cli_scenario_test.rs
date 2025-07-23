use dialog_mls_sql::{SqlDialogMls, NostrGroupConfigData};
use nostr::Keys;
use tempfile::TempDir;

#[tokio::test]
async fn test_cli_scenario_with_sql_storage() {
    println!("\n=== SQL CLI SCENARIO TEST ===\n");
    
    // Create temp directories for Alice and Bob's databases
    let alice_dir = TempDir::new().unwrap();
    let bob_dir = TempDir::new().unwrap();
    
    let alice_db = alice_dir.path().join("alice.db");
    let bob_db = bob_dir.path().join("bob.db");
    
    // Generate keys
    let alice_keys = Keys::generate();
    let bob_keys = Keys::generate();
    
    println!("Alice pubkey: {}", alice_keys.public_key());
    println!("Bob pubkey: {}", bob_keys.public_key());
    
    // Create Alice's MLS instance with SQL storage
    println!("\n--- Creating Alice's MLS instance ---");
    let mut alice_mls = SqlDialogMls::new(&alice_db).unwrap();
    
    // Create Bob's MLS instance with SQL storage
    println!("\n--- Creating Bob's MLS instance ---");
    let mut bob_mls = SqlDialogMls::new(&bob_db).unwrap();
    
    // Bob creates a key package
    println!("\n--- Bob creating key package ---");
    let bob_kp_result = bob_mls.create_key_package(bob_keys.clone()).unwrap();
    println!("Bob's key package hash_ref: {:?}", bob_kp_result.hash_ref);
    
    // Alice creates a group
    println!("\n--- Alice creating group ---");
    let config = NostrGroupConfigData {
        name: "Test Group".to_string(),
        description: Some("Testing SQL storage".to_string()),
        relay_list: vec!["ws://localhost:10547".to_string()],
    };
    
    let alice_state = alice_mls.create_group(alice_keys.clone(), &config).unwrap();
    let group_id = alice_state.group_id.clone();
    println!("Created group with ID: {:?}", hex::encode(&group_id));
    
    // Alice adds Bob to the group
    println!("\n--- Alice adding Bob to group ---");
    let add_result = alice_mls.add_members(
        alice_keys.clone(),
        alice_state,
        vec![bob_kp_result.key_package],
    ).unwrap();
    
    println!("Alice's epoch after add: {}", add_result.new_state.epoch);
    println!("Welcome messages: {}", add_result.commit_output.welcome_messages.len());
    
    // Bob processes the welcome
    println!("\n--- Bob processing welcome ---");
    let welcome = add_result.commit_output.welcome_messages[0].clone();
    
    match bob_mls.process_welcome(bob_keys.clone(), welcome, vec![]) {
        Ok(bob_state) => {
            println!("✅ Bob successfully joined the group!");
            println!("Bob's epoch: {}", bob_state.epoch);
            println!("Bob's group ID: {:?}", hex::encode(&bob_state.group_id));
            
            // Verify the group IDs match
            assert_eq!(bob_state.group_id, group_id);
            assert_eq!(bob_state.epoch, add_result.new_state.epoch);
        }
        Err(e) => {
            println!("❌ Bob failed to process welcome: {:?}", e);
            panic!("Test failed: {:?}", e);
        }
    }
    
    println!("\n✅ SQL storage test completed successfully!");
}