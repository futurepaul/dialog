//! Error handling and edge case tests for dialog_mls

use dialog_mls::{DialogMls, NostrGroupConfigData, Error};
use nostr::{Keys, PublicKey};

#[test]
fn test_invalid_key_package_data() {
    let mls = DialogMls::new();
    
    // Test various invalid data formats
    let test_cases = vec![
        vec![], // Empty
        vec![0], // Too short
        vec![0; 10], // Too short but non-empty
        vec![0xff; 32], // Wrong format
        vec![1, 2, 3, 4, 5], // Random bytes
        b"invalid data".to_vec(), // Text data
    ];
    
    for invalid_data in test_cases {
        let result = mls.parse_key_package(&invalid_data);
        assert!(result.is_err(), "Should fail for invalid data: {:?}", invalid_data);
    }
}

#[test]
fn test_invalid_welcome_message_formats() {
    let mls = DialogMls::new();
    let keys = Keys::generate();
    let identity = keys.public_key();
    let kp_result = mls.generate_key_package(&identity).unwrap();
    
    let test_cases = vec![
        vec![], // Empty welcome
        vec![0], // Single byte
        vec![0xff; 16], // Wrong size
        vec![0; 1024], // Large but invalid
        b"not a welcome message".to_vec(), // Text data
        vec![1, 2, 3, 4, 5, 6, 7, 8], // Random bytes
    ];
    
    for invalid_welcome in test_cases {
        let result = mls.process_welcome(&invalid_welcome, &kp_result.signature_keypair);
        assert!(result.is_err(), "Should fail for invalid welcome: {:?}", invalid_welcome);
    }
}

#[test] 
fn test_message_operations_with_invalid_state() {
    let mls = DialogMls::new();
    let keys = Keys::generate();
    let identity = keys.public_key();
    let kp_result = mls.generate_key_package(&identity).unwrap();
    
    let invalid_states = vec![
        vec![], // Empty state
        vec![0], // Too short
        vec![0xff; 10], // Wrong format
        b"invalid group state".to_vec(), // Text data
    ];
    
    let test_message = b"Hello, world!";
    let test_ciphertext = vec![0; 64];
    
    for invalid_state in invalid_states {
        // Test encryption with invalid state
        let encrypt_result = mls.encrypt_message(
            &invalid_state, 
            &kp_result.signature_keypair, 
            test_message
        );
        assert!(encrypt_result.is_err(), "Encrypt should fail with invalid state");
        
        // Test decryption with invalid state
        let decrypt_result = mls.decrypt_message(&invalid_state, &test_ciphertext);
        assert!(decrypt_result.is_err(), "Decrypt should fail with invalid state");
    }
}

#[test]
fn test_group_creation_with_invalid_configs() {
    let mls = DialogMls::new();
    let keys = Keys::generate();
    let identity = keys.public_key();
    let kp_result = mls.generate_key_package(&identity).unwrap();
    
    // Test with invalid relay URLs
    let config_with_invalid_relay = NostrGroupConfigData {
        name: "Test Group".to_string(),
        description: "Test description".to_string(),
        admins: vec![identity],
        relays: vec!["not-a-valid-url".to_string(), "://invalid".to_string()],
        image_url: None,
        image_key: None,
    };
    
    // This should still work - invalid relays should be filtered out
    let result = mls.create_group(&identity, &kp_result.signature_keypair, config_with_invalid_relay);
    assert!(result.is_ok(), "Should handle invalid relay URLs gracefully");
}

#[test]
fn test_extremely_large_inputs() {
    let mls = DialogMls::new();
    let keys = Keys::generate();
    let identity = keys.public_key();
    let kp_result = mls.generate_key_package(&identity).unwrap();
    
    // Test with very large strings
    let large_name = "A".repeat(10000);
    let large_description = "B".repeat(50000);
    
    let config = NostrGroupConfigData {
        name: large_name.clone(),
        description: large_description.clone(),
        admins: vec![identity],
        relays: vec![],
        image_url: None,
        image_key: None,
    };
    
    // Should handle large inputs gracefully
    let result = mls.create_group(&identity, &kp_result.signature_keypair, config);
    assert!(result.is_ok(), "Should handle large string inputs");
    
    if let Ok(group_result) = result {
        // Group should be created successfully
        assert!(!group_result.group_state.group_id.is_empty());
    }
}

#[test]
fn test_unicode_edge_cases() {
    let mls = DialogMls::new();
    let keys = Keys::generate();
    let identity = keys.public_key();
    let kp_result = mls.generate_key_package(&identity).unwrap();
    
    let edge_case_strings = vec![
        "".to_string(), // Empty
        "\0".to_string(), // Null character
        "🔐🚀💬🌟⚡".to_string(), // Only emojis
        "测试\n换行\t制表符".to_string(), // Unicode with control chars
        "\u{200B}\u{FEFF}".to_string(), // Zero-width chars
        "A̸̡̢̧̨̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛̛".to_string(), // Combining chars
    ];
    
    for test_string in edge_case_strings {
        let config = NostrGroupConfigData {
            name: format!("Group: {}", test_string),
            description: format!("Description: {}", test_string),
            admins: vec![identity],
            relays: vec![],
            image_url: Some(format!("https://example.com/{}.png", test_string)),
            image_key: None,
        };
        
        let result = mls.create_group(&identity, &kp_result.signature_keypair, config);
        assert!(result.is_ok(), "Should handle Unicode edge case: {:?}", test_string);
    }
}

#[test]
fn test_many_admins_and_relays() {
    let mls = DialogMls::new();
    let creator_keys = Keys::generate();
    let creator_identity = creator_keys.public_key();
    let kp_result = mls.generate_key_package(&creator_identity).unwrap();
    
    // Generate many admin keys
    let mut admins = vec![creator_identity];
    for _ in 0..100 {
        admins.push(Keys::generate().public_key());
    }
    
    // Generate many relay URLs
    let mut relays = vec![];
    for i in 0..50 {
        relays.push(format!("wss://relay{}.example.com", i));
    }
    
    let config = NostrGroupConfigData {
        name: "Large Group".to_string(),
        description: "Group with many admins and relays".to_string(),
        admins,
        relays,
        image_url: None,
        image_key: None,
    };
    
    let result = mls.create_group(&creator_identity, &kp_result.signature_keypair, config);
    assert!(result.is_ok(), "Should handle many admins and relays");
    
    if let Ok(group_result) = result {
        assert!(!group_result.group_state.group_id.is_empty());
        assert_eq!(group_result.group_state.epoch, 0);
    }
}

#[test]
fn test_key_package_generation_stress() {
    let mls = DialogMls::new();
    let keys = Keys::generate();
    let identity = keys.public_key();
    
    // Generate many key packages rapidly
    let mut key_packages = vec![];
    for _ in 0..100 {
        let kp_result = mls.generate_key_package(&identity);
        assert!(kp_result.is_ok(), "Key package generation should not fail");
        key_packages.push(kp_result.unwrap());
    }
    
    // Verify all key packages are unique
    for i in 0..key_packages.len() {
        for j in (i + 1)..key_packages.len() {
            assert_ne!(
                key_packages[i].serialized_key_package,
                key_packages[j].serialized_key_package,
                "Key packages should be unique"
            );
        }
    }
    
    // Verify all can be parsed back
    for kp in &key_packages {
        let parsed = mls.parse_key_package(&kp.serialized_key_package);
        assert!(parsed.is_ok(), "Generated key package should be parseable");
        
        // Verify compatibility
        let key_package = parsed.unwrap();
        assert!(mls.validate_nostr_compatibility(&key_package).is_ok());
    }
}

#[test]
fn test_error_types_and_messages() {
    let mls = DialogMls::new();
    
    // Test specific error types
    let invalid_kp_result = mls.parse_key_package(&vec![0; 10]);
    match invalid_kp_result {
        Err(_) => {
            // Error should have a meaningful message
            // We can't easily test the exact error type without exposing more internals
        }
        Ok(_) => panic!("Should have failed with invalid key package data"),
    }
    
    // Test welcome processing errors
    let keys = Keys::generate();
    let identity = keys.public_key();
    let kp_result = mls.generate_key_package(&identity).unwrap();
    
    let invalid_welcome_result = mls.process_welcome(&vec![1, 2, 3], &kp_result.signature_keypair);
    match invalid_welcome_result {
        Err(_) => {
            // Should have appropriate error
        }
        Ok(_) => panic!("Should have failed with invalid welcome data"),
    }
}

#[test]
fn test_concurrent_operations() {
    use std::sync::Arc;
    use std::thread;
    
    let mls = Arc::new(DialogMls::new());
    let mut handles = vec![];
    
    // Spawn multiple threads doing key package generation
    for i in 0..10 {
        let mls_clone = Arc::clone(&mls);
        let handle = thread::spawn(move || {
            let keys = Keys::generate();
            let identity = keys.public_key();
            
            // Each thread generates multiple key packages
            for _ in 0..10 {
                let result = mls_clone.generate_key_package(&identity);
                assert!(result.is_ok(), "Thread {} key package generation failed", i);
            }
        });
        handles.push(handle);
    }
    
    // Wait for all threads to complete
    for handle in handles {
        handle.join().expect("Thread should complete successfully");
    }
}