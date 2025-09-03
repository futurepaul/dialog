use crate::{CliError, CliStorage};
use crate::utils::parse_pubkey;
use nostr::Keys;
use std::fs;
use nostr::{Event, Filter};
use nostr_sdk::prelude::*;
use std::time::Duration;
use dialog_lib::types::Profile;

// Helper functions for subscribe and wait pattern
async fn subscribe_and_wait(
    client: &Client,
    filter: Filter,
    wait_duration: Duration,
) -> Result<Vec<Event>, CliError> {
    // Use fetch_events which actually queries the relay and stores events in the database
    let events = client.fetch_events(filter, wait_duration).await
        .map_err(|e| CliError::General(format!("Failed to fetch events: {}", e)))?;
    
    Ok(events.into_iter().collect())
}

async fn subscribe_and_get_one(
    client: &Client,
    filter: Filter,
    wait_duration: Duration,
) -> Result<Option<Event>, CliError> {
    let events = subscribe_and_wait(client, filter, wait_duration).await?;
    Ok(events.into_iter().next())
}

pub fn generate_keys(output: Option<&str>) -> Result<(), CliError> {
    use nostr::ToBech32;
    let keys = Keys::generate();
    
    let nsec = keys.secret_key().to_bech32()
        .map_err(|e| CliError::General(format!("Failed to convert to nsec: {}", e)))?;
    let npub = keys.public_key().to_bech32()
        .map_err(|e| CliError::General(format!("Failed to convert to npub: {}", e)))?;
    
    let output_content = format!("{{
    \"secret_key\": \"{}\",
    \"public_key\": \"{}\",
    \"nsec\": \"{}\",
    \"npub\": \"{}\"
}}", keys.secret_key().display_secret(), keys.public_key().to_hex(), nsec, npub);
    
    if let Some(output_path) = output {
        fs::write(output_path, output_content)?;
        println!("Keys generated and saved to: {}", output_path);
    } else {
        println!("Generated keys:");
        println!("Secret key (nsec): {}", nsec);
        println!("Public key (npub): {}", npub);
        println!("Secret key (hex): {}", keys.secret_key().display_secret());
        println!("Public key (hex): {}", keys.public_key().to_hex());
    }
    
    Ok(())
}

pub fn get_pubkey(storage: &CliStorage) -> Result<(), CliError> {
    use nostr::ToBech32;
    let npub = storage.keys.public_key().to_bech32()
        .map_err(|e| CliError::General(format!("Failed to convert to npub: {}", e)))?;
    println!("{}", npub);
    Ok(())
}

pub async fn publish_keypackages(storage: &CliStorage, count: Option<u32>) -> Result<(), CliError> {
    let count = count.unwrap_or(10);
    
    use nostr::ToBech32;
    println!("Publishing {} key packages to relay", count);
    let npub = storage.keys.public_key().to_bech32()
        .map_err(|e| CliError::General(format!("Failed to convert to npub: {}", e)))?;
    println!("Publishing as: {}", npub);
    
    // Use DialogLib's publish_key_packages method which handles everything
    let event_ids = storage.dialog_lib()?.publish_key_packages(count).await
        .map_err(|e| CliError::General(format!("Failed to publish key packages: {}", e)))?;
    
    println!("✓ Successfully published {} key packages", event_ids.len());
    for (i, id) in event_ids.iter().enumerate() {
        println!("  [{}] Event ID: {}", i + 1, id);
    }
    
    Ok(())
}

pub async fn list_keypackages(storage: &CliStorage, mine: bool, pubkey: Option<&str>) -> Result<(), CliError> {
    use nostr::Kind;
    
    // Determine which pubkey to query for
    let target_pubkey = if mine || pubkey.is_none() {
        storage.keys.public_key()
    } else {
        parse_pubkey(pubkey.unwrap())
            .map_err(|e| CliError::General(format!("Invalid public key: {}", e)))?
    };
    
    use nostr::ToBech32;
    let target_npub = target_pubkey.to_bech32()
        .map_err(|e| CliError::General(format!("Failed to convert to npub: {}", e)))?;
    println!("Listing key packages for: {}", target_npub);
    
    // Query the relay for key packages (Kind 443)
    let filter = Filter::new()
        .author(target_pubkey)
        .kind(Kind::Custom(443))
        .limit(50);
    
    let client = storage.dialog_lib()?.client();
    
    // Subscribe and wait for events
    let events = subscribe_and_wait(client, filter, Duration::from_secs(2)).await?;
    
    if events.is_empty() {
        println!("No key packages found for {}", target_npub);
    } else {
        println!("\nFound {} key packages:", events.len());
        for (i, event) in events.iter().enumerate() {
            let timestamp = std::time::UNIX_EPOCH + std::time::Duration::from_secs(event.created_at.as_u64());
            println!("\n[{}] Key Package", i + 1);
            println!("  Event ID: {}", event.id);
            println!("  Created: {:?}", timestamp);
            println!("  Size: {} bytes", event.content.len() / 2); // hex to bytes
        }
    }
    
    Ok(())
}

pub async fn refresh_keypackages(storage: &CliStorage) -> Result<(), CliError> {
    use nostr::Kind;
    
    println!("Refreshing key packages...");
    
    // First, check how many key packages we currently have
    let filter = Filter::new()
        .author(storage.keys.public_key())
        .kind(Kind::Custom(443))
        .limit(100);
    
    let client = storage.dialog_lib()?.client();
    
    // Subscribe and wait for events
    let events = subscribe_and_wait(client, filter, Duration::from_secs(2)).await?;
    
    println!("Currently have {} key packages published", events.len());
    
    // Determine how many new packages to publish
    let target_count = 10; // Default target
    let to_publish = if events.len() < target_count {
        target_count - events.len()
    } else {
        println!("Already have sufficient key packages. Publishing 5 more for good measure.");
        5
    };
    
    if to_publish > 0 {
        println!("Publishing {} new key packages...", to_publish);
        
        // Use DialogLib's publish_key_packages method
        let event_ids = storage.dialog_lib()?.publish_key_packages(to_publish as u32).await
            .map_err(|e| CliError::General(format!("Failed to publish key packages: {}", e)))?;
        
        println!("✓ Successfully published {} key packages", event_ids.len());
    }
    
    // Show summary
    let new_total = events.len() + to_publish;
    println!("\nKey package refresh completed:");
    println!("  Previous count: {}", events.len());
    println!("  New packages: {}", to_publish);
    println!("  Total available: {}", new_total);
    
    Ok(())
}

pub async fn publish_profile(
    storage: &CliStorage, 
    name: &str, 
    about: Option<&str>, 
    picture: Option<&str>
) -> Result<(), CliError> {
    use dialog_lib::types::Profile;
    
    println!("Publishing profile...");
    println!("  Name: {}", name);
    if let Some(about) = about {
        println!("  About: {}", about);
    }
    if let Some(picture) = picture {
        println!("  Picture: {}", picture);
    }
    
    // Create profile object
    let mut profile = Profile::new();
    profile.display_name = Some(name.to_string());
    profile.about = about.map(|s| s.to_string());
    profile.picture = picture.map(|s| s.to_string());
    
    // Use DialogLib to publish the profile
    storage.dialog_lib()?.publish_profile(&profile).await
        .map_err(|e| CliError::General(format!("Failed to publish profile: {}", e)))?;
    
    use nostr::ToBech32;
    let npub = storage.keys.public_key().to_bech32()
        .map_err(|e| CliError::General(format!("Failed to convert to npub: {}", e)))?;
    println!("✓ Profile published successfully");
    println!("  Public key: {}", npub);
    
    Ok(())
}

pub async fn get_profile(storage: &CliStorage, pubkey: Option<&str>) -> Result<(), CliError> {
    use nostr::Kind;
    
    let target_pubkey = if let Some(pk) = pubkey {
        parse_pubkey(pk)
            .map_err(|e| CliError::General(format!("Invalid public key: {}", e)))?
    } else {
        storage.keys.public_key()
    };
    
    use nostr::ToBech32;
    let target_npub = target_pubkey.to_bech32()
        .map_err(|e| CliError::General(format!("Failed to convert to npub: {}", e)))?;
    println!("Fetching profile for: {}", target_npub);
    
    // Subscribe to profile events from relay
    let filter = Filter::new()
        .author(target_pubkey)
        .kind(Kind::Metadata)
        .limit(1);
    
    let client = storage.dialog_lib()?.client();
    
    // Subscribe and wait for the profile event
    let event = subscribe_and_get_one(client, filter, Duration::from_secs(2)).await?;
    
    if let Some(event) = event {
        // Parse the profile directly from the event
        let profile: Profile = serde_json::from_str(&event.content)
            .map_err(|e| CliError::General(format!("Failed to parse profile: {}", e)))?;
        println!("\n--- Profile ---");
        println!("Public key: {}", target_npub);
        if let Some(name) = &profile.display_name {
            println!("Name: {}", name);
        }
        if let Some(username) = &profile.name {
            println!("Username: {}", username);
        }
        if let Some(about) = &profile.about {
            println!("About: {}", about);
        }
        if let Some(picture) = &profile.picture {
            println!("Picture: {}", picture);
        }
        if let Some(banner) = &profile.banner {
            println!("Banner: {}", banner);
        }
        if let Some(website) = &profile.website {
            println!("Website: {}", website);
        }
        if let Some(lud16) = &profile.lud16 {
            println!("Lightning: {}", lud16);
        }
    } else {
        println!("No profile found for {}", target_npub);
    }
    
    Ok(())
}

pub async fn update_profile(
    storage: &CliStorage,
    name: Option<&str>,
    about: Option<&str>,
    picture: Option<&str>
) -> Result<(), CliError> {
    use dialog_lib::types::Profile;
    use nostr::Kind;
    
    println!("Updating profile...");
    
    // First, fetch the latest profile from the relay
    println!("Fetching current profile from relay...");
    
    // Subscribe to profile events (Kind 0) for our pubkey
    let filter = Filter::new()
        .author(storage.keys.public_key())
        .kind(Kind::Metadata)
        .limit(1);
    
    let client = storage.dialog_lib()?.client();
    
    // Subscribe and wait for the profile event
    let _event = subscribe_and_get_one(client, filter, Duration::from_secs(2)).await?;
    
    // Now try to load the profile
    let current_profile = storage.dialog_lib()?.load_profile(&storage.keys.public_key()).await
        .map_err(|e| CliError::General(format!("Failed to load current profile: {}", e)))?;
    
    // Start with existing profile or create new one
    let mut profile = current_profile.unwrap_or_else(Profile::new);
    
    // Update only the fields that were provided
    let mut updated = false;
    
    if let Some(new_name) = name {
        println!("  Updating name: {} -> {}", profile.display_name.as_deref().unwrap_or("(none)"), new_name);
        profile.display_name = Some(new_name.to_string());
        updated = true;
    }
    
    if let Some(new_about) = about {
        println!("  Updating about: {} -> {}", profile.about.as_deref().unwrap_or("(none)"), new_about);
        profile.about = Some(new_about.to_string());
        updated = true;
    }
    
    if let Some(new_picture) = picture {
        println!("  Updating picture: {} -> {}", profile.picture.as_deref().unwrap_or("(none)"), new_picture);
        profile.picture = Some(new_picture.to_string());
        updated = true;
    }
    
    if !updated {
        println!("No changes specified. Current profile:");
        println!("  Name: {}", profile.display_name.as_deref().unwrap_or("(not set)"));
        println!("  About: {}", profile.about.as_deref().unwrap_or("(not set)"));
        println!("  Picture: {}", profile.picture.as_deref().unwrap_or("(not set)"));
        return Ok(());
    }
    
    // Publish the updated profile
    storage.dialog_lib()?.publish_profile(&profile).await
        .map_err(|e| CliError::General(format!("Failed to publish updated profile: {}", e)))?;
    
    use nostr::ToBech32;
    let npub = storage.keys.public_key().to_bech32()
        .map_err(|e| CliError::General(format!("Failed to convert to npub: {}", e)))?;
    println!("✓ Profile updated successfully");
    println!("  Public key: {}", npub);
    
    Ok(())
}