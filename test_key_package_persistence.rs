use dialog_mls::{DialogMls, Result};
use nostr::Keys;
use openmls::prelude::*;
use openmls_traits::storage::StorageProvider;

/// Test to isolate key package persistence issue
fn main() -> Result<()> {
    println\!("=== Testing Key Package Persistence ===");
    
    // Create two MLS instances - one with fresh storage, one that will be persisted
    let mls1 = DialogMls::new();
    
    // Generate identity
    let bob_keys = Keys::generate();
    let bob_identity = bob_keys.public_key();
    
    println\!("1. Generate key package with MLS1");
    let kp_result1 = mls1.generate_key_package(&bob_identity)?;
    let hash_ref1 = kp_result1.key_package.hash_ref(mls1.provider.crypto())?;
    
    println\!("   Hash ref: {}", nostr::util::hex::encode(hash_ref1.as_slice()));
    
    // Check if key package bundle is in storage
    let bundle1 = mls1.provider.storage().key_package(&hash_ref1)?;
    println\!("   Bundle stored: {}", bundle1.is_some());
    
    if let Some(bundle) = &bundle1 {
        println\!("   Bundle key package hash: {}", 
                nostr::util::hex::encode(bundle.key_package().hash_ref(mls1.provider.crypto())?.as_slice()));
    }
    
    println\!("\n2. Simulate storage persistence");
    // Get the raw storage data
    let mut storage_data = Vec::new();
    mls1.provider.storage().serialize(&mut storage_data)?;
    println\!("   Serialized storage: {} bytes", storage_data.len());
    
    // Create new storage from the data
    let new_storage = openmls_memory_storage::MemoryStorage::deserialize(&mut storage_data.as_slice())?;
    
    // Create new DialogMls with the deserialized storage
    let mls3 = DialogMls::with_storage(new_storage);
    
    println\!("\n3. Check if key package bundle survived persistence");
    let bundle3 = mls3.provider.storage().key_package(&hash_ref1)?;
    println\!("   Bundle found after persistence: {}", bundle3.is_some());
    
    if let Some(bundle) = &bundle3 {
        println\!("   Restored bundle key package hash: {}", 
                nostr::util::hex::encode(bundle.key_package().hash_ref(mls3.provider.crypto())?.as_slice()));
                
        // Check if the key packages are identical
        let original_kp_bytes = kp_result1.key_package.tls_serialize_detached()?;
        let restored_kp_bytes = bundle.key_package().tls_serialize_detached()?;
        
        println\!("   Original key package: {} bytes", original_kp_bytes.len());
        println\!("   Restored key package: {} bytes", restored_kp_bytes.len());
        println\!("   Key packages identical: {}", original_kp_bytes == restored_kp_bytes);
        
        if original_kp_bytes \!= restored_kp_bytes {
            println\!("   DIFFERENCE DETECTED\!");
            println\!("   Original first 32 bytes: {}", nostr::util::hex::encode(&original_kp_bytes[..32.min(original_kp_bytes.len())]));
            println\!("   Restored first 32 bytes: {}", nostr::util::hex::encode(&restored_kp_bytes[..32.min(restored_kp_bytes.len())]));
        }
    }
    
    println\!("\n4. Test welcome generation and processing");
    
    // Alice creates a group
    let alice_keys = Keys::generate();
    let alice_identity = alice_keys.public_key();
    let alice_kp = mls1.generate_key_package(&alice_identity)?;
    
    let group_result = mls1.create_group(
        &alice_identity,
        "test-group".to_string(),
        &alice_kp.signature_keypair,
    )?;
    
    println\!("   Group created");
    
    // Alice adds Bob using the persisted storage
    let add_result = mls3.add_members(
        &group_result.group_state,
        &alice_kp.signature_keypair,
        vec\![(bob_identity, kp_result1.serialized_key_package.clone())],
    )?;
    
    println\!("   Members added successfully");
    
    // Try to process the welcome with the persisted storage
    let welcome = add_result.welcome_messages.get(&bob_identity).unwrap();
    println\!("   Welcome message: {} bytes", welcome.len());
    
    let join_result = mls3.process_welcome(&welcome);
    match &join_result {
        Ok(_) => println\!("   ✅ Welcome processed successfully with persisted storage\!"),
        Err(e) => println\!("   ❌ Welcome processing failed: {:?}", e),
    }
    
    println\!("\n=== Test Complete ===");
    Ok(())
}
EOF < /dev/null