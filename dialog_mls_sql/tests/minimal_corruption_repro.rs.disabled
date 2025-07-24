//! Progressive debugging test for InvalidNodeSignature issue
//! 
//! This test starts with a minimal working case and progressively adds complexity
//! to match the CLI workflow until we reproduce the InvalidNodeSignature failure.

use dialog_mls::{MemoryDialogMls, NostrGroupConfigData};
use nostr::{Keys, SecretKey};
use openmls::prelude::{KeyPackageBundle, tls_codec::Serialize};
use openmls_traits::storage::StorageProvider;
use std::str::FromStr;

#[tokio::test]
async fn test_keypackage_persistence_corruption() -> Result<(), Box<dyn std::error::Error>> {
    println!("🔬 Testing KeyPackageBundle persistence corruption");
    
    // Create deterministic keys
    let bob_secret = SecretKey::from_str("1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef")?;
    let bob_keys = Keys::new(bob_secret);
    let bob_pubkey = bob_keys.public_key();

    println!("1. Creating KeyPackage with fresh storage");
    let mut fresh_mls = MemoryDialogMls::new();
    let fresh_key_package = fresh_mls.generate_key_package(&bob_pubkey)?;
    let hash_ref = fresh_key_package.key_package.hash_ref(fresh_mls.provider().crypto())?;
    
    // Verify it exists in storage
    let bundle_fresh = fresh_mls.provider().storage().key_package(&hash_ref)?;
    assert!(bundle_fresh.is_some(), "Key package should exist in fresh storage");

    println!("2. Serializing storage (persistence simulation)");
    let serialized_data = fresh_mls.provider().serialize_storage()?;
    println!("   Serialized size: {} bytes", serialized_data.len());

    println!("3. Restoring storage in new context");
    let mut restored_mls = MemoryDialogMls::new();
    restored_mls.provider_mut().restore_storage(&serialized_data)?;
    
    let bundle_restored = restored_mls.provider().storage().key_package(&hash_ref)?;
    assert!(bundle_restored.is_some(), "Key package should survive persistence");

    println!("4. Comparing fresh vs restored key package data");
    let bundle_fresh: KeyPackageBundle = bundle_fresh.unwrap();
    let bundle_restored: KeyPackageBundle = bundle_restored.unwrap();
    
    let fresh_kp_bytes = bundle_fresh.key_package().tls_serialize_detached()?;
    let restored_kp_bytes = bundle_restored.key_package().tls_serialize_detached()?;
    
    if fresh_kp_bytes != restored_kp_bytes {
        println!("   ⚠️  KEY PACKAGE CORRUPTION DETECTED!");
        println!("   Fresh: {} bytes", fresh_kp_bytes.len());
        println!("   Restored: {} bytes", restored_kp_bytes.len());
        
        // Find first difference
        for (i, (a, b)) in fresh_kp_bytes.iter().zip(restored_kp_bytes.iter()).enumerate() {
            if a != b {
                println!("   First diff at byte {}: {:02x} vs {:02x}", i, a, b);
                break;
            }
        }
    } else {
        println!("   ✅ Key package data identical");
    }

    println!("5. Testing cryptographic functionality");
    
    // Create Alice for testing
    let alice_secret = SecretKey::from_str("abcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890")?;
    let alice_keys = Keys::new(alice_secret);
    let alice_pubkey = alice_keys.public_key();
    
    let alice_mls = MemoryDialogMls::new();
    let alice_key_package = alice_mls.generate_key_package(&alice_pubkey)?;
    
    // Alice creates group and adds Bob  
    let group_config = NostrGroupConfigData {
        name: "Test Group".to_string(),
        description: "Testing".to_string(),
        admins: vec![alice_pubkey],
        relays: vec!["ws://localhost:10547".to_string()],
        image_url: None,
        image_key: None,
    };
    
    let group_result = alice_mls.create_group(&alice_pubkey, &alice_key_package.signature_keypair, &group_config)?;
    let bob_key_packages = vec![(bob_pubkey, fresh_key_package.serialized_key_package)];
    let add_result = alice_mls.add_members(&group_result.group_state, &alice_key_package.signature_keypair, bob_key_packages)?;

    // Extract welcome for Bob
    let bob_welcome = add_result.welcome_messages.iter()
        .find(|(pk, _)| *pk == bob_pubkey)
        .ok_or("No welcome for Bob")?;

    println!("6. Testing welcome processing with RESTORED storage");
    match restored_mls.process_welcome(&bob_welcome.1) {
        Ok(_) => {
            println!("   ✅ SUCCESS! No corruption - welcome processed correctly");
            Ok(())
        }
        Err(e) => {
            println!("   ❌ CORRUPTION CONFIRMED! Error: {:?}", e);
            
            // Control test with fresh storage
            println!("7. Control test with FRESH storage");
            match fresh_mls.process_welcome(&bob_welcome.1) {
                Ok(_) => {
                    println!("   ✅ Fresh storage works - persistence corruption confirmed!");
                    Err(format!("Persistence corruption: restored storage failed but fresh worked").into())
                }
                Err(e2) => {
                    println!("   ❌ Fresh storage also fails: {:?}", e2);
                    println!("   This indicates a different issue than persistence");
                    Err(e.into())
                }
            }
        }
    }
}