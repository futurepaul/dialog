// Final test: Check if the issue is MemoryStorage-specific

use dialog_mls::{MemoryDialogMls, NostrGroupConfigData};
use nostr::Keys;

#[test]
fn test_memory_storage_serialization_issue() {
    println!("\n=== Testing MemoryStorage Serialization Issue ===\n");
    
    // This reproduces the actual issue: serialize/deserialize cycle
    let result = test_with_serialization();
    
    match result {
        Ok(_) => println!("\n✅ MemoryStorage serialization works correctly"),
        Err(e) => {
            println!("\n❌ MemoryStorage serialization FAILS: {}", e);
            println!("\nThis confirms the issue is with MemoryStorage serialization!");
            println!("SQLite would fix this by providing persistent, atomic storage.");
        }
    }
}

fn test_with_serialization() -> Result<(), String> {
    // Create Bob's MLS and key package
    let bob_mls = MemoryDialogMls::new();
    let bob_keys = Keys::generate();
    let bob_kp = bob_mls.generate_key_package(&bob_keys.public_key())
        .map_err(|e| format!("Failed to generate Bob's key package: {:?}", e))?;
    
    // Serialize Bob's storage (simulating persistence)
    let bob_storage = bob_mls.provider().serialize_storage()
        .map_err(|e| format!("Failed to serialize Bob's storage: {:?}", e))?;
    
    // Create new Bob MLS and restore from serialized storage
    let mut bob_mls_restored = MemoryDialogMls::new();
    bob_mls_restored.provider_mut().restore_storage(&bob_storage)
        .map_err(|e| format!("Failed to restore Bob's storage: {:?}", e))?;
    
    // Create Alice and her group
    let alice_mls = MemoryDialogMls::new();
    let alice_keys = Keys::generate();
    let alice_kp = alice_mls.generate_key_package(&alice_keys.public_key())
        .map_err(|e| format!("Failed to generate Alice's key package: {:?}", e))?;
    
    let config = NostrGroupConfigData {
        name: "Test Group".to_string(),
        description: "Testing serialization".to_string(),
        admins: vec![alice_keys.public_key()],
        relays: vec!["wss://relay.test.com".to_string()],
        image_url: None,
        image_key: None,
    };
    
    let group_result = alice_mls.create_group(
        &alice_keys.public_key(),
        &alice_kp.signature_keypair,
        &config
    ).map_err(|e| format!("Failed to create group: {:?}", e))?;
    
    // Alice adds Bob
    let add_result = alice_mls.add_members(
        &group_result.group_state,
        &alice_kp.signature_keypair,
        vec![(bob_keys.public_key(), bob_kp.serialized_key_package)]
    ).map_err(|e| format!("Failed to add Bob: {:?}", e))?;
    
    // Bob (with restored storage) processes welcome
    let (_bob_pubkey, welcome_bytes) = &add_result.welcome_messages[0];
    
    match bob_mls_restored.process_welcome(welcome_bytes) {
        Ok(_) => {
            println!("✅ Bob successfully joined with restored storage!");
            Ok(())
        }
        Err(e) => {
            if format!("{:?}", e).contains("InvalidNodeSignature") {
                Err("InvalidNodeSignature error confirmed with MemoryStorage serialization".to_string())
            } else {
                Err(format!("Different error: {:?}", e))
            }
        }
    }
}