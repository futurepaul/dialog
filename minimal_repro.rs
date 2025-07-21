//! Minimal reproduction of KeyPackageBundle serialization corruption issue
//!
//! This test isolates the exact problem by:
//! 1. Creating a KeyPackageBundle with cryptographic material
//! 2. Serializing it with MemoryStorage persistence
//! 3. Deserializing it in a fresh context
//! 4. Testing if the deserialized version can validate signatures correctly

use dialog_mls::{MemoryDialogMls, CreateGroupConfig};
use nostr::{Keys, PublicKey, SecretKey};
use std::str::FromStr;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("🔬 Minimal KeyPackageBundle Corruption Reproduction");
    println!("====================================================");

    // Create deterministic keys for reproducible testing
    let bob_secret = SecretKey::from_str("1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef")?;
    let bob_keys = Keys::new(bob_secret);
    let bob_pubkey = bob_keys.public_key();
    println!("Bob pubkey: {}", bob_pubkey);

    println!("\n1️⃣ Creating KeyPackage with fresh MemoryStorage");
    let mut fresh_mls = MemoryDialogMls::new();
    let fresh_key_package = fresh_mls.generate_key_package(&bob_pubkey)?;
    let hash_ref = fresh_key_package.key_package.hash_ref(fresh_mls.provider().crypto())?;
    println!("   Hash ref: {}", nostr::util::hex::encode(hash_ref.as_slice()));

    // Verify the key package exists in storage
    let bundle_fresh = fresh_mls.provider().storage().key_package(&hash_ref)?;
    println!("   Bundle found in fresh storage: {}", bundle_fresh.is_some());
    
    if let Some(bundle) = &bundle_fresh {
        let bundle_hash = bundle.key_package().hash_ref(fresh_mls.provider().crypto())?;
        println!("   Fresh bundle hash matches: {}", hash_ref.as_slice() == bundle_hash.as_slice());
    }

    println!("\n2️⃣ Serializing storage (simulating persistence)");
    let serialized_data = fresh_mls.provider().serialize_storage()?;
    println!("   Serialized storage size: {} bytes", serialized_data.len());

    println!("\n3️⃣ Creating new MLS instance and deserializing storage");
    let mut restored_mls = MemoryDialogMls::new();
    restored_mls.provider_mut().restore_storage(&serialized_data)?;
    println!("   Storage restored successfully");

    // Check if key package bundle survived persistence
    let bundle_restored = restored_mls.provider().storage().key_package(&hash_ref)?;
    println!("   Bundle found after persistence: {}", bundle_restored.is_some());

    if let Some(bundle) = &bundle_restored {
        let bundle_hash = bundle.key_package().hash_ref(restored_mls.provider().crypto())?;
        println!("   Restored bundle hash matches: {}", hash_ref.as_slice() == bundle_hash.as_slice());
        
        // Compare key package bytes
        let fresh_kp_bytes = fresh_key_package.key_package.tls_serialize_detached()?;
        let restored_kp_bytes = bundle.key_package().tls_serialize_detached()?;
        println!("   Key package bytes identical: {}", fresh_kp_bytes == restored_kp_bytes);
        
        if fresh_kp_bytes != restored_kp_bytes {
            println!("   ⚠️  KEY PACKAGE CORRUPTION DETECTED!");
            println!("   Fresh bytes length: {}", fresh_kp_bytes.len());
            println!("   Restored bytes length: {}", restored_kp_bytes.len());
            
            // Show first difference
            for (i, (a, b)) in fresh_kp_bytes.iter().zip(restored_kp_bytes.iter()).enumerate() {
                if a != b {
                    println!("   First difference at byte {}: {:02x} vs {:02x}", i, a, b);
                    break;
                }
            }
        }
    } else {
        println!("   ❌ CRITICAL: Key package bundle lost during persistence!");
        return Err("KeyPackage bundle not found after persistence".into());
    }

    println!("\n4️⃣ Testing cryptographic functionality with restored storage");
    
    // Create Alice to test welcome generation and processing
    let alice_secret = SecretKey::from_str("abcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890")?;
    let alice_keys = Keys::new(alice_secret);
    let alice_pubkey = alice_keys.public_key();
    
    let alice_mls = MemoryDialogMls::new();
    
    // Alice creates a group
    let group_config = CreateGroupConfig {
        group_id: "test-group".to_string(),
        group_name: "Minimal Test Group".to_string(),
        group_description: Some("Testing key package restoration".to_string()),
        group_image_url: None,
        group_image_key: None,
        relays: vec!["ws://localhost:10547".to_string()],
        admin_pubkeys: vec![alice_pubkey],
    };
    
    let group_result = alice_mls.create_group(&alice_pubkey, group_config)?;
    println!("   Alice created group: {}", group_result.group_id);

    // Alice adds Bob using the RESTORED key package (this is the critical test)
    println!("   Alice adding Bob using RESTORED key package...");
    let bob_key_packages = vec![(bob_pubkey, fresh_key_package.serialized_key_package)];
    let add_result = alice_mls.add_members_to_group(&group_result.group_id, bob_key_packages)?;
    println!("   Welcome messages generated: {}", add_result.welcome_messages.len());

    // Bob processes welcome using RESTORED storage (this is where the corruption manifests)
    if let Some((_, welcome_bytes)) = add_result.welcome_messages.iter().find(|(pk, _)| *pk == bob_pubkey) {
        println!("   Bob processing welcome with RESTORED storage...");
        
        match restored_mls.process_welcome(welcome_bytes) {
            Ok(_) => {
                println!("   ✅ SUCCESS! No corruption detected - restored KeyPackage works correctly");
                return Ok(());
            }
            Err(e) => {
                println!("   ❌ CORRUPTION CONFIRMED! Welcome processing failed with restored storage");
                println!("   Error: {:?}", e);
                
                // Try with fresh storage to confirm the difference
                println!("\n5️⃣ Control test: Testing with FRESH storage");
                match fresh_mls.process_welcome(welcome_bytes) {
                    Ok(_) => {
                        println!("   ✅ Fresh storage works - confirms persistence corruption!");
                    }
                    Err(e2) => {
                        println!("   ❌ Fresh storage also fails: {:?}", e2);
                        println!("   This suggests a different issue than persistence corruption");
                    }
                }
                
                return Err(format!("Persistence corruption confirmed: {}", e).into());
            }
        }
    } else {
        return Err("No welcome message generated for Bob".into());
    }
}