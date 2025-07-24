//! Test that reproduces the CLI's exact restoration pattern
//! 
//! This test mimics the CLI's MlsService::new_with_restoration flow exactly
//! to identify where the InvalidNodeSignature occurs.

use dialog_mls::{MemoryDialogMls, NostrGroupConfigData};
use nostr::{Keys, SecretKey, PublicKey};
use openmls_traits::storage::StorageProvider;
use std::str::FromStr;
use std::sync::Arc;
use tempfile::TempDir;

// Minimal mock of UnifiedEventStore for testing
struct MockStore {
    storage: std::sync::Mutex<std::collections::HashMap<String, Vec<u8>>>,
    _temp_dir: TempDir,
}

impl MockStore {
    fn new() -> Self {
        Self {
            storage: std::sync::Mutex::new(std::collections::HashMap::new()),
            _temp_dir: TempDir::new().unwrap(),
        }
    }

    fn store_mls_memory_storage(&self, identity: &str, data: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
        self.storage.lock().unwrap().insert(identity.to_string(), data.to_vec());
        Ok(())
    }

    fn load_mls_memory_storage(&self, identity: &str) -> Result<Option<Vec<u8>>, Box<dyn std::error::Error>> {
        Ok(self.storage.lock().unwrap().get(identity).cloned())
    }
}

// Minimal MLS service that mimics CLI's exact pattern
struct TestMlsService {
    mls: MemoryDialogMls,
    store: Arc<MockStore>,
    keys: Keys,
}

impl TestMlsService {
    /// Create with restoration - exactly like CLI
    async fn new_with_restoration(store: Arc<MockStore>, keys: Keys) -> Result<Self, Box<dyn std::error::Error>> {
        let mut mls = MemoryDialogMls::new();
        
        // Try to restore the serialized MemoryStorage - EXACTLY like CLI
        let identity = keys.public_key().to_string();
        if let Some(stored_data) = store.load_mls_memory_storage(&identity)? {
            println!("🔄 Restoring MemoryStorage for {} - {} bytes", identity, stored_data.len());
            mls.provider_mut().restore_storage(&stored_data)?;
        } else {
            println!("🆕 No stored MemoryStorage found for {}, starting fresh", identity);
        }
        
        let service = Self {
            mls,
            store: store.clone(),
            keys,
        };
        
        // Save the current state after restoration - EXACTLY like CLI
        service.persist_memory_storage().await?;
        
        Ok(service)
    }
    
    /// Persist storage - EXACTLY like CLI
    async fn persist_memory_storage(&self) -> Result<(), Box<dyn std::error::Error>> {
        let identity = self.keys.public_key().to_string();
        let serialized = self.mls.provider().serialize_storage()?;
        println!("💾 Persisting MemoryStorage for {} - {} bytes", identity, serialized.len());
        self.store.store_mls_memory_storage(&identity, &serialized)?;
        Ok(())
    }
    
    /// Generate key package - EXACTLY like CLI
    async fn generate_key_package(&self) -> Result<(), Box<dyn std::error::Error>> {
        println!("🔑 Generating key package for user {}", self.keys.public_key());
        
        let _kp_result = self.mls.generate_key_package(&self.keys.public_key())?;
        
        // Persist after key package generation - EXACTLY like CLI
        self.persist_memory_storage().await?;
        Ok(())
    }

    fn process_welcome(&self, welcome_data: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
        self.mls.process_welcome(welcome_data)?;
        Ok(())
    }

    fn provider(&self) -> &openmls_memory_storage::MemoryStorage {
        self.mls.provider().storage()
    }
}

#[tokio::test]
async fn test_cli_restoration_pattern() -> Result<(), Box<dyn std::error::Error>> {
    println!("🔬 Testing CLI's EXACT restoration pattern");
    
    // Setup identical to CLI
    let alice_secret = SecretKey::from_str("1111111111111111111111111111111111111111111111111111111111111111")?;
    let alice_keys = Keys::new(alice_secret);
    
    let bob_secret = SecretKey::from_str("2222222222222222222222222222222222222222222222222222222222222222")?;
    let bob_keys = Keys::new(bob_secret);
    
    // Create stores like CLI does
    let alice_store = Arc::new(MockStore::new());
    let bob_store = Arc::new(MockStore::new());
    
    println!("1. Creating Alice service with restoration");
    let alice_service = TestMlsService::new_with_restoration(alice_store, alice_keys.clone()).await?;
    
    println!("2. Creating Bob service with restoration");
    let bob_service = TestMlsService::new_with_restoration(bob_store, bob_keys.clone()).await?;
    
    println!("3. Alice generates key package (triggers persistence)");
    alice_service.generate_key_package().await?;
    
    println!("4. Bob generates key package (triggers persistence)");
    bob_service.generate_key_package().await?;
    
    println!("5. Alice creates group and adds Bob");
    let alice_pubkey = alice_keys.public_key();
    let bob_pubkey = bob_keys.public_key();
    
    // Get Bob's key package for adding to group
    let bob_kp_result = bob_service.mls.generate_key_package(&bob_pubkey)?;
    let hash_ref = bob_kp_result.key_package.hash_ref(bob_service.mls.provider().crypto())?;
    
    // Verify it exists in storage
    let bundle: Option<openmls::key_packages::KeyPackageBundle> = bob_service.provider().key_package(&hash_ref)?;
    assert!(bundle.is_some(), "Bob's key package should exist in storage");
    println!("   ✅ Bob's key package exists in storage: {:?}", hash_ref);
    
    // Create group with Alice
    let group_config = NostrGroupConfigData {
        name: "Test Group".to_string(),
        description: "A test group".to_string(),
        admins: vec![alice_pubkey],
        relays: vec!["ws://localhost:10547".to_string()],
        image_url: None,
        image_key: None,
    };
    
    // Generate Alice's signing keypair for group creation
    let alice_kp_result = alice_service.mls.generate_key_package(&alice_pubkey)?;
    
    // Create the group
    let group_result = alice_service.mls.create_group(
        &alice_pubkey,
        &alice_kp_result.signature_keypair,
        &group_config,
    )?;
    
    // Add Bob to the group
    let add_result = alice_service.mls.add_members(
        &group_result.group_state,
        &alice_kp_result.signature_keypair,
        vec![(bob_pubkey, bob_kp_result.serialized_key_package)],
    )?;
    
    // Get Bob's welcome message
    let (_, welcome_data) = add_result.welcome_messages.into_iter().next()
        .ok_or("No welcome message generated for Bob")?;
    
    println!("6. 🚨 CRITICAL TEST: Bob processes welcome with RESTORED storage");
    println!("   Welcome data: {} bytes", welcome_data.len());
    
    // THIS is where the CLI fails - but our minimal test passes
    match bob_service.process_welcome(&welcome_data) {
        Ok(_) => {
            println!("   ✅ SUCCESS! Welcome processed correctly with CLI restoration pattern");
        }
        Err(e) => {
            println!("   ❌ FAILURE! InvalidNodeSignature reproduced: {}", e);
            println!("   🎯 This confirms the CLI restoration pattern causes the issue!");
            return Err(e);
        }
    }
    
    println!("✅ CLI restoration pattern test completed successfully");
    Ok(())
}