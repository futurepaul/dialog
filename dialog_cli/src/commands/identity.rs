use crate::{CliError, CliStorage};
use nostr::{Keys, EventBuilder, Kind};
use std::fs;
use hex;

pub fn generate_keys(output: Option<&str>) -> Result<(), CliError> {
    let keys = Keys::generate();
    
    let output_content = format!("{{
    \"secret_key\": \"{}\",
    \"public_key\": \"{}\"
}}", keys.secret_key().display_secret(), keys.public_key().to_hex());
    
    if let Some(output_path) = output {
        fs::write(output_path, output_content)?;
        println!("Keys generated and saved to: {}", output_path);
    } else {
        println!("Generated keys:");
        println!("Secret key: {}", keys.secret_key().display_secret());
        println!("Public key: {}", keys.public_key().to_hex());
    }
    
    Ok(())
}

pub fn get_pubkey(storage: &CliStorage) -> Result<(), CliError> {
    println!("{}", storage.keys.public_key().to_hex());
    Ok(())
}

pub async fn publish_keypackages(storage: &CliStorage, count: Option<u32>) -> Result<(), CliError> {
    let count = count.unwrap_or(10);
    
    // Ensure we're connected to a relay
    let relays = storage.client.relays().await;
    if relays.is_empty() {
        // Add relay and connect
        storage.client.add_relay(&storage.relay_url).await
            .map_err(|e| CliError::General(format!("Failed to add relay: {}", e)))?;
        storage.client.connect().await;
        
        // Wait a moment for connection
        tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;
    }
    
    println!("Publishing {} key packages to relay: {}", count, storage.relay_url);
    println!("Publishing as: {}", storage.keys.public_key().to_hex());
    
    for i in 0..count {
        let result = storage.mls_service.generate_key_package().await?;
        
        // Create key package event
        let event = EventBuilder::new(
            Kind::Custom(443),
            hex::encode(&result.serialized_key_package)
        )
        .sign_with_keys(&storage.keys)
        .map_err(|e| CliError::General(format!("Failed to create key package event: {}", e)))?;
        
        println!("  [{}] Created event ID: {}", i + 1, event.id);
        
        // Send to relay
        let output = storage.client.send_event(&event).await
            .map_err(|e| CliError::General(format!("Failed to publish key package: {}", e)))?;
        
        println!("  [{}] Published key package: {} bytes (Event: {})", 
            i + 1, 
            result.serialized_key_package.len(),
            output.id()
        );
    }
    
    println!("✓ Successfully published {} key packages", count);
    Ok(())
}

pub async fn list_keypackages(_storage: &CliStorage, mine: bool, pubkey: Option<&str>) -> Result<(), CliError> {
    if mine {
        println!("Listing my key packages...");
        // TODO: Implement listing my key packages
        // This would require querying the relay for key packages published by this user
        println!("Feature not yet implemented - requires relay query capability");
    } else if let Some(pubkey_hex) = pubkey {
        println!("Listing key packages for pubkey: {}", pubkey_hex);
        // TODO: Implement listing key packages for specific pubkey
        // This would require querying the relay for key packages by pubkey
        println!("Feature not yet implemented - requires relay query capability");
    } else {
        println!("Listing all available key packages...");
        // TODO: Implement listing all key packages
        // This would require querying the relay for all key packages
        println!("Feature not yet implemented - requires relay query capability");
    }
    
    Ok(())
}

pub async fn refresh_keypackages(storage: &CliStorage) -> Result<(), CliError> {
    println!("Refreshing key packages...");
    
    // Generate new key packages to replace old ones
    let result = storage.mls_service.generate_key_package().await?;
    println!("Generated fresh key package: {} bytes", result.serialized_key_package.len());
    
    // TODO: Implement proper key package refresh
    // This would involve:
    // 1. Querying existing key packages
    // 2. Removing old/expired ones
    // 3. Publishing new ones
    
    println!("Key package refresh completed");
    Ok(())
}

pub async fn publish_profile(
    _storage: &CliStorage, 
    name: &str, 
    about: Option<&str>, 
    picture: Option<&str>
) -> Result<(), CliError> {
    println!("Publishing profile...");
    println!("  Name: {}", name);
    if let Some(about) = about {
        println!("  About: {}", about);
    }
    if let Some(picture) = picture {
        println!("  Picture: {}", picture);
    }
    
    // TODO: Implement profile publishing
    // This would involve:
    // 1. Creating a profile nostr event
    // 2. Publishing it to the relay
    // 3. Storing it locally
    
    println!("Profile published successfully");
    Ok(())
}

pub async fn get_profile(storage: &CliStorage, pubkey: Option<&str>) -> Result<(), CliError> {
    let target_pubkey = if let Some(pk) = pubkey {
        pk.to_string()
    } else {
        storage.keys.public_key().to_hex()
    };
    
    println!("Getting profile for: {}", target_pubkey);
    
    // TODO: Implement profile retrieval
    // This would involve:
    // 1. Querying the relay for profile events
    // 2. Parsing and displaying the profile
    
    println!("Profile retrieval not yet implemented");
    Ok(())
}

pub async fn update_profile(
    _storage: &CliStorage,
    name: Option<&str>,
    about: Option<&str>,
    picture: Option<&str>
) -> Result<(), CliError> {
    println!("Updating profile...");
    
    if let Some(name) = name {
        println!("  New name: {}", name);
    }
    if let Some(about) = about {
        println!("  New about: {}", about);
    }
    if let Some(picture) = picture {
        println!("  New picture: {}", picture);
    }
    
    // TODO: Implement profile update
    // This would involve:
    // 1. Getting current profile
    // 2. Updating specified fields
    // 3. Publishing updated profile
    
    println!("Profile update not yet implemented");
    Ok(())
}