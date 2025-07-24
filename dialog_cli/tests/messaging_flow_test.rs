use dialog_lib::{DialogError, UnifiedEventStore, mls_service_sqlite::SqliteMlsService};
use dialog_mls_sql::NostrGroupConfigData;
use nostr::Keys;
use std::fs;
use std::sync::Arc;
use tempfile::TempDir;

#[tokio::test]
async fn test_key_package_generation() -> Result<(), DialogError> {
    let temp_dir = TempDir::new().unwrap();
    let keys = Keys::generate();
    let db_path = temp_dir.path().join("test");
    fs::create_dir_all(&db_path).unwrap();
    
    let store = UnifiedEventStore::new(&db_path, keys.clone())?;
    let store = Arc::new(store);
    let mls_db_path = temp_dir.path().join("mls.db");
    let mls_service = SqliteMlsService::new_with_restoration(store, keys.clone(), mls_db_path).await?;
    
    // Generate multiple key packages
    let mut packages = Vec::new();
    for _ in 0..5 {
        let kp = mls_service.generate_key_package().await?;
        packages.push(kp);
    }
    
    assert_eq!(packages.len(), 5);
    println!("✓ Generated 5 key packages successfully");
    
    // Each package should have a non-empty serialized form
    for (i, kp) in packages.iter().enumerate() {
        assert!(!kp.serialized_key_package.is_empty());
        println!("  Package {}: {} bytes", i + 1, kp.serialized_key_package.len());
    }
    
    Ok(())
}

#[tokio::test]
async fn test_group_creation() -> Result<(), DialogError> {
    let temp_dir = TempDir::new().unwrap();
    let alice_keys = Keys::generate();
    let alice_pubkey = alice_keys.public_key();
    
    let db_path = temp_dir.path().join("alice");
    fs::create_dir_all(&db_path).unwrap();
    
    let store = UnifiedEventStore::new(&db_path, alice_keys.clone())?;
    let store = Arc::new(store);
    let alice_mls_db = temp_dir.path().join("alice_mls.db");
    let alice_mls = SqliteMlsService::new_with_restoration(store, alice_keys.clone(), alice_mls_db).await?;
    
    // Create a simple group
    let config = NostrGroupConfigData {
        name: "Test Group".to_string(),
        description: "A test group for unit testing".to_string(),
        admins: vec![alice_pubkey],
        relays: vec!["ws://localhost:10547".to_string()],
        image_url: None,
        image_key: None,
    };
    
    let result = alice_mls.create_group(config).await?;
    
    println!("✓ Created group: {}", hex::encode(&result.group_state.group_id));
    println!("  Epoch: {}", result.group_state.epoch);
    
    // Verify group was stored
    let group_metadata = alice_mls.get_group_metadata(&result.group_state.group_id).await?;
    assert_eq!(group_metadata.name(), "Test Group");
    assert_eq!(group_metadata.description(), "A test group for unit testing");
    
    Ok(())
}

#[tokio::test]
async fn test_message_sending() -> Result<(), DialogError> {
    let temp_dir = TempDir::new().unwrap();
    let alice_keys = Keys::generate();
    let alice_pubkey = alice_keys.public_key();
    
    let db_path = temp_dir.path().join("alice");
    fs::create_dir_all(&db_path).unwrap();
    
    let store = UnifiedEventStore::new(&db_path, alice_keys.clone())?;
    let store = Arc::new(store);
    let alice_mls_db = temp_dir.path().join("alice_mls.db");
    let alice_mls = SqliteMlsService::new_with_restoration(store, alice_keys.clone(), alice_mls_db).await?;
    
    // Create a group
    let config = NostrGroupConfigData {
        name: "Message Test Group".to_string(),
        description: "Testing message sending".to_string(),
        admins: vec![alice_pubkey],
        relays: vec!["ws://localhost:10547".to_string()],
        image_url: None,
        image_key: None,
    };
    
    let result = alice_mls.create_group(config).await?;
    let group_id = result.group_state.group_id.clone();
    
    // Send messages
    let msg1_id = alice_mls.send_message(&group_id, "Hello, world!").await?;
    println!("✓ Sent message 1: {}", msg1_id);
    
    let msg2_id = alice_mls.send_message(&group_id, "This is a test message").await?;
    println!("✓ Sent message 2: {}", msg2_id);
    
    // Verify messages were sent (have event IDs)
    assert_ne!(msg1_id.to_string(), msg2_id.to_string());
    
    Ok(())
}

#[tokio::test]
async fn test_group_members() -> Result<(), DialogError> {
    let temp_dir = TempDir::new().unwrap();
    let alice_keys = Keys::generate();
    let alice_pubkey = alice_keys.public_key();
    
    let db_path = temp_dir.path().join("alice");
    fs::create_dir_all(&db_path).unwrap();
    
    let store = UnifiedEventStore::new(&db_path, alice_keys.clone())?;
    let store = Arc::new(store);
    let alice_mls_db = temp_dir.path().join("alice_mls.db");
    let alice_mls = SqliteMlsService::new_with_restoration(store, alice_keys.clone(), alice_mls_db).await?;
    
    // Create a group
    let config = NostrGroupConfigData {
        name: "Members Test Group".to_string(),
        description: "Testing group members".to_string(),
        admins: vec![alice_pubkey],
        relays: vec!["ws://localhost:10547".to_string()],
        image_url: None,
        image_key: None,
    };
    
    let result = alice_mls.create_group(config).await?;
    let group_id = result.group_state.group_id.clone();
    
    // Get group members
    let members = alice_mls.get_group_members(&group_id).await?;
    
    // Should have at least the creator
    assert!(!members.is_empty());
    println!("✓ Group has {} member(s)", members.len());
    
    // Check that Alice is a member
    let alice_is_member = members.iter().any(|(pubkey, _)| pubkey == &alice_pubkey);
    assert!(alice_is_member, "Alice should be a member of the group");
    
    Ok(())
}

#[tokio::test]
async fn test_process_message_error_handling() -> Result<(), DialogError> {
    let temp_dir = TempDir::new().unwrap();
    let alice_keys = Keys::generate();
    
    let db_path = temp_dir.path().join("alice");
    fs::create_dir_all(&db_path).unwrap();
    
    let store = UnifiedEventStore::new(&db_path, alice_keys.clone())?;
    let store = Arc::new(store);
    let alice_mls_db = temp_dir.path().join("alice_mls.db");
    let alice_mls = SqliteMlsService::new_with_restoration(store, alice_keys.clone(), alice_mls_db).await?;
    
    // Try to send a message to a non-existent group
    let fake_group_id = vec![0u8; 32];
    let result = alice_mls.send_message(&fake_group_id, "This should fail").await;
    
    assert!(result.is_err());
    println!("✓ Correctly failed to send message to non-existent group");
    
    Ok(())
}