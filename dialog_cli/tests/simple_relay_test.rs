use dialog_cli::CliStorage;
use dialog_cli::commands::{connection, identity};
use nostr::Keys;
use std::time::Duration;
use tokio::time::sleep;
use tempfile::TempDir;

#[tokio::test]
#[ignore = "Requires local relay running on port 10547"]
async fn test_key_package_publishing() -> Result<(), Box<dyn std::error::Error>> {
    println!("Testing key package publishing...");
    
    let relay_url = "ws://localhost:10547";
    let temp_dir = TempDir::new()?;
    std::env::set_var("HOME", temp_dir.path());
    
    // Create user
    let alice_keys = Keys::generate();
    println!("Alice pubkey: {}", alice_keys.public_key());
    
    let mut alice_storage = CliStorage::new(alice_keys.clone()).await?;
    
    // Connect to relay
    connection::connect(&mut alice_storage, Some(relay_url.to_string())).await?;
    sleep(Duration::from_secs(1)).await;
    
    // Publish key packages
    println!("Publishing key packages...");
    identity::publish_keypackages(&alice_storage, Some(5)).await?;
    
    println!("✅ Key packages published successfully!");
    
    // Disconnect
    connection::disconnect(&mut alice_storage).await?;
    
    Ok(())
}

#[tokio::test]
#[ignore = "Requires local relay running on port 10547"]
async fn test_group_creation_only() -> Result<(), Box<dyn std::error::Error>> {
    use dialog_lib::mls::NostrGroupConfigData;
    
    println!("Testing group creation...");
    
    let relay_url = "ws://localhost:10547";
    let temp_dir = TempDir::new()?;
    std::env::set_var("HOME", temp_dir.path());
    
    // Create user
    let alice_keys = Keys::generate();
    println!("Alice pubkey: {}", alice_keys.public_key());
    
    let mut alice_storage = CliStorage::new(alice_keys.clone()).await?;
    
    // Connect to relay
    connection::connect(&mut alice_storage, Some(relay_url.to_string())).await?;
    sleep(Duration::from_secs(1)).await;
    
    // Create a group (no members)
    let config = NostrGroupConfigData {
        name: "Solo Test Group".to_string(),
        description: "A group with just Alice".to_string(),
        admins: vec![alice_keys.public_key()],
        relays: vec![relay_url.to_string()],
        image_url: None,
        image_key: None,
    };
    
    let result = alice_storage.mls_service.create_group(config).await?;
    let group_id = result.group_state.group_id.clone();
    println!("✅ Created group: {}", hex::encode(&group_id));
    
    // Send a message to the group
    let msg_id = alice_storage.mls_service.send_message(&group_id, "Hello to myself!").await?;
    println!("✅ Sent message: {}", msg_id);
    
    // Disconnect
    connection::disconnect(&mut alice_storage).await?;
    
    Ok(())
}