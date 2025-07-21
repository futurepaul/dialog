#[cfg(test)]
mod tests {
    use crate::crypto_provider::{DialogMlsProvider, MemoryDialogMlsProvider};
    use crate::constants::DEFAULT_CIPHERSUITE;
    use openmls::prelude::*;
    use openmls_basic_credential::SignatureKeyPair;
    use openmls_memory_storage::MemoryStorage;
    use std::io::{Read, Write, Seek};
    
    #[test]
    #[cfg(feature = "persistence")]
    fn test_key_package_persistence_issue() {
        // Test setup
        let credential = BasicCredential::new(b"Test User".to_vec());
        let signature_keys = SignatureKeyPair::new(DEFAULT_CIPHERSUITE.signature_algorithm()).unwrap();
        
        // Create provider with storage
        let storage = MemoryStorage::default();
        let crypto = DialogMlsProvider::new_with_storage(storage.clone());
        
        let credential_with_key = CredentialWithKey {
            credential: credential.into(),
            signature_key: signature_keys.public().into(),
        };
        
        // Create and store a key package
        let key_package_bundle = KeyPackage::builder()
            .build(
                DEFAULT_CIPHERSUITE,
                &crypto,
                &signature_keys,
                credential_with_key.clone()
            )
            .unwrap();
        
        let key_package = key_package_bundle.key_package().clone();
        let key_package_hash = crypto.storage()
            .key_package_hash(&key_package)
            .unwrap();
            
        println!("Created key package with hash: {:?}", key_package_hash);
        
        // Simulate persistence save
        #[cfg(feature = "persistence")]
        {
            let mut temp_file = tempfile::tempfile().unwrap();
            storage.save_to_file(&temp_file)
                .expect("Failed to save storage");
            
            // Reset to beginning for reading
            temp_file.seek(std::io::SeekFrom::Start(0)).unwrap();
            
            // Read the file contents
            let mut serialized_storage = Vec::new();
            temp_file.read_to_end(&mut serialized_storage).unwrap();
        
        println!("Serialized storage size: {} bytes", serialized_storage.len());
        
        // Create new storage and load from persistence
        let mut new_storage = MemoryStorage::default();
        new_storage.load_from_file(&mut std::io::Cursor::new(&serialized_storage))
            .expect("Failed to load storage");
            
        // Create new provider with loaded storage
        let new_crypto = MemoryDialogMlsProvider::new_with_storage(new_storage);
        
        // Try to retrieve the key package
        let retrieved_kp = new_crypto.storage()
            .key_package(&key_package_hash);
            
        match retrieved_kp {
            Ok(kp) => {
                println!("✓ Successfully retrieved key package after persistence");
                
                // Now validate it
                let key_package_in = KeyPackageIn::from(kp);
                match key_package_in.validate(&new_crypto, ProtocolVersion::default()) {
                    Ok(_) => println!("✓ Validation passed after persistence!"),
                    Err(e) => {
                        println!("✗ Validation failed after persistence: {:?}", e);
                        panic!("Key package validation failed after persistence");
                    }
                }
            }
            Err(e) => {
                println!("✗ Failed to retrieve key package: {:?}", e);
                panic!("Key package retrieval failed after persistence");
            }
        }
    }
    
    #[test]
    fn test_welcome_processing_with_persistence() {
        // This test will simulate the full flow of:
        // 1. Bob creates key package
        // 2. Alice uses it to add Bob to group
        // 3. Storage is persisted and reloaded
        // 4. Bob processes welcome with reloaded storage
        
        // Bob's setup
        let bob_credential = BasicCredential::new(b"Bob".to_vec());
        let bob_sig_keys = SignatureKeyPair::new(DEFAULT_CIPHERSUITE.signature_algorithm()).unwrap();
        let bob_storage = MemoryStorage::default();
        let bob_crypto = MemoryDialogMlsProvider::new_with_storage(bob_storage.clone());
        
        let bob_credential_with_key = CredentialWithKey {
            credential: bob_credential.into(),
            signature_key: bob_sig_keys.public().into(),
        };
        
        // Bob creates key package
        let bob_kp_bundle = KeyPackage::builder()
            .build(
                DEFAULT_CIPHERSUITE,
                &bob_crypto,
                &bob_sig_keys,
                bob_credential_with_key.clone()
            )
            .unwrap();
            
        let bob_key_package = bob_kp_bundle.key_package().clone();
        
        // Alice's setup
        let alice_credential = BasicCredential::new(b"Alice".to_vec());
        let alice_sig_keys = SignatureKeyPair::new(DEFAULT_CIPHERSUITE.signature_algorithm()).unwrap();
        let alice_crypto = MemoryDialogMlsProvider::new();
        
        let alice_credential_with_key = CredentialWithKey {
            credential: alice_credential.into(),
            signature_key: alice_sig_keys.public().into(),
        };
        
        // Alice creates group
        let group_id = GroupId::from_slice(b"test_group");
        let mut alice_group = MlsGroup::new(
            &alice_crypto,
            &alice_sig_keys,
            &MlsGroupCreateConfig::default(),
            group_id.clone(),
            alice_credential_with_key,
        )
        .unwrap();
        
        // Alice adds Bob using his key package
        let welcome = alice_group.add_members(
            &alice_crypto,
            &alice_sig_keys,
            &[bob_key_package.clone()]
        )
        .unwrap()
        .welcome_option
        .expect("Should have welcome message");
        
        println!("Alice created welcome message");
        
        // CRITICAL PART: Persist Bob's storage
        let mut serialized_storage = Vec::new();
        bob_storage.save_to_file(&mut std::io::Cursor::new(&mut serialized_storage))
            .expect("Failed to save Bob's storage");
            
        // Create new Bob storage and provider (simulating restart)
        let mut bob_new_storage = MemoryStorage::default();
        bob_new_storage.load_from_file(&mut std::io::Cursor::new(&serialized_storage))
            .expect("Failed to load Bob's storage");
            
        let bob_new_crypto = MemoryDialogMlsProvider::new_with_storage(bob_new_storage);
        
        // Bob processes welcome with new provider
        let staged_welcome = StagedWelcome::new_from_welcome(
            &bob_new_crypto,
            &MlsGroupJoinConfig::default(),
            welcome,
            None
        );
        
        match staged_welcome {
            Ok(staged) => {
                println!("✓ Staged welcome created successfully");
                
                // Try to create the group
                let bob_group = staged.into_group(&bob_new_crypto);
                match bob_group {
                    Ok(_) => println!("✓ Bob successfully joined group after persistence!"),
                    Err(e) => {
                        println!("✗ Failed to create group from staged welcome: {:?}", e);
                        panic!("Group creation failed after persistence");
                    }
                }
            }
            Err(e) => {
                println!("✗ Failed to create staged welcome: {:?}", e);
                panic!("This is where InvalidNodeSignature occurs with persistence!");
            }
        }
    }
}