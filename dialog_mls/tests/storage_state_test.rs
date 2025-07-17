//! Storage state management tests for Dialog MLS
//!
//! These tests are designed to catch subtle storage state issues that could
//! lead to InvalidNodeSignature errors during welcome processing.

use dialog_mls::{DialogMls, NostrGroupConfigData, LmdbDialogMls, MemoryDialogMls};
use dialog_mls::constants::DEFAULT_CIPHERSUITE;
use nostr::Keys;
use tempfile::TempDir;

/// Test that key packages stored and retrieved from different MLS instances
/// maintain their signature integrity (using memory storage for simplicity)
#[test]
fn test_key_package_memory_storage_integrity() {
    // Create two separate MLS instances with memory storage
    let mls1 = MemoryDialogMls::new();
    let mls2 = MemoryDialogMls::new();
    
    // Generate keys and create key package
    let keys = Keys::generate();
    let identity = keys.public_key();
    
    println!("Creating key package for identity: {}", identity);
    let kp_result = mls1.generate_key_package(&identity).unwrap();
    
    // Verify the first instance can parse its own key package
    let parsed_kp1 = mls1.parse_key_package(&kp_result.serialized_key_package).unwrap();
    
    println!("✓ Key package serialization/deserialization works in first instance");
    
    // Try to parse the key package from the second instance
    let parsed_kp2 = mls2.parse_key_package(&kp_result.serialized_key_package).unwrap();
    
    println!("✓ Key package can be parsed by different MLS instance");
    
    // The key packages should be functionally equivalent
    assert_eq!(parsed_kp1.leaf_node().signature_key(), parsed_kp2.leaf_node().signature_key());
    
    println!("✓ Key packages maintain signature key consistency across instances");
}

/// Test that demonstrates the exact storage pattern used in our CLI
/// This should catch any storage inconsistencies in the invite acceptance flow
#[test]
fn test_memory_storage_pattern_simulation() {
    // Alice's setup - use memory storage for simplicity
    let alice_keys = Keys::generate();
    let alice_mls = MemoryDialogMls::new();
    
    // Bob's setup - separate memory storage
    let bob_keys = Keys::generate();
    let bob_mls = MemoryDialogMls::new();
    
    println!("Alice identity: {}", alice_keys.public_key());
    println!("Bob identity: {}", bob_keys.public_key());
    
    // Step 1: Both Alice and Bob create key packages (like publish_keypackages)
    let alice_kp_result = alice_mls.generate_key_package(&alice_keys.public_key()).unwrap();
    let bob_kp_result = bob_mls.generate_key_package(&bob_keys.public_key()).unwrap();
    println!("✓ Alice created key package: {} bytes", alice_kp_result.serialized_key_package.len());
    println!("✓ Bob created key package: {} bytes", bob_kp_result.serialized_key_package.len());
    
    // Step 2: Alice creates group using her own signature keypair
    let group_config = NostrGroupConfigData {
        name: "Test Group".to_string(),
        description: "Storage test group".to_string(),
        admins: vec![alice_keys.public_key()],
        relays: vec!["ws://localhost:10547".to_string()],
        image_url: None,
        image_key: None,
    };
    
    let alice_group_result = alice_mls.create_group(
        &alice_keys.public_key(),
        &alice_kp_result.signature_keypair,  // Alice uses her own signature keypair for group creation
        &group_config,
    ).unwrap();
    
    println!("✓ Alice created group: {} bytes", alice_group_result.group_state.serialized_group.len());
    
    // Step 3: Alice adds Bob as member using his key package
    let members_to_add = vec![(bob_keys.public_key(), bob_kp_result.serialized_key_package.clone())];
    
    let update_result = alice_mls.add_members(
        &alice_group_result.group_state,  // Pass the group state, not serialized bytes
        &alice_kp_result.signature_keypair,  // Alice uses her own signature keypair for adding members
        members_to_add,
    ).unwrap();
    
    println!("✓ Alice added Bob to group. Welcome messages: {}", update_result.welcome_messages.len());
    
    // Step 4: Extract Bob's welcome message
    let bob_welcome = update_result.welcome_messages
        .iter()
        .find(|(pubkey, _)| *pubkey == bob_keys.public_key())
        .expect("Bob should have a welcome message")
        .1
        .clone();
    
    println!("✓ Bob's welcome message: {} bytes", bob_welcome.len());
    
    // Step 5: THIS IS THE CRITICAL TEST - Bob processes welcome
    // Simulate the pattern where Bob uses his existing MLS instance vs a new one
    
    println!("Testing with original Bob MLS instance...");
    let join_result = bob_mls.process_welcome(&bob_welcome);
    
    match join_result {
        Ok(result) => {
            println!("✅ SUCCESS: Bob processed welcome successfully with original instance!");
            println!("   Group metadata: {}", result.group_metadata.name);
            println!("   Group epoch: {}", result.group_state.epoch);
        }
        Err(e) => {
            println!("❌ FAILURE: InvalidNodeSignature with original instance!");
            println!("   Error: {:?}", e);
            panic!("Storage state management issue detected with original instance: {}", e);
        }
    }
    
    // Step 6: Test with a completely new Bob MLS instance (like CLI accept_invite pattern)
    println!("Testing with NEW Bob MLS instance...");
    let bob_mls_new = MemoryDialogMls::new();
    let join_result_new = bob_mls_new.process_welcome(&bob_welcome);
    
    match join_result_new {
        Ok(result) => {
            println!("✅ SUCCESS: Bob processed welcome successfully with new instance!");
            println!("   Group metadata: {}", result.group_metadata.name);
            println!("   Group epoch: {}", result.group_state.epoch);
        }
        Err(e) => {
            println!("❌ EXPECTED FAILURE: InvalidNodeSignature with new instance!");
            println!("   Error: {:?}", e);
            println!("   This is expected because new instance has no key package state");
        }
    }
}

/// Test to verify that signature keypairs are correctly associated 
#[test]
fn test_signature_keypair_consistency() {
    let keys = Keys::generate();
    let identity = keys.public_key();
    
    // Create two separate MLS instances
    let mls1 = MemoryDialogMls::new();
    let mls2 = MemoryDialogMls::new();
    
    // Generate key package with first instance
    let kp_result1 = mls1.generate_key_package(&identity).unwrap();
    
    // Try to parse with second instance
    let parsed_kp = mls2.parse_key_package(&kp_result1.serialized_key_package).unwrap();
    
    // The signature keys should be consistent across instances
    let sig_key1 = kp_result1.signature_keypair.public();
    let sig_key2_bytes = parsed_kp.leaf_node().signature_key().as_slice();
    
    // These should match if serialization is consistent
    if sig_key1 == sig_key2_bytes {
        println!("✅ Signature keys consistent across instances");
    } else {
        println!("❌ Signature key mismatch!");
        println!("   Instance 1: {} bytes", sig_key1.len());
        println!("   Instance 2: {} bytes", sig_key2_bytes.len());
        panic!("Signature keypair serialization inconsistency detected");
    }
}