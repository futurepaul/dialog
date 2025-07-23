//! Test with REAL relay communication to reproduce InvalidNodeSignature
//! 
//! This test uses the actual Nostr relay at ws://localhost:10547 to simulate
//! the exact CLI flow with network communication, caching, and timing.

use dialog_mls::{MemoryDialogMls, NostrGroupConfigData};
use nostr::{Keys, SecretKey, Kind, Timestamp, UnsignedEvent, Tag, TagKind, EventBuilder, Filter};
use nostr_sdk::{Client, RelayUrl, SingleLetterTag};
use nostr::nips::nip59::UnwrappedGift;
use openmls_traits::storage::StorageProvider;
use std::str::FromStr;
use std::time::Duration;
use std::sync::{Arc, Mutex};
use std::collections::HashMap;
use tempfile::TempDir;

// Same atomic storage as before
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

// CLI operation with REAL relay communication
struct RealCliOperation {
    storage: Arc<AtomicCliStorage>,
    keys: Keys,
    identity: String,
    client: Client,
}

impl RealCliOperation {
    async fn new(storage: Arc<AtomicCliStorage>, keys: Keys) -> Result<Self, Box<dyn std::error::Error>> {
        let identity = keys.public_key().to_string();
        
        // Create real Nostr client
        let client = Client::new(&keys);
        let relay_url = RelayUrl::parse("ws://localhost:10547")?;
        client.add_relay(relay_url).await?;
        client.connect().await;
        
        println!("🌐 [{}] Connected to real relay", identity);
        
        Ok(Self { storage, keys, identity, client })
    }

    // Execute CLI operation with real relay communication
    async fn execute<F, Fut, R>(&self, action_name: &str, action: F) -> Result<R, Box<dyn std::error::Error>>
    where
        F: FnOnce(&MemoryDialogMls, &Client) -> Fut,
        Fut: std::future::Future<Output = Result<R, Box<dyn std::error::Error>>>,
    {
        println!("\n🔄 [{}] CLI Operation: {}", self.identity, action_name);
        
        // LOAD - Create fresh MLS instance and restore from storage
        let mut mls = MemoryDialogMls::new();
        if let Some(stored_data) = self.storage.load_mls_memory_storage(&self.identity)? {
            println!("   📥 [{}] Restoring from storage", self.identity);
            mls.provider_mut().restore_storage(&stored_data)?;
        } else {
            println!("   🆕 [{}] Starting with fresh storage", self.identity);
        }
        
        // ACTION - Perform operation with real relay
        println!("   ⚡ [{}] Executing: {}", self.identity, action_name);
        let result = action(&mls, &self.client).await?;
        
        // SAVE - Always persist state after operation  
        let serialized = mls.provider().serialize_storage()?;
        self.storage.store_mls_memory_storage(&self.identity, &serialized)?;
        println!("   ✅ [{}] Operation completed", self.identity);
        
        Ok(result)
    }

    async fn publish_key_package(&self) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let keys = self.keys.clone();
        self.execute("publish-key-package", move |mls, client| async move {
                // Generate key package  
                let kp_result = mls.generate_key_package(&keys.public_key())?;
                
                // Publish to relay (simulate CLI's key package publishing)
                let kp_event = EventBuilder::new(
                    Kind::Custom(443), // MLS Key Package kind
                    nostr::util::hex::encode(&kp_result.serialized_key_package),
                    []
                ).to_event(&keys)?;
                
                println!("   📤 Publishing key package to relay: {} bytes", kp_result.serialized_key_package.len());
                client.send_event(&kp_event).await.map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;
                
                Ok(kp_result.serialized_key_package)
        }).await
    }

    async fn create_group_and_invite(&self, bob_pubkey: nostr::PublicKey) -> Result<(), Box<dyn std::error::Error>> {
        let keys = self.keys.clone();
        self.execute("create-group-and-invite", move |mls, client| async move {
                // First, fetch Bob's key package from relay
                println!("   🔍 Fetching Bob's key package from relay...");
                let filter = Filter::new()
                    .kind(Kind::Custom(443))
                    .author(bob_pubkey)
                    .limit(1);
                
                let events = client.fetch_events(filter, Duration::from_secs(10)).await
                    .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;
                
                let bob_kp_event = events.into_iter().next()
                    .ok_or("No key package found for Bob on relay")?;
                
                let bob_kp_data = nostr::util::hex::decode(&bob_kp_event.content)
                    .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;
                
                println!("   📥 Retrieved Bob's key package from relay: {} bytes", bob_kp_data.len());
                
                // Create group
                let alice_kp_result = mls.generate_key_package(&keys.public_key())?;
                let group_config = NostrGroupConfigData {
                    name: "Real Relay Test Group".to_string(),
                    description: "Testing with real relay".to_string(),
                    admins: vec![keys.public_key()],
                    relays: vec!["ws://localhost:10547".to_string()],
                    image_url: None,
                    image_key: None,
                };
                
                let group_result = mls.create_group(
                    &keys.public_key(),
                    &alice_kp_result.signature_keypair,
                    &group_config
                )?;
                
                // Add Bob to group
                let add_result = mls.add_members(
                    &group_result.group_state,
                    &alice_kp_result.signature_keypair,
                    vec![(bob_pubkey, bob_kp_data)],
                )?;
                
                // Get welcome message for Bob
                let (_, welcome_data) = add_result.welcome_messages.into_iter().next()
                    .ok_or("No welcome message generated for Bob")?;
                
                // Create gift-wrapped welcome exactly like CLI
                let group_id = nostr::util::hex::encode(&group_result.group_state.group_id);
                let rumor = UnsignedEvent::new(
                    keys.public_key(),
                    Timestamp::now(),
                    Kind::Custom(444), // MLS Welcome
                    vec![
                        Tag::custom(TagKind::SingleLetter(SingleLetterTag::lowercase(nostr::Alphabet::H)), 
                                   vec![group_id]),
                        Tag::custom(TagKind::Custom("type".into()), vec!["welcome".to_string()]),
                    ],
                    nostr::util::hex::encode(&welcome_data)
                );
                
                // Gift wrap and publish to relay
                let gift_wrapped = EventBuilder::gift_wrap(&keys, &bob_pubkey, rumor, None).await
                    .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;
                
                println!("   📤 Publishing gift-wrapped welcome to relay");
                client.send_event(&gift_wrapped).await.map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;
                
                Ok(())
        }).await
    }

    async fn accept_invite_from_relay(&self) -> Result<(), Box<dyn std::error::Error>> {
        let keys = self.keys.clone();
        self.execute("accept-invite", move |mls, client| async move {
                // Fetch gift-wrapped invites from relay - EXACTLY like CLI does
                println!("   🔍 Fetching invites from relay...");
                let filter = Filter::new()
                    .kind(Kind::GiftWrap)
                    .pubkey(keys.public_key()) // Invites for us
                    .limit(10);
                
                let events = client.fetch_events(filter, Duration::from_secs(10)).await
                    .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;
                
                println!("   📨 Found {} potential invites", events.len());
                
                // Try to decrypt each gift wrap to find welcome messages
                for event in events {
                    match UnwrappedGift::from_gift_wrap(&keys, &event).await {
                        Ok(unwrapped) => {
                            if unwrapped.rumor.kind == Kind::Custom(444) {
                                println!("   🎁 Found welcome message in gift wrap");
                                
                                // Decode the welcome data
                                let welcome_data = nostr::util::hex::decode(&unwrapped.rumor.content)
                                    .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)?;
                                
                                println!("   🚨 CRITICAL: Processing welcome from REAL RELAY");
                                println!("   Welcome size: {} bytes", welcome_data.len());
                                
                                // THIS is where the CLI fails with InvalidNodeSignature
                                match mls.process_welcome(&welcome_data) {
                                    Ok(_) => {
                                        println!("   ✅ SUCCESS! Welcome processed from real relay");
                                        return Ok(());
                                    }
                                    Err(e) => {
                                        println!("   ❌ FAILURE! InvalidNodeSignature with real relay: {}", e);
                                        println!("   🎯 FOUND THE ROOT CAUSE: Real relay communication causes the issue!");
                                        
                                        // This is the exact error the CLI encounters
                                        return Err(Box::new(e) as Box<dyn std::error::Error>);
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            println!("   🔒 Could not decrypt gift wrap (not for us): {}", e);
                        }
                    }
                }
                
                Err(Box::new(std::io::Error::new(std::io::ErrorKind::NotFound, "No welcome messages found on relay")) as Box<dyn std::error::Error>)
        }).await
    }
}

#[tokio::test]
async fn test_real_relay_invalidnode_reproduction() -> Result<(), Box<dyn std::error::Error>> {
    println!("🔬 Testing with REAL relay communication at ws://localhost:10547");
    
    // Shared storage
    let storage = AtomicCliStorage::new();
    
    // Create deterministic keys  
    let alice_secret = SecretKey::from_str("1111111111111111111111111111111111111111111111111111111111111111")?;
    let alice_keys = Keys::new(alice_secret);
    
    let bob_secret = SecretKey::from_str("2222222222222222222222222222222222222222222222222222222222222222")?;
    let bob_keys = Keys::new(bob_secret);
    
    println!("Alice: {}", alice_keys.public_key());
    println!("Bob: {}", bob_keys.public_key());
    
    // Create CLI operations with real relay clients
    let alice_cli = RealCliOperation::new(storage.clone(), alice_keys.clone()).await?;
    let bob_cli = RealCliOperation::new(storage.clone(), bob_keys.clone()).await?;
    
    // Small delay to ensure relay connection
    tokio::time::sleep(Duration::from_millis(500)).await;
    
    // Step 1: Bob publishes key package to real relay
    println!("\n=== Step 1: Bob publishes key package ===");
    let _bob_kp_data = bob_cli.publish_key_package().await?;
    
    // Small delay for relay propagation
    tokio::time::sleep(Duration::from_millis(1000)).await;
    
    // Step 2: Alice creates group and sends invite via real relay  
    println!("\n=== Step 2: Alice creates group and sends invite ===");
    alice_cli.create_group_and_invite(bob_keys.public_key()).await?;
    
    // Small delay for relay propagation
    tokio::time::sleep(Duration::from_millis(1000)).await;
    
    // Step 3: 🚨 CRITICAL - Bob accepts invite from real relay
    println!("\n=== Step 3: 🚨 Bob accepts invite from real relay ===");
    match bob_cli.accept_invite_from_relay().await {
        Ok(_) => {
            println!("✅ Real relay test PASSED - No InvalidNodeSignature");
            println!("   → Real relay communication is NOT the issue");
        }
        Err(e) => {
            println!("❌ Real relay test FAILED: {}", e);
            println!("   🎯 CONFIRMED: Real relay communication causes InvalidNodeSignature!");
            
            // This would confirm that relay communication introduces the corruption
            return Err(e);
        }
    }
    
    Ok(())
}