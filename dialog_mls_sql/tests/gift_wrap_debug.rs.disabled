//! Test that reproduces the CLI's gift-wrap and hex serialization flow
//! 
//! This test adds the Nostr gift-wrap and hex encoding layers to identify
//! where InvalidNodeSignature corruption might occur.

use dialog_mls::{MemoryDialogMls, NostrGroupConfigData};
use nostr::{Keys, SecretKey, Kind, Timestamp, UnsignedEvent, Tag, TagKind, EventBuilder, nips::nip59::UnwrappedGift, util::hex};
use nostr_sdk::SingleLetterTag;
use openmls_traits::storage::StorageProvider;
use std::str::FromStr;

#[tokio::test]
async fn test_gift_wrap_welcome_corruption() -> Result<(), Box<dyn std::error::Error>> {
    println!("🔬 Testing CLI's EXACT gift-wrap and hex serialization flow");
    
    // Setup identical to CLI with deterministic keys
    let alice_secret = SecretKey::from_str("1111111111111111111111111111111111111111111111111111111111111111")?;
    let alice_keys = Keys::new(alice_secret);
    
    let bob_secret = SecretKey::from_str("2222222222222222222222222222222222222222222222222222222222222222")?;
    let bob_keys = Keys::new(bob_secret);
    
    let alice_pubkey = alice_keys.public_key();
    let bob_pubkey = bob_keys.public_key();
    
    println!("1. Creating fresh MLS instances (no persistence for isolation)");
    let mut alice_mls = MemoryDialogMls::new();
    let mut bob_mls = MemoryDialogMls::new();
    
    println!("2. Generate key packages");
    let bob_kp_result = bob_mls.generate_key_package(&bob_pubkey)?;
    let hash_ref = bob_kp_result.key_package.hash_ref(bob_mls.provider().crypto())?;
    
    // Verify it exists in storage
    let bundle: Option<openmls::key_packages::KeyPackageBundle> = bob_mls.provider().storage().key_package(&hash_ref)?;
    assert!(bundle.is_some(), "Bob's key package should exist in storage");
    println!("   ✅ Bob's key package exists: {:?}", hash_ref);
    
    println!("3. Alice creates group and adds Bob (raw MLS flow)");
    let group_config = NostrGroupConfigData {
        name: "Test Group".to_string(),
        description: "A test group".to_string(),
        admins: vec![alice_pubkey],
        relays: vec!["ws://localhost:10547".to_string()],
        image_url: None,
        image_key: None,
    };
    
    let alice_kp_result = alice_mls.generate_key_package(&alice_pubkey)?;
    let group_result = alice_mls.create_group(&alice_pubkey, &alice_kp_result.signature_keypair, &group_config)?;
    
    let add_result = alice_mls.add_members(
        &group_result.group_state,
        &alice_kp_result.signature_keypair,
        vec![(bob_pubkey, bob_kp_result.serialized_key_package)],
    )?;
    
    let (_, raw_welcome_data) = add_result.welcome_messages.into_iter().next()
        .ok_or("No welcome message generated for Bob").map_err(|s| Box::new(std::io::Error::new(std::io::ErrorKind::Other, s)) as Box<dyn std::error::Error>)?;
    
    println!("4. 🎁 CLI Step 1: Hex encode welcome data (like CLI publishing)");
    let hex_encoded_welcome = nostr::util::hex::encode(&raw_welcome_data);
    println!("   Raw welcome: {} bytes", raw_welcome_data.len());
    println!("   Hex encoded: {} chars", hex_encoded_welcome.len());
    
    println!("5. 🎁 CLI Step 2: Create gift-wrapped Nostr event");
    let group_id = nostr::util::hex::encode(&group_result.group_state.group_id);
    
    // Create the rumor (unsigned event) containing the welcome data - EXACTLY like CLI
    let rumor = UnsignedEvent::new(
        alice_keys.public_key(),
        Timestamp::now(),
        Kind::Custom(444), // MLS Welcome message kind
        vec![
            Tag::custom(TagKind::SingleLetter(SingleLetterTag::lowercase(nostr::Alphabet::H)), 
                       vec![group_id]),
            Tag::custom(TagKind::Custom("type".into()), vec!["welcome".to_string()]),
        ],
        hex_encoded_welcome // Welcome data encoded as hex - CLI does this!
    );
    
    // Gift wrap the rumor for Bob - EXACTLY like CLI
    let gift_wrapped = EventBuilder::gift_wrap(&alice_keys, &bob_pubkey, rumor, None).await?;
    println!("   ✅ Gift-wrapped event created: {} bytes", 
             serde_json::to_string(&gift_wrapped).map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?.len());
    
    println!("6. 🎁 CLI Step 3: Decrypt gift-wrap (like CLI receiving)");
    let unwrapped = UnwrappedGift::from_gift_wrap(&bob_keys, &gift_wrapped).await.map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;
    println!("   ✅ Gift-wrap decrypted successfully");
    
    println!("7. 🎁 CLI Step 4: Hex decode welcome data");
    if unwrapped.rumor.kind != Kind::Custom(444) {
        return Err(Box::new(std::io::Error::new(std::io::ErrorKind::Other, "Not a welcome message")) as Box<dyn std::error::Error>);
    }
    
    let decoded_welcome_data = nostr::util::hex::decode(&unwrapped.rumor.content)?;
    println!("   Decoded welcome: {} bytes", decoded_welcome_data.len());
    
    println!("8. 🎁 VERIFICATION: Compare raw vs decoded data");
    if raw_welcome_data != decoded_welcome_data {
        println!("   ❌ CORRUPTION DETECTED in gift-wrap flow!");
        println!("   Original: {} bytes", raw_welcome_data.len());  
        println!("   Decoded:  {} bytes", decoded_welcome_data.len());
        
        // Find first difference
        for (i, (a, b)) in raw_welcome_data.iter().zip(decoded_welcome_data.iter()).enumerate() {
            if a != b {
                println!("   First difference at byte {}: {:02x} vs {:02x}", i, a, b);
                break;
            }
        }
        return Err(Box::new(std::io::Error::new(std::io::ErrorKind::Other, "Welcome data corrupted by gift-wrap process!")) as Box<dyn std::error::Error>);
    } else {
        println!("   ✅ Welcome data identical after gift-wrap roundtrip");
    }
    
    println!("9. 🚨 CRITICAL TEST: Bob processes the CLI-serialized welcome");
    match bob_mls.process_welcome(&decoded_welcome_data) {
        Ok(_) => {
            println!("   ✅ SUCCESS! Gift-wrap flow does NOT cause InvalidNodeSignature");
        }
        Err(e) => {
            println!("   ❌ FAILURE! InvalidNodeSignature reproduced in gift-wrap flow: {}", e);
            println!("   🎯 This confirms gift-wrap processing causes the corruption!");
            return Err(Box::new(e) as Box<dyn std::error::Error>);
        }
    }
    
    println!("✅ Gift-wrap welcome flow test completed successfully");
    println!("   → Gift-wrapping, hex encoding/decoding do NOT cause corruption");
    println!("   → The issue must be elsewhere in the CLI flow");
    Ok(())
}