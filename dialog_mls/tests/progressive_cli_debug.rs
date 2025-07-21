//! Progressive CLI debugging tests
//! 
//! Each test adds more CLI-like behavior to isolate the InvalidNodeSignature issue

use dialog_mls::{MemoryDialogMls, NostrGroupConfigData};
use nostr::{Keys, SecretKey};
use openmls::prelude::KeyPackageBundle;
use openmls_traits::storage::StorageProvider;
use std::str::FromStr;
use tempfile::TempDir;

/// Phase 1: Test with file-based persistence (like CLI)
#[tokio::test]
async fn test_phase1_file_persistence() -> Result<(), Box<dyn std::error::Error>> {
    println!("🔬 Phase 1: Testing with file-based persistence");
    
    // Create temporary directory for storage files
    let temp_dir = TempDir::new()?;
    let storage_path = temp_dir.path().join("bob_storage.dat");
    
    println!("Storage path: {}", storage_path.display());
    
    // Use same deterministic keys as minimal repro
    let bob_secret = SecretKey::from_str("1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef")?;
    let bob_keys = Keys::new(bob_secret);
    let bob_pubkey = bob_keys.public_key();

    println!("1. Creating KeyPackage and storing to file");
    let fresh_mls = MemoryDialogMls::new();
    let fresh_key_package = fresh_mls.generate_key_package(&bob_pubkey)?;
    let hash_ref = fresh_key_package.key_package.hash_ref(fresh_mls.provider().crypto())?;
    
    // Serialize to file (like CLI does)
    let serialized_data = fresh_mls.provider().serialize_storage()?;
    std::fs::write(&storage_path, &serialized_data)?;
    println!("   Wrote {} bytes to file", serialized_data.len());

    println!("2. Loading storage from file in new context");
    let mut restored_mls = MemoryDialogMls::new();
    let file_data = std::fs::read(&storage_path)?;
    restored_mls.provider_mut().restore_storage(&file_data)?;
    println!("   Loaded {} bytes from file", file_data.len());
    
    // Test the key package survived file persistence
    let bundle_restored: Option<KeyPackageBundle> = restored_mls.provider().storage().key_package(&hash_ref)?;
    assert!(bundle_restored.is_some(), "Key package should survive file persistence");
    
    println!("3. Testing cryptographic functionality after file persistence");
    
    // Alice creates group (same as minimal repro)
    let alice_secret = SecretKey::from_str("abcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890")?;
    let alice_keys = Keys::new(alice_secret);
    let alice_pubkey = alice_keys.public_key();
    
    let alice_mls = MemoryDialogMls::new();
    let alice_key_package = alice_mls.generate_key_package(&alice_pubkey)?;
    
    let group_config = NostrGroupConfigData {
        name: "File Persistence Test".to_string(),
        description: "Testing file-based storage".to_string(),
        admins: vec![alice_pubkey],
        relays: vec!["ws://localhost:10547".to_string()],
        image_url: None,
        image_key: None,
    };
    
    let group_result = alice_mls.create_group(&alice_pubkey, &alice_key_package.signature_keypair, &group_config)?;
    let bob_key_packages = vec![(bob_pubkey, fresh_key_package.serialized_key_package)];
    let add_result = alice_mls.add_members(&group_result.group_state, &alice_key_package.signature_keypair, bob_key_packages)?;

    // Test welcome processing with file-restored storage
    let bob_welcome = add_result.welcome_messages.iter()
        .find(|(pk, _)| *pk == bob_pubkey)
        .ok_or("No welcome for Bob")?;

    println!("4. Processing welcome with file-restored storage...");
    match restored_mls.process_welcome(&bob_welcome.1) {
        Ok(_) => {
            println!("   ✅ SUCCESS! File persistence works correctly");
            Ok(())
        }
        Err(e) => {
            println!("   ❌ FAILED! File persistence caused corruption: {:?}", e);
            Err(format!("File persistence test failed: {}", e).into())
        }
    }
}

/// Phase 2: Test with random keys (like CLI) instead of deterministic keys
#[tokio::test] 
async fn test_phase2_random_keys() -> Result<(), Box<dyn std::error::Error>> {
    println!("🔬 Phase 2: Testing with random key generation (like CLI)");
    
    // Generate random keys like the CLI does
    let bob_keys = Keys::generate();
    let bob_pubkey = bob_keys.public_key();
    println!("Random Bob pubkey: {}", bob_pubkey);

    let fresh_mls = MemoryDialogMls::new();
    let fresh_key_package = fresh_mls.generate_key_package(&bob_pubkey)?;
    
    println!("1. Serialize/deserialize with random keys");
    let serialized_data = fresh_mls.provider().serialize_storage()?;
    let mut restored_mls = MemoryDialogMls::new();
    restored_mls.provider_mut().restore_storage(&serialized_data)?;
    
    // Test welcome processing with random keys
    let alice_keys = Keys::generate();
    let alice_pubkey = alice_keys.public_key();
    let alice_mls = MemoryDialogMls::new();
    let alice_key_package = alice_mls.generate_key_package(&alice_pubkey)?;
    
    let group_config = NostrGroupConfigData {
        name: "Random Keys Test".to_string(),
        description: "Testing with random key generation".to_string(),
        admins: vec![alice_pubkey],
        relays: vec!["ws://localhost:10547".to_string()],
        image_url: None,
        image_key: None,
    };
    
    let group_result = alice_mls.create_group(&alice_pubkey, &alice_key_package.signature_keypair, &group_config)?;
    let bob_key_packages = vec![(bob_pubkey, fresh_key_package.serialized_key_package)];
    let add_result = alice_mls.add_members(&group_result.group_state, &alice_key_package.signature_keypair, bob_key_packages)?;

    let bob_welcome = add_result.welcome_messages.iter()
        .find(|(pk, _)| *pk == bob_pubkey)
        .ok_or("No welcome for Bob")?;

    println!("2. Processing welcome with random keys...");
    match restored_mls.process_welcome(&bob_welcome.1) {
        Ok(_) => {
            println!("   ✅ SUCCESS! Random keys work correctly");
            Ok(())
        }
        Err(e) => {
            println!("   ❌ FAILED! Random keys caused issue: {:?}", e);
            Err(format!("Random keys test failed: {}", e).into())
        }
    }
}

/// Phase 3: Test with multiple serialize/deserialize cycles
#[tokio::test]
async fn test_phase3_multiple_cycles() -> Result<(), Box<dyn std::error::Error>> {
    println!("🔬 Phase 3: Testing with multiple persistence cycles");
    
    let bob_keys = Keys::generate();
    let bob_pubkey = bob_keys.public_key();

    let mut current_mls = MemoryDialogMls::new();
    let fresh_key_package = current_mls.generate_key_package(&bob_pubkey)?;
    let hash_ref = fresh_key_package.key_package.hash_ref(current_mls.provider().crypto())?;
    
    // Perform multiple persistence cycles (like CLI does during multiple operations)
    for cycle in 1..=3 {
        println!("Persistence cycle {}", cycle);
        
        let serialized = current_mls.provider().serialize_storage()?;
        let mut new_mls = MemoryDialogMls::new();
        new_mls.provider_mut().restore_storage(&serialized)?;
        current_mls = new_mls;
        
        // Verify key package still exists
        let bundle: Option<KeyPackageBundle> = current_mls.provider().storage().key_package(&hash_ref)?;
        assert!(bundle.is_some(), "Key package should survive cycle {}", cycle);
    }
    
    println!("3. Testing welcome processing after {} cycles", 3);
    
    // Test cryptographic functionality after multiple cycles
    let alice_keys = Keys::generate();
    let alice_pubkey = alice_keys.public_key();
    let alice_mls = MemoryDialogMls::new();
    let alice_key_package = alice_mls.generate_key_package(&alice_pubkey)?;
    
    let group_config = NostrGroupConfigData {
        name: "Multiple Cycles Test".to_string(),
        description: "Testing multiple persistence cycles".to_string(),
        admins: vec![alice_pubkey],
        relays: vec!["ws://localhost:10547".to_string()],
        image_url: None,
        image_key: None,
    };
    
    let group_result = alice_mls.create_group(&alice_pubkey, &alice_key_package.signature_keypair, &group_config)?;
    let bob_key_packages = vec![(bob_pubkey, fresh_key_package.serialized_key_package)];
    let add_result = alice_mls.add_members(&group_result.group_state, &alice_key_package.signature_keypair, bob_key_packages)?;

    let bob_welcome = add_result.welcome_messages.iter()
        .find(|(pk, _)| *pk == bob_pubkey)
        .ok_or("No welcome for Bob")?;

    match current_mls.process_welcome(&bob_welcome.1) {
        Ok(_) => {
            println!("   ✅ SUCCESS! Multiple cycles work correctly");
            Ok(())
        }
        Err(e) => {
            println!("   ❌ FAILED! Multiple cycles caused corruption: {:?}", e);
            Err(format!("Multiple cycles test failed: {}", e).into())
        }
    }
}