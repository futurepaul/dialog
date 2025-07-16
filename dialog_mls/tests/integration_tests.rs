//! Integration tests for dialog_mls
//! 
//! These tests verify the overall functionality and API compatibility

use dialog_mls::{DialogMls, NostrGroupConfigData};
use nostr::{Keys, PublicKey};
use tls_codec::Serialize as TlsSerialize;
use openmls_traits::storage::StorageProvider;
use openmls::prelude::*;

#[test]
fn test_dialog_mls_construction() {
    let mls = DialogMls::new();
    assert_eq!(mls.ciphersuite(), dialog_mls::DEFAULT_CIPHERSUITE);
    
    let mls_custom = DialogMls::with_ciphersuite(dialog_mls::DEFAULT_CIPHERSUITE);
    assert_eq!(mls_custom.ciphersuite(), dialog_mls::DEFAULT_CIPHERSUITE);
}

#[test]
fn test_provider_access() {
    let mls = DialogMls::new();
    let provider = mls.provider();
    
    // Verify provider has the expected components
    let _ = provider.crypto();
    let _ = provider.storage();
}

#[test]
fn test_nostr_group_config_data() {
    let admin_keys = Keys::generate();
    let admin_pubkey = admin_keys.public_key();
    
    let config = NostrGroupConfigData {
        name: "Test Group".to_string(),
        description: "A test group for integration testing".to_string(),
        admins: vec![admin_pubkey],
        relays: vec!["wss://relay.example.com".to_string(), "wss://relay2.example.com".to_string()],
        image_url: Some("https://example.com/image.png".to_string()),
        image_key: Some(vec![1, 2, 3, 4]),
    };
    
    // Verify config fields are accessible
    assert_eq!(config.name, "Test Group");
    assert_eq!(config.description, "A test group for integration testing");
    assert_eq!(config.admins.len(), 1);
    assert_eq!(config.admins[0], admin_pubkey);
    assert_eq!(config.relays.len(), 2);
    assert!(config.image_url.is_some());
    assert!(config.image_key.is_some());
}

#[test]
fn test_key_package_generation_and_parsing() {
    let mls = DialogMls::new();
    let keys = Keys::generate();
    let identity = keys.public_key();
    
    // Generate key package
    let kp_result = mls.generate_key_package(&identity).unwrap();
    
    // Verify result structure
    assert!(!kp_result.serialized_key_package.is_empty());
    
    // Parse the key package back
    let parsed = mls.parse_key_package(&kp_result.serialized_key_package).unwrap();
    
    // Verify identity can be extracted (placeholder implementation for now)
    let extracted_identity = mls.extract_nostr_identity_from_key_package(&parsed).unwrap();
    // Note: Currently returns placeholder, will be fixed when proper credential extraction is implemented
    assert_eq!(extracted_identity, PublicKey::from_slice(&[1; 32]).unwrap());
}

#[test] 
fn test_group_creation_workflow() {
    let mls = DialogMls::new();
    let creator_keys = Keys::generate();
    let creator_identity = creator_keys.public_key();
    
    // Generate key package for creator
    let kp_result = mls.generate_key_package(&creator_identity).unwrap();
    
    // Create group config
    let config = NostrGroupConfigData {
        name: "Integration Test Group".to_string(),
        description: "Testing group creation workflow".to_string(),
        admins: vec![creator_identity],
        relays: vec!["wss://relay.test.com".to_string()],
        image_url: None,
        image_key: None,
    };
    
    // Create group
    let create_result = mls.create_group(&creator_identity, &kp_result.signature_keypair, &config).unwrap();
    
    // Verify group creation result
    assert!(!create_result.group_state.group_id.is_empty());
    assert_eq!(create_result.group_state.epoch, 0); // Initial epoch
    assert_eq!(create_result.welcome_messages.len(), 0); // No welcomes for creation
    
    // Verify exporter secrets are tracked
    assert!(create_result.group_state.exporter_secrets.contains_key(&0));
}

#[test]
fn test_error_handling() {
    let mls = DialogMls::new();
    
    // Test invalid key package parsing
    let invalid_data = vec![0; 32];
    let parse_result = mls.parse_key_package(&invalid_data);
    assert!(parse_result.is_err());
    
    // Test invalid welcome processing
    let keys = Keys::generate();
    let identity = keys.public_key();
    let kp_result = mls.generate_key_package(&identity).unwrap();
    
    let invalid_welcome = vec![0; 64];
    let welcome_result = mls.process_welcome(&invalid_welcome);
    assert!(welcome_result.is_err());
    
    // Test operations with invalid group state
    let dummy_state = vec![0; 32];
    let dummy_ciphertext = vec![0; 64];
    
    let decrypt_result = mls.decrypt_message(&dummy_state, &dummy_ciphertext);
    assert!(decrypt_result.is_err());
    
    let encrypt_result = mls.encrypt_message(&dummy_state, &kp_result.signature_keypair, b"test");
    assert!(encrypt_result.is_err());
}

#[test]
fn test_multiple_key_packages() {
    let mls = DialogMls::new();
    
    // Generate multiple key packages for different identities
    let alice_keys = Keys::generate();
    let bob_keys = Keys::generate();
    let charlie_keys = Keys::generate();
    
    let alice_kp = mls.generate_key_package(&alice_keys.public_key()).unwrap();
    let bob_kp = mls.generate_key_package(&bob_keys.public_key()).unwrap();
    let charlie_kp = mls.generate_key_package(&charlie_keys.public_key()).unwrap();
    
    // Verify each key package was generated successfully
    assert!(!alice_kp.serialized_key_package.is_empty());
    assert!(!bob_kp.serialized_key_package.is_empty());
    assert!(!charlie_kp.serialized_key_package.is_empty());
    
    // Verify key packages are different
    assert_ne!(alice_kp.serialized_key_package, bob_kp.serialized_key_package);
    assert_ne!(bob_kp.serialized_key_package, charlie_kp.serialized_key_package);
    assert_ne!(alice_kp.serialized_key_package, charlie_kp.serialized_key_package);
}

#[test]
fn test_group_config_variations() {
    let mls = DialogMls::new();
    let keys = Keys::generate();
    let identity = keys.public_key();
    let kp_result = mls.generate_key_package(&identity).unwrap();
    
    // Test minimal config
    let minimal_config = NostrGroupConfigData {
        name: "Minimal".to_string(),
        description: "Minimal group".to_string(),
        admins: vec![identity],
        relays: vec![],
        image_url: None,
        image_key: None,
    };
    
    let result1 = mls.create_group(&identity, &kp_result.signature_keypair, &minimal_config);
    assert!(result1.is_ok());
    
    // Test maximal config
    let maximal_config = NostrGroupConfigData {
        name: "Maximal Group Name".to_string(),
        description: "A group with all optional fields filled in for maximum testing coverage".to_string(),
        admins: vec![identity],
        relays: vec![
            "wss://relay1.example.com".to_string(),
            "wss://relay2.example.com".to_string(),
            "wss://relay3.example.com".to_string(),
        ],
        image_url: Some("https://cdn.example.com/group-image.png".to_string()),
        image_key: Some(vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]),
    };
    
    let result2 = mls.create_group(&identity, &kp_result.signature_keypair, &maximal_config);
    assert!(result2.is_ok());
    
    // Verify different configs produce different groups
    let group1 = result1.unwrap();
    let group2 = result2.unwrap();
    assert_ne!(group1.group_state.group_id, group2.group_state.group_id);
}

#[test]
fn test_api_consistency() {
    let mls = DialogMls::new();
    let keys = Keys::generate();
    let identity = keys.public_key();
    
    // Verify that multiple key package generations for same identity work
    let kp1 = mls.generate_key_package(&identity).unwrap();
    let kp2 = mls.generate_key_package(&identity).unwrap();
    
    // Should have different key packages (different ephemeral keys)
    assert_ne!(kp1.serialized_key_package, kp2.serialized_key_package);
    
    // Both should parse correctly
    let parsed1 = mls.parse_key_package(&kp1.serialized_key_package).unwrap();
    let parsed2 = mls.parse_key_package(&kp2.serialized_key_package).unwrap();
    
    // Both should have valid structure (can't easily test identity until extract_nostr_identity is implemented)
    assert!(mls.validate_nostr_compatibility(&parsed1).is_ok());
    assert!(mls.validate_nostr_compatibility(&parsed2).is_ok());
}

#[test]
fn test_key_package_storage_retrieval() {
    // Create Bob's DialogMls instance
    let mls = DialogMls::new();
    let bob_keys = Keys::generate();
    let bob_identity = bob_keys.public_key();
    
    // Generate a key package for Bob
    let kp_result = mls.generate_key_package(&bob_identity).unwrap();
    
    // Get the hash reference for the key package
    let hash_ref = kp_result.key_package.hash_ref(mls.provider().crypto()).unwrap();
    
    // Try to retrieve the key package from storage using its hash reference
    let retrieved_kp_bundle: Option<KeyPackageBundle> = mls.provider().storage().key_package(&hash_ref).unwrap();
    
    // Verify that the key package was found in storage
    assert!(retrieved_kp_bundle.is_some(), "Key package should be found in storage");
    
    let retrieved_kp_bundle = retrieved_kp_bundle.unwrap();
    let retrieved_kp = retrieved_kp_bundle.key_package();
    
    // Verify that the retrieved key package matches the original
    assert_eq!(
        retrieved_kp.hash_ref(mls.provider().crypto()).unwrap(),
        hash_ref,
        "Retrieved key package should have the same hash reference"
    );
    
    // Verify that the serialized forms match
    let retrieved_serialized = retrieved_kp.tls_serialize_detached().unwrap();
    assert_eq!(
        retrieved_serialized,
        kp_result.serialized_key_package,
        "Retrieved key package should serialize to the same bytes as original"
    );
    
    // Verify that the credentials match
    assert_eq!(
        retrieved_kp.leaf_node().credential(),
        kp_result.key_package.leaf_node().credential(),
        "Retrieved key package should have the same credential"
    );
}

#[test]
fn test_key_package_not_found_in_storage() {
    // Create a new DialogMls instance
    let mls = DialogMls::new();
    
    // Create a dummy hash reference for a key package that doesn't exist
    use openmls::ciphersuite::hash_ref::make_key_package_ref;
    let dummy_hash_ref = make_key_package_ref(
        &[1, 2, 3, 4, 5], 
        mls.ciphersuite(), 
        mls.provider().crypto()
    ).unwrap();
    
    // Try to retrieve a non-existent key package
    let result: Option<KeyPackageBundle> = mls.provider().storage().key_package(&dummy_hash_ref).unwrap();
    
    // Should return None since the key package doesn't exist
    assert!(result.is_none(), "Non-existent key package should return None");
}

#[test]
fn test_multiple_key_packages_in_storage() {
    // Create a DialogMls instance
    let mls = DialogMls::new();
    
    // Create multiple identities
    let alice_keys = Keys::generate();
    let bob_keys = Keys::generate();
    let charlie_keys = Keys::generate();
    
    // Generate key packages for each identity
    let alice_kp = mls.generate_key_package(&alice_keys.public_key()).unwrap();
    let bob_kp = mls.generate_key_package(&bob_keys.public_key()).unwrap();
    let charlie_kp = mls.generate_key_package(&charlie_keys.public_key()).unwrap();
    
    // Get hash references for each key package
    let alice_hash_ref = alice_kp.key_package.hash_ref(mls.provider().crypto()).unwrap();
    let bob_hash_ref = bob_kp.key_package.hash_ref(mls.provider().crypto()).unwrap();
    let charlie_hash_ref = charlie_kp.key_package.hash_ref(mls.provider().crypto()).unwrap();
    
    // Verify all key packages are stored and can be retrieved
    let retrieved_alice: Option<KeyPackageBundle> = mls.provider().storage().key_package(&alice_hash_ref).unwrap();
    let retrieved_bob: Option<KeyPackageBundle> = mls.provider().storage().key_package(&bob_hash_ref).unwrap();
    let retrieved_charlie: Option<KeyPackageBundle> = mls.provider().storage().key_package(&charlie_hash_ref).unwrap();
    
    assert!(retrieved_alice.is_some(), "Alice's key package should be found");
    assert!(retrieved_bob.is_some(), "Bob's key package should be found");
    assert!(retrieved_charlie.is_some(), "Charlie's key package should be found");
    
    // Verify the retrieved key packages match the originals
    assert_eq!(
        retrieved_alice.unwrap().key_package().hash_ref(mls.provider().crypto()).unwrap(),
        alice_hash_ref,
        "Alice's retrieved key package should match original"
    );
    assert_eq!(
        retrieved_bob.unwrap().key_package().hash_ref(mls.provider().crypto()).unwrap(),
        bob_hash_ref,
        "Bob's retrieved key package should match original"
    );
    assert_eq!(
        retrieved_charlie.unwrap().key_package().hash_ref(mls.provider().crypto()).unwrap(),
        charlie_hash_ref,
        "Charlie's retrieved key package should match original"
    );
}

#[test]
fn test_key_package_storage_isolation() {
    // Create Bob's first DialogMls instance
    let bob_mls_1 = DialogMls::new();
    let bob_keys = Keys::generate();
    let bob_identity = bob_keys.public_key();
    
    // Generate a key package for Bob in the first instance
    let bob_kp = bob_mls_1.generate_key_package(&bob_identity).unwrap();
    let bob_hash_ref = bob_kp.key_package.hash_ref(bob_mls_1.provider().crypto()).unwrap();
    
    // Verify the key package exists in the first instance
    let retrieved_kp_1: Option<KeyPackageBundle> = bob_mls_1.provider().storage().key_package(&bob_hash_ref).unwrap();
    assert!(retrieved_kp_1.is_some(), "Key package should exist in first instance");
    
    // Create Bob's second DialogMls instance (simulating restart/new storage)
    let bob_mls_2 = DialogMls::new();
    
    // Try to retrieve the key package from the second instance
    let retrieved_kp_2: Option<KeyPackageBundle> = bob_mls_2.provider().storage().key_package(&bob_hash_ref).unwrap();
    
    // Should return None since the storage is separate
    assert!(retrieved_kp_2.is_none(), "Key package should not exist in second instance (separate storage)");
}