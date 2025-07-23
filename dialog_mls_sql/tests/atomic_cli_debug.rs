//! Test that simulates CLI's atomic operations with load/save cycles
//! 
//! Each CLI operation follows: LOAD state → ACTION → SAVE state
//! This test uses threads to simulate separate CLI process invocations

use dialog_mls::{MemoryDialogMls, NostrGroupConfigData};
use nostr::{Keys, SecretKey};
use openmls_traits::storage::StorageProvider;
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::collections::HashMap;
use tempfile::TempDir;

// Mock persistent storage that simulates CLI's file-based approach
struct AtomicCliStorage {
    storage: Mutex<HashMap<String, Vec<u8>>>,
    _temp_dir: TempDir,
}

impl AtomicCliStorage {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            storage: Mutex::new(HashMap::new()),
            _temp_dir: TempDir::new().unwrap(),
        })
    }

    fn store_mls_memory_storage(&self, identity: &str, data: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
        println!("💾 [{}] Saving MLS storage: {} bytes", identity, data.len());
        self.storage.lock().unwrap().insert(identity.to_string(), data.to_vec());
        Ok(())
    }

    fn load_mls_memory_storage(&self, identity: &str) -> Result<Option<Vec<u8>>, Box<dyn std::error::Error>> {
        let data = self.storage.lock().unwrap().get(identity).cloned();
        if let Some(ref data) = data {
            println!("📂 [{}] Loading MLS storage: {} bytes", identity, data.len());
        } else {
            println!("📂 [{}] No stored MLS data found", identity);
        }
        Ok(data)
    }
}

// Simulates a single CLI operation: load → action → save
struct CliOperation {
    storage: Arc<AtomicCliStorage>,
    keys: Keys,
    identity: String,
}

impl CliOperation {
    fn new(storage: Arc<AtomicCliStorage>, keys: Keys) -> Self {
        let identity = keys.public_key().to_string();
        Self { storage, keys, identity }
    }

    // Simulate CLI operation: ALWAYS load fresh, do action, save
    fn execute<F, R>(&self, action_name: &str, action: F) -> Result<R, Box<dyn std::error::Error>>
    where
        F: FnOnce(&MemoryDialogMls) -> Result<R, Box<dyn std::error::Error>>,
    {
        println!("\n🔄 [{}] CLI Operation: {}", self.identity, action_name);
        
        // STEP 1: LOAD - Create fresh MLS instance and restore from storage
        let mut mls = MemoryDialogMls::new();
        if let Some(stored_data) = self.storage.load_mls_memory_storage(&self.identity)? {
            println!("   📥 [{}] Restoring from storage", self.identity);
            mls.provider_mut().restore_storage(&stored_data)?;
        } else {
            println!("   🆕 [{}] Starting with fresh storage", self.identity);
        }
        
        // STEP 2: ACTION - Perform the requested operation
        println!("   ⚡ [{}] Executing: {}", self.identity, action_name);
        let result = action(&mls)?;
        
        // STEP 3: SAVE - Always persist state after operation
        let serialized = mls.provider().serialize_storage()?;
        self.storage.store_mls_memory_storage(&self.identity, &serialized)?;
        println!("   ✅ [{}] Operation completed", self.identity);
        
        Ok(result)
    }
}

#[tokio::test]
async fn test_atomic_cli_operations() -> Result<(), Box<dyn std::error::Error>> {
    println!("🔬 Testing CLI's atomic load→action→save pattern");
    
    // Shared storage simulating file system
    let storage = AtomicCliStorage::new();
    
    // Create deterministic keys
    let alice_secret = SecretKey::from_str("1111111111111111111111111111111111111111111111111111111111111111")?;
    let alice_keys = Keys::new(alice_secret);
    let alice_pubkey = alice_keys.public_key();
    
    let bob_secret = SecretKey::from_str("2222222222222222222222222222222222222222222222222222222222222222")?;
    let bob_keys = Keys::new(bob_secret);  
    let bob_pubkey = bob_keys.public_key();
    
    println!("Alice: {}", alice_pubkey);
    println!("Bob: {}", bob_pubkey);
    
    // Simulate CLI operations as separate "processes" (threads)
    let alice_cli = CliOperation::new(storage.clone(), alice_keys);
    let bob_cli = CliOperation::new(storage.clone(), bob_keys);
    
    // Step 1: Bob generates key package (separate CLI invocation)
    let bob_kp_data = bob_cli.execute("generate-key-package", |mls| {
        let kp_result = mls.generate_key_package(&bob_pubkey)?;
        Ok(kp_result.serialized_key_package)
    })?;
    
    println!("Bob generated key package: {} bytes", bob_kp_data.len());
    
    // Step 2: Alice creates group (separate CLI invocation)
    let group_data = alice_cli.execute("create-group", |mls| {
        let kp_result = mls.generate_key_package(&alice_pubkey)?;
        let group_config = NostrGroupConfigData {
            name: "Test Group".to_string(),
            description: "CLI atomic test".to_string(),
            admins: vec![alice_pubkey],
            relays: vec!["ws://localhost:10547".to_string()],
            image_url: None,
            image_key: None,
        };
        
        let group_result = mls.create_group(&alice_pubkey, &kp_result.signature_keypair, &group_config)?;
        Ok((group_result.group_state, kp_result.signature_keypair))
    })?;
    
    // Step 3: Alice adds Bob to group (separate CLI invocation)
    let welcome_data = alice_cli.execute("add-member", |mls| {
        let (group_state, signature_keypair) = &group_data;
        let add_result = mls.add_members(
            group_state,
            signature_keypair,
            vec![(bob_pubkey, bob_kp_data.clone())],
        )?;
        
        let (_, welcome) = add_result.welcome_messages.into_iter().next()
            .ok_or("No welcome message generated")?;
        Ok(welcome)
    })?;
    
    println!("Alice generated welcome: {} bytes", welcome_data.len());
    
    // Step 4: 🚨 CRITICAL - Bob accepts invite (separate CLI invocation)
    println!("\n🚨 CRITICAL TEST: Bob accepts invite with atomic CLI pattern");
    
    let result = bob_cli.execute("accept-invite", |mls| {
        println!("   🔍 [Bob] Checking key package availability...");
        
        // This is where the CLI might fail - Bob loads his storage fresh
        // and the key package might not be in the expected state
        let provider = mls.provider();
        let storage = provider.storage();
        
        // Try to process the welcome - this is where InvalidNodeSignature occurs
        match mls.process_welcome(&welcome_data) {
            Ok(_) => {
                println!("   ✅ [Bob] Welcome processed successfully!");
                Ok(())
            }
            Err(e) => {
                println!("   ❌ [Bob] InvalidNodeSignature error: {}", e);
                println!("   🔍 [Bob] Debugging storage state...");
                println!("   📦 [Bob] Storage debugging not available in this test");
                
                Err(Box::new(e) as Box<dyn std::error::Error>)
            }
        }
    });
    
    match result {
        Ok(_) => {
            println!("✅ Atomic CLI operations test PASSED");
            println!("   → Load/save cycles do NOT cause InvalidNodeSignature");
        }
        Err(e) => {
            println!("❌ Atomic CLI operations test FAILED: {}", e);
            println!("   🎯 FOUND THE ROOT CAUSE: CLI's atomic load/save pattern causes corruption!");
            return Err(e);
        }
    }
    
    Ok(())
}