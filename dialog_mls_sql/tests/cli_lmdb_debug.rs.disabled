//! Test using CLI's actual LMDB storage to reproduce InvalidNodeSignature
//! 
//! This test uses the exact same LMDB storage system as the CLI to identify
//! if there are storage-specific issues causing the corruption.

use dialog_mls::{MemoryDialogMls, NostrGroupConfigData};
use nostr::{Keys, SecretKey};
use openmls_traits::storage::StorageProvider;
use std::str::FromStr;
use std::sync::Arc;
use tempfile::TempDir;

// We'll use dialog_lib's actual UnifiedEventStore with LMDB backend
use dialog_lib::UnifiedEventStore;

struct CliLmdbOperation {
    store: Arc<UnifiedEventStore>,
    keys: Keys,
    identity: String,
    _temp_dir: TempDir, // Keep temp dir alive
}

impl CliLmdbOperation {
    fn new(keys: Keys) -> Result<Self, Box<dyn std::error::Error>> {
        let identity = keys.public_key().to_string();
        
        // Create temporary directory for LMDB storage - EXACTLY like CLI
        let temp_dir = TempDir::new()?;
        let storage_path = temp_dir.path().join("lmdb_storage");
        std::fs::create_dir_all(&storage_path)?;
        
        println!("📁 [{}] Created LMDB storage at: {:?}", identity, storage_path);
        
        // Create UnifiedEventStore with LMDB backend - EXACTLY like CLI
        let store = Arc::new(UnifiedEventStore::new(&storage_path, keys.clone())?);
        
        Ok(Self { store, keys, identity, _temp_dir: temp_dir })
    }

    // Simulate CLI operation: ALWAYS load fresh, do action, save
    fn execute<F, R>(&self, action_name: &str, action: F) -> Result<R, Box<dyn std::error::Error>>
    where
        F: FnOnce(&MemoryDialogMls, &Arc<UnifiedEventStore>) -> Result<R, Box<dyn std::error::Error>>,
    {
        println!("\n🔄 [{}] CLI LMDB Operation: {}", self.identity, action_name);
        
        // STEP 1: LOAD - Create fresh MLS instance and restore from LMDB
        let mut mls = MemoryDialogMls::new();
        if let Some(stored_data) = self.store.backend().load_mls_memory_storage(&self.identity)? {
            println!("   📥 [{}] Restoring from LMDB: {} bytes", self.identity, stored_data.len());
            mls.provider_mut().restore_storage(&stored_data)?;
        } else {
            println!("   🆕 [{}] No LMDB storage found, starting fresh", self.identity);
        }
        
        // STEP 2: ACTION - Perform the requested operation
        println!("   ⚡ [{}] Executing: {}", self.identity, action_name);
        let result = action(&mls, &self.store)?;
        
        // STEP 3: SAVE - Always persist state to LMDB after operation
        let serialized = mls.provider().serialize_storage()?;
        self.store.backend().store_mls_memory_storage(&self.identity, &serialized)?;
        println!("   ✅ [{}] Persisted to LMDB: {} bytes", self.identity, serialized.len());
        
        Ok(result)
    }
}

#[tokio::test]
async fn test_cli_lmdb_storage_corruption() -> Result<(), Box<dyn std::error::Error>> {
    println!("🔬 Testing with CLI's ACTUAL LMDB storage");
    
    // Create deterministic keys
    let alice_secret = SecretKey::from_str("1111111111111111111111111111111111111111111111111111111111111111")?;
    let alice_keys = Keys::new(alice_secret);
    let alice_pubkey = alice_keys.public_key();
    
    let bob_secret = SecretKey::from_str("2222222222222222222222222222222222222222222222222222222222222222")?;
    let bob_keys = Keys::new(bob_secret);  
    let bob_pubkey = bob_keys.public_key();
    
    println!("Alice: {}", alice_pubkey);
    println!("Bob: {}", bob_pubkey);
    
    // Create CLI operations with REAL LMDB storage
    let alice_cli = CliLmdbOperation::new(alice_keys)?;
    let bob_cli = CliLmdbOperation::new(bob_keys)?;
    
    // Step 1: Bob generates key package with LMDB persistence
    let bob_kp_data = bob_cli.execute("generate-key-package", |mls, _store| {
        let kp_result = mls.generate_key_package(&bob_pubkey)?;
        Ok(kp_result.serialized_key_package)
    })?;
    
    println!("Bob generated key package: {} bytes", bob_kp_data.len());
    
    // Step 2: Alice creates group with LMDB persistence
    let group_data = alice_cli.execute("create-group", |mls, _store| {
        let kp_result = mls.generate_key_package(&alice_pubkey)?;
        let group_config = NostrGroupConfigData {
            name: "LMDB Test Group".to_string(),
            description: "Testing with real LMDB storage".to_string(),
            admins: vec![alice_pubkey],
            relays: vec!["ws://localhost:10547".to_string()],
            image_url: None,
            image_key: None,
        };
        
        let group_result = mls.create_group(&alice_pubkey, &kp_result.signature_keypair, &group_config)?;
        Ok((group_result.group_state, kp_result.signature_keypair))
    })?;
    
    // Step 3: Alice adds Bob to group with LMDB persistence  
    let welcome_data = alice_cli.execute("add-member", |mls, _store| {
        let (group_state, signature_keypair) = &group_data;
        let add_result = mls.add_members(
            group_state,
            signature_keypair,
            vec![(bob_pubkey, bob_kp_data.clone())],
        )?;
        
        let (_, welcome) = add_result.welcome_messages.into_iter().next()
            .ok_or("No welcome message generated for Bob")?;
        Ok(welcome)
    })?;
    
    println!("Alice generated welcome: {} bytes", welcome_data.len());
    
    // Step 4: 🚨 CRITICAL - Bob accepts invite with REAL LMDB storage
    println!("\n🚨 CRITICAL TEST: Bob accepts invite with REAL CLI LMDB storage");
    
    let result = bob_cli.execute("accept-invite", |mls, _store| {
        println!("   🔍 [Bob] Checking key package availability in LMDB storage...");
        
        // Check storage state before processing welcome
        let provider = mls.provider();
        let storage = provider.storage();
        
        // This is where the CLI might fail - Bob loads his LMDB storage fresh
        // and the key package might be corrupted by the LMDB persistence cycle
        match mls.process_welcome(&welcome_data) {
            Ok(_) => {
                println!("   ✅ [Bob] Welcome processed successfully with LMDB storage!");
                Ok(())
            }
            Err(e) => {
                println!("   ❌ [Bob] InvalidNodeSignature error with LMDB: {}", e);
                println!("   🎯 FOUND THE ROOT CAUSE: LMDB storage corruption!");
                
                // Let's examine what's in LMDB storage
                println!("   🔍 [Bob] Debugging LMDB storage state...");
                
                // Check if we can access any storage info
                println!("   📦 [Bob] Storage type: {:?}", std::any::type_name_of_val(&storage));
                
                Err(Box::new(e) as Box<dyn std::error::Error>)
            }
        }
    });
    
    match result {
        Ok(_) => {
            println!("✅ LMDB storage test PASSED");
            println!("   → CLI's LMDB storage does NOT cause InvalidNodeSignature");
            println!("   → The issue must be elsewhere (network timing, etc.)");
        }
        Err(e) => {
            println!("❌ LMDB storage test FAILED: {}", e);
            println!("   🎯 CONFIRMED: CLI's LMDB storage causes the corruption!");
            println!("   → The issue is in the LMDB serialization/deserialization cycle");
            return Err(e);
        }
    }
    
    Ok(())
}