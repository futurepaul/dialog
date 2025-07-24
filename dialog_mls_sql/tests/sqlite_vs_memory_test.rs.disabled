// Test: Does SQLite fix InvalidNodeSignature compared to MemoryStorage?

use dialog_mls::{MemoryDialogMls, NostrGroupConfigData};
use dialog_mls_sql::{SqliteDialogMls};
use nostr::Keys;
use tempfile::TempDir;

#[test]
fn test_sqlite_fixes_invalid_node_signature() {
    println!("\n=== Testing if SQLite fixes InvalidNodeSignature ===\n");
    
    // First test with memory storage
    let memory_result = test_with_memory_storage();
    
    // Then test with SQLite storage
    let sqlite_result = test_with_sqlite_storage();
    
    // Print results
    println!("\n=== RESULTS ===");
    match &memory_result {
        Ok(_) => println!("Memory Storage: ✅ SUCCESS"),
        Err(e) => println!("Memory Storage: ❌ FAILED - {}", e),
    }
    
    match &sqlite_result {
        Ok(_) => println!("SQLite Storage: ✅ SUCCESS"),
        Err(e) => println!("SQLite Storage: ❌ FAILED - {}", e),
    }
    
    // Analyze
    println!("\n=== ANALYSIS ===");
    if memory_result.is_err() && sqlite_result.is_ok() {
        println!("🎉 SQLite storage FIXES the InvalidNodeSignature issue!");
        println!("The issue was related to MemoryStorage serialization/deserialization");
    } else if memory_result.is_err() && sqlite_result.is_err() {
        println!("😞 SQLite storage does NOT fix the issue");
        println!("The problem is elsewhere in the MLS implementation");
    } else if memory_result.is_ok() && sqlite_result.is_ok() {
        println!("🤔 Both storage types work in this basic test");
        println!("The issue might require the specific serialization/restore scenario");
    }
}

fn test_with_memory_storage() -> Result<(), String> {
    println!("Testing with MemoryStorage...");
    
    let alice_mls = MemoryDialogMls::new();
    let bob_mls = MemoryDialogMls::new();
    
    run_test_scenario(alice_mls, bob_mls, "Memory")
}

fn test_with_sqlite_storage() -> Result<(), String> {
    println!("\nTesting with SQLite storage...");
    
    let temp_dir = TempDir::new().map_err(|e| e.to_string())?;
    let alice_db = temp_dir.path().join("alice.db");
    let bob_db = temp_dir.path().join("bob.db");
    
    let alice_mls = SqliteDialogMls::new(&alice_db).map_err(|e| format!("{:?}", e))?;
    let bob_mls = SqliteDialogMls::new(&bob_db).map_err(|e| format!("{:?}", e))?;
    
    run_test_scenario(alice_mls, bob_mls, "SQLite")
}

fn run_test_scenario<T>(alice_mls: T, bob_mls: T, storage_type: &str) -> Result<(), String>
where
    T: dialog_mls::DialogMlsOperations,
{
    // Generate keys
    let alice_keys = Keys::generate();
    let bob_keys = Keys::generate();
    
    // Bob creates key package
    let bob_kp = bob_mls.generate_key_package(&bob_keys.public_key())
        .map_err(|e| format!("Failed to generate Bob's key package: {:?}", e))?;
    
    // Alice creates her key package
    let alice_kp = alice_mls.generate_key_package(&alice_keys.public_key())
        .map_err(|e| format!("Failed to generate Alice's key package: {:?}", e))?;
    
    // Alice creates group
    let config = NostrGroupConfigData {
        name: format!("Test Group ({})", storage_type),
        description: "Testing storage".to_string(),
        admins: vec![alice_keys.public_key()],
        relays: vec!["wss://relay.test.com".to_string()],
        image_url: None,
        image_key: None,
    };
    
    let group_result = alice_mls.create_group(
        &alice_keys.public_key(),
        &alice_kp.signature_keypair,
        &config
    ).map_err(|e| format!("Failed to create group: {:?}", e))?;
    
    // Alice adds Bob
    let add_result = alice_mls.add_members(
        &group_result.group_state,
        &alice_kp.signature_keypair,
        vec![(bob_keys.public_key(), bob_kp.serialized_key_package)]
    ).map_err(|e| format!("Failed to add Bob: {:?}", e))?;
    
    // Bob processes welcome
    let (_bob_pubkey, welcome_bytes) = &add_result.welcome_messages[0];
    
    match bob_mls.join_group_from_welcome(
        welcome_bytes,
        &[bob_kp.key_package.hash_ref(bob_mls.provider().crypto()).unwrap()]
    ) {
        Ok(_) => {
            println!("   ✅ {} storage: Bob successfully joined!", storage_type);
            Ok(())
        }
        Err(e) => {
            println!("   ❌ {} storage: Bob failed to join - {:?}", storage_type, e);
            Err(format!("{} storage failed: {:?}", storage_type, e))
        }
    }
}

// Trait to abstract over the two MLS implementations
trait DialogMlsOperations {
    fn generate_key_package(&self, identity: &nostr::PublicKey) -> dialog_mls::Result<dialog_mls::KeyPackageResult>;
    fn create_group(&self, creator_identity: &nostr::PublicKey, creator_signature_keypair: &openmls_basic_credential::SignatureKeyPair, group_config: &NostrGroupConfigData) -> dialog_mls::Result<dialog_mls::GroupCreationResult>;
    fn add_members(&self, group_state: &dialog_mls::MlsGroupState, signer: &openmls_basic_credential::SignatureKeyPair, key_packages: Vec<(nostr::PublicKey, Vec<u8>)>) -> dialog_mls::Result<dialog_mls::UpdateGroupResult>;
    fn join_group_from_welcome(&self, welcome_data: &[u8], own_key_package_refs: &[openmls::ciphersuite::hash_ref::HashReference]) -> dialog_mls::Result<dialog_mls::JoinGroupResult>;
    fn provider(&self) -> &dyn std::any::Any;
}

// Implement for MemoryDialogMls
impl DialogMlsOperations for MemoryDialogMls {
    fn generate_key_package(&self, identity: &nostr::PublicKey) -> dialog_mls::Result<dialog_mls::KeyPackageResult> {
        self.generate_key_package(identity)
    }
    
    fn create_group(&self, creator_identity: &nostr::PublicKey, creator_signature_keypair: &openmls_basic_credential::SignatureKeyPair, group_config: &NostrGroupConfigData) -> dialog_mls::Result<dialog_mls::GroupCreationResult> {
        self.create_group(creator_identity, creator_signature_keypair, group_config)
    }
    
    fn add_members(&self, group_state: &dialog_mls::MlsGroupState, signer: &openmls_basic_credential::SignatureKeyPair, key_packages: Vec<(nostr::PublicKey, Vec<u8>)>) -> dialog_mls::Result<dialog_mls::UpdateGroupResult> {
        self.add_members(group_state, signer, key_packages)
    }
    
    fn join_group_from_welcome(&self, welcome_data: &[u8], own_key_package_refs: &[openmls::ciphersuite::hash_ref::HashReference]) -> dialog_mls::Result<dialog_mls::JoinGroupResult> {
        self.join_group_from_welcome(welcome_data, own_key_package_refs)
    }
    
    fn provider(&self) -> &dyn std::any::Any {
        self.provider() as &dyn std::any::Any
    }
}

// Implement for SqliteDialogMls
impl DialogMlsOperations for SqliteDialogMls {
    fn generate_key_package(&self, identity: &nostr::PublicKey) -> dialog_mls::Result<dialog_mls::KeyPackageResult> {
        self.generate_key_package(identity)
    }
    
    fn create_group(&self, creator_identity: &nostr::PublicKey, creator_signature_keypair: &openmls_basic_credential::SignatureKeyPair, group_config: &NostrGroupConfigData) -> dialog_mls::Result<dialog_mls::GroupCreationResult> {
        self.create_group(creator_identity, creator_signature_keypair, group_config)
    }
    
    fn add_members(&self, group_state: &dialog_mls::MlsGroupState, signer: &openmls_basic_credential::SignatureKeyPair, key_packages: Vec<(nostr::PublicKey, Vec<u8>)>) -> dialog_mls::Result<dialog_mls::UpdateGroupResult> {
        self.add_members(group_state, signer, key_packages)
    }
    
    fn join_group_from_welcome(&self, welcome_data: &[u8], own_key_package_refs: &[openmls::ciphersuite::hash_ref::HashReference]) -> dialog_mls::Result<dialog_mls::JoinGroupResult> {
        self.join_group_from_welcome(welcome_data, own_key_package_refs)
    }
    
    fn provider(&self) -> &dyn std::any::Any {
        self.provider() as &dyn std::any::Any
    }
}