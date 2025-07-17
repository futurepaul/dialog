use crate::{CliError, CliStorage};
use dialog_mls::NostrGroupConfigData;
use nostr::{PublicKey, Kind};

pub async fn create_group_with_members(
    storage: &CliStorage,
    name: &str,
    description: Option<&str>,
    members: Option<&str>
) -> Result<(), CliError> {
    println!("Creating group: {}", name);
    if let Some(desc) = description {
        println!("  Description: {}", desc);
    }
    
    let config = NostrGroupConfigData {
        name: name.to_string(),
        description: description.unwrap_or("").to_string(),
        admins: vec![storage.keys.public_key()],
        relays: vec!["wss://relay.primal.net".to_string()],
        image_url: None,
        image_key: None,
    };
    
    let result = storage.mls_service.create_group(config).await?;
    let group_id_hex = nostr::util::hex::encode(&result.group_state.group_id);
    
    println!("Created group: {}", group_id_hex);
    println!("Group epoch: {}", result.group_state.epoch);
    
    // Add members if specified
    if let Some(member_list) = members {
        println!("Adding members to group...");
        let _group_id = result.group_state.group_id;
        add_members_to_group(storage, &group_id_hex, member_list).await?;
    }
    
    Ok(())
}

pub async fn create_group_from_contacts(
    storage: &CliStorage,
    name: &str,
    description: Option<&str>
) -> Result<(), CliError> {
    println!("Creating group from contacts: {}", name);
    
    // TODO: Get contacts from storage and add them to group
    // For now, just create empty group
    let config = NostrGroupConfigData {
        name: name.to_string(),
        description: description.unwrap_or("").to_string(),
        admins: vec![storage.keys.public_key()],
        relays: vec!["wss://relay.primal.net".to_string()],
        image_url: None,
        image_key: None,
    };
    
    let result = storage.mls_service.create_group(config).await?;
    let group_id_hex = nostr::util::hex::encode(&result.group_state.group_id);
    
    println!("Created group: {}", group_id_hex);
    println!("Note: Contact integration not yet implemented");
    
    Ok(())
}

pub async fn list_groups_verbose(storage: &CliStorage) -> Result<(), CliError> {
    let groups = storage.mls_service.list_groups().await?;
    
    if groups.is_empty() {
        println!("No groups found");
        return Ok(());
    }
    
    println!("Groups ({}):", groups.len());
    for group_id in groups {
        let group_id_hex = nostr::util::hex::encode(&group_id);
        println!("\n  Group ID: {}", group_id_hex);
        
        // Get group metadata
        match storage.mls_service.get_group_metadata(&group_id).await {
            Ok(metadata) => {
                println!("    Name: {}", metadata.name());
                println!("    Description: {}", metadata.description());
                println!("    Admins: {:?}", metadata.admins.iter().map(|pk| pk.to_hex()).collect::<Vec<_>>());
                println!("    Relays: {:?}", metadata.relays.iter().map(|url| url.to_string()).collect::<Vec<_>>());
            }
            Err(e) => println!("    Error getting metadata: {}", e),
        }
        
        // Get group members
        match storage.mls_service.get_group_members(&group_id).await {
            Ok(members) => {
                println!("    Members ({}):", members.len());
                for (pubkey, leaf_index) in members {
                    println!("      {} (leaf: {})", pubkey.to_hex(), leaf_index.u32());
                }
            }
            Err(e) => println!("    Error getting members: {}", e),
        }
    }
    
    Ok(())
}

pub async fn get_group_members(storage: &CliStorage, group_id: &str) -> Result<(), CliError> {
    let group_id_bytes = nostr::util::hex::decode(group_id)?;
    
    println!("Members for group {}:", group_id);
    
    match storage.mls_service.get_group_members(&group_id_bytes).await {
        Ok(members) => {
            if members.is_empty() {
                println!("  No members found");
            } else {
                println!("  {} members:", members.len());
                for (pubkey, leaf_index) in members {
                    println!("    {} (leaf: {})", pubkey.to_hex(), leaf_index.u32());
                }
            }
        }
        Err(e) => {
            return Err(CliError::General(format!("Failed to get group members: {}", e)));
        }
    }
    
    Ok(())
}

pub async fn leave_group(_storage: &CliStorage, group_id: &str) -> Result<(), CliError> {
    let _group_id_bytes = nostr::util::hex::decode(group_id)?;
    
    println!("Leaving group: {}", group_id);
    
    // TODO: Implement leave group functionality
    // This would involve:
    // 1. Generating a remove proposal for self
    // 2. Committing the proposal
    // 3. Removing group from local storage
    
    println!("Leave group not yet implemented");
    Ok(())
}

pub async fn delete_group(storage: &CliStorage, group_id: &str) -> Result<(), CliError> {
    let group_id_bytes = nostr::util::hex::decode(group_id)?;
    
    println!("Deleting group: {}", group_id);
    
    // Check if user is admin
    match storage.mls_service.get_group_metadata(&group_id_bytes).await {
        Ok(metadata) => {
            let my_pubkey = storage.keys.public_key();
            if !metadata.admins.contains(&my_pubkey) {
                return Err(CliError::General("Only group admins can delete groups".to_string()));
            }
        }
        Err(e) => return Err(CliError::General(format!("Failed to get group metadata: {}", e))),
    }
    
    // TODO: Implement group deletion
    // This would involve:
    // 1. Sending dissolution message to all members
    // 2. Removing group from local storage
    // 3. Cleaning up related data
    
    println!("Group deletion not yet implemented");
    Ok(())
}

pub async fn add_members_to_group(
    storage: &CliStorage,
    group_id: &str,
    members: &str
) -> Result<(), CliError> {
    use nostr_sdk::prelude::*;
    use dialog_lib::types::ConnectionStatus;
    
    let group_id_bytes = nostr::util::hex::decode(group_id)?;
    
    // Parse member list (comma-separated public keys)
    let member_pubkeys: Result<Vec<PublicKey>, _> = members
        .split(',')
        .map(|pk| pk.trim())
        .filter(|pk| !pk.is_empty())
        .map(|pk| PublicKey::from_hex(pk))
        .collect();
    
    let member_pubkeys = member_pubkeys
        .map_err(|_| CliError::General("Invalid public key format in member list".to_string()))?;
    
    if member_pubkeys.is_empty() {
        return Err(CliError::General("No valid members specified".to_string()));
    }
    
    println!("Adding {} members to group {}:", member_pubkeys.len(), group_id);
    for pk in &member_pubkeys {
        println!("  {}", pk.to_hex());
    }
    
    // Check if we're connected to any relays
    if storage.connection_status != ConnectionStatus::Connected {
        return Err(CliError::General("Not connected to any relays. Use 'dialog_cli --sk env connect' first".to_string()));
    }
    
    // Ensure we're connected to fetch key packages
    let relays = storage.dialog_lib.client().relays().await;
    if relays.is_empty() {
        storage.dialog_lib.client().add_relay(&storage.relay_url).await
            .map_err(|e| CliError::General(format!("Failed to add relay: {}", e)))?;
        storage.dialog_lib.client().connect().await;
        tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;
    }
    
    // Fetch key packages for each member from relays
    let mut members_with_key_packages = Vec::new();
    
    for pubkey in &member_pubkeys {
        println!("Fetching key package for {}...", pubkey.to_hex());
        
        // Create filter for key package events (Kind 443)
        let filter = Filter::new()
            .kind(Kind::Custom(443))
            .author(*pubkey)
            .limit(1);
        
        println!("  Using filter: Kind 443, Author: {}", pubkey.to_hex());
        
        // Fetch events with timeout
        let timeout = std::time::Duration::from_secs(10);
        match storage.dialog_lib.client().fetch_events(filter, timeout).await {
            Ok(events) => {
                println!("  Received {} events", events.len());
                if let Some(event) = events.first() {
                    // Extract key package data from event content
                    match nostr::util::hex::decode(&event.content) {
                        Ok(key_package_bytes) => {
                            println!("  ✓ Found key package for {}", pubkey.to_hex());
                            members_with_key_packages.push((*pubkey, key_package_bytes));
                        }
                        Err(e) => {
                            println!("  ✗ Invalid key package format for {}: {}", pubkey.to_hex(), e);
                            return Err(CliError::General(format!("Invalid key package for {}", pubkey.to_hex())));
                        }
                    }
                } else {
                    println!("  ✗ No key package found for {}", pubkey.to_hex());
                    return Err(CliError::General(format!("No key package found for {}. User may need to publish key packages first.", pubkey.to_hex())));
                }
            }
            Err(e) => {
                println!("  ✗ Failed to fetch key package for {}: {}", pubkey.to_hex(), e);
                return Err(CliError::General(format!("Failed to fetch key package for {}: {}", pubkey.to_hex(), e)));
            }
        }
    }
    
    if members_with_key_packages.is_empty() {
        return Err(CliError::General("No valid key packages found for any members".to_string()));
    }
    
    println!("\nAdding {} members to MLS group...", members_with_key_packages.len());
    
    // Add members to the MLS group using dialog_lib
    match storage.mls_service.add_members(&group_id_bytes, members_with_key_packages).await {
        Ok(result) => {
            println!("✓ Successfully added members to group");
            println!("  Group epoch: {}", result.new_state.epoch);
            println!("  Welcome messages to send: {}", result.welcome_messages.len());
            
            // Send welcome messages to new members
            if !result.welcome_messages.is_empty() {
                println!("\nSending welcome messages...");
                for (recipient_pubkey, welcome_data) in result.welcome_messages {
                    println!("  Sending welcome to {}...", recipient_pubkey.to_hex());
                    
                    // Create gift-wrapped welcome message (NIP-59)
                    match create_welcome_message(&storage.keys, &recipient_pubkey, &welcome_data, group_id).await {
                        Ok(gift_wrap_event) => {
                            println!("    DEBUG: Created gift wrap event: {}", gift_wrap_event.id);
                            println!("    DEBUG: Gift wrap pubkey: {}", gift_wrap_event.pubkey);
                            
                            // Check relay status before sending from CLI
                            let relays = storage.dialog_lib.client().relays().await;
                            println!("    DEBUG: CLI sending via DialogLib client - {} relay(s)", relays.len());
                            for (url, info) in &relays {
                                println!("    DEBUG: CLI relay {} status: {:?}", url, info.status());
                            }
                            
                            match storage.dialog_lib.client().send_event(&gift_wrap_event).await {
                                Ok(output) => {
                                    println!("    ✓ Welcome message sent: {}", output.id());
                                    println!("    DEBUG: CLI send success details: {:?}", output);
                                },
                                Err(e) => {
                                    println!("    ✗ Failed to send welcome message: {}", e);
                                    println!("    DEBUG: CLI send failed with error: {}", e);
                                },
                            }
                        }
                        Err(e) => println!("    ✗ Failed to create welcome message: {}", e),
                    }
                }
            }
            
            println!("\n✓ Member addition complete!");
        }
        Err(e) => {
            return Err(CliError::General(format!("Failed to add members to MLS group: {}", e)));
        }
    }
    
    Ok(())
}

// Helper function to create gift-wrapped welcome messages
async fn create_welcome_message(
    sender_keys: &nostr::Keys,
    recipient_pubkey: &PublicKey,
    welcome_data: &[u8],
    group_id: &str,
) -> Result<nostr::Event, Box<dyn std::error::Error>> {
    use nostr::{EventBuilder, Tag, TagKind, UnsignedEvent, SingleLetterTag};
    
    // Create the rumor (unsigned event) containing the welcome data  
    let rumor = UnsignedEvent::new(
        sender_keys.public_key(),
        nostr::Timestamp::now(),
        Kind::MlsWelcome, // Kind 444 - MLS Welcome message kind
        vec![
            Tag::custom(TagKind::SingleLetter(SingleLetterTag::lowercase(nostr::Alphabet::H)), vec![group_id.to_string()]),
            Tag::custom(TagKind::Custom("type".into()), vec!["welcome".to_string()]),
        ],
        nostr::util::hex::encode(welcome_data)
    );
    
    // Gift wrap the rumor for the recipient
    let gift_wrapped = EventBuilder::gift_wrap(sender_keys, recipient_pubkey, rumor, None).await?;
    
    Ok(gift_wrapped)
}

pub async fn remove_member_from_group(
    _storage: &CliStorage,
    group_id: &str,
    member: &str
) -> Result<(), CliError> {
    let _group_id_bytes = nostr::util::hex::decode(group_id)?;
    
    let member_pubkey = PublicKey::from_hex(member)
        .map_err(|_| CliError::General("Invalid public key format".to_string()))?;
    
    println!("Removing member {} from group {}", member_pubkey.to_hex(), group_id);
    
    // TODO: Implement remove member functionality
    // This would involve:
    // 1. Creating a remove proposal
    // 2. Committing the proposal
    // 3. Notifying the removed member
    
    println!("Remove member not yet implemented");
    Ok(())
}

pub async fn list_pending_invites(storage: &CliStorage) -> Result<(), CliError> {
    use dialog_lib::types::ConnectionStatus;
    
    // Check if we're connected to any relays
    if storage.connection_status != ConnectionStatus::Connected {
        return Err(CliError::General("Not connected to any relays. Use 'dialog_cli --sk env connect' first".to_string()));
    }
    
    println!("Fetching pending invites...");
    
    // Use the persistent DialogLib instance from storage
    // This ensures we use the same MLS instance that created the key packages
    
    // Use dialog_lib's list_pending_invites function
    match storage.dialog_lib.list_pending_invites().await {
        Ok(result) => {
            if result.invites.is_empty() {
                println!("No pending invites found");
            } else {
                println!("Pending invites ({}):", result.total_count);
                for invite in result.invites {
                    let group_id_hex = nostr::util::hex::encode(&invite.group_id);
                    println!("\n  Group ID: {}", group_id_hex);
                    println!("    Group Name: {}", invite.group_name);
                    
                    if let Some(inviter) = invite.inviter {
                        println!("    Inviter: {}", inviter.to_hex());
                    }
                    
                    println!("    Member Count: {}", invite.member_count);
                    println!("    Welcome Message: {} bytes", invite.welcome_data.len());
                    
                    let timestamp = std::time::UNIX_EPOCH + std::time::Duration::from_secs(invite.timestamp as u64);
                    if let Ok(duration) = timestamp.duration_since(std::time::UNIX_EPOCH) {
                        let datetime = std::time::SystemTime::UNIX_EPOCH + duration;
                        println!("    Received: {:?}", datetime);
                    }
                }
                
                println!("\nUse 'accept-invite --group-id <hex>' to accept an invite");
                println!("Use 'reject-invite --group-id <hex>' to reject an invite");
            }
        }
        Err(e) => {
            return Err(CliError::General(format!("Failed to list pending invites: {}", e)));
        }
    }
    
    Ok(())
}

pub async fn accept_invite(storage: &CliStorage, group_id: &str) -> Result<(), CliError> {
    use dialog_lib::types::ConnectionStatus;
    
    // Check if we're connected to any relays
    if storage.connection_status != ConnectionStatus::Connected {
        return Err(CliError::General("Not connected to any relays. Use 'dialog_cli --sk env connect' first".to_string()));
    }
    
    println!("Accepting invite for group: {}", group_id);
    
    // Use the persistent DialogLib instance from storage
    // This ensures we use the same MLS instance that created the key packages
    
    // First populate the cache by listing invites
    storage.dialog_lib.list_pending_invites().await?;
    
    // Use dialog_lib's accept_invite function
    match storage.dialog_lib.accept_invite(group_id).await {
        Ok(_) => {
            println!("✓ Successfully accepted invite!");
            println!("  Joined group: {}", group_id);
            
            // Try to get group metadata
            let group_id_bytes = nostr::util::hex::decode(group_id)?;
            if let Ok(metadata) = storage.mls_service.get_group_metadata(&group_id_bytes).await {
                println!("  Group name: {}", metadata.name());
                println!("  Group description: {}", metadata.description());
            }
            
            // Get group members
            if let Ok(members) = storage.mls_service.get_group_members(&group_id_bytes).await {
                println!("  Group members: {}", members.len());
                for (pubkey, leaf_index) in members.iter().take(5) { // Show first 5 members
                    println!("    {} (leaf: {})", pubkey.to_hex(), leaf_index.u32());
                }
                if members.len() > 5 {
                    println!("    ... and {} more", members.len() - 5);
                }
            }
        }
        Err(e) => {
            return Err(CliError::General(format!("Failed to accept invite: {}", e)));
        }
    }
    
    Ok(())
}

pub async fn reject_invite(_storage: &CliStorage, group_id: &str) -> Result<(), CliError> {
    println!("Rejecting invite for group: {}", group_id);
    
    // For now, we'll just acknowledge the rejection
    // TODO: Implement proper invite rejection in dialog_lib
    // This could be enhanced to:
    // 1. Remove the invite from pending list
    // 2. Send a rejection notification to the group admin
    // 3. Clean up any related local state
    
    println!("✓ Invite rejection noted for group: {}", group_id);
    println!("Note: Full invite rejection functionality not yet implemented in dialog_lib");
    
    Ok(())
}

pub async fn accept_all_invites(storage: &CliStorage) -> Result<(), CliError> {
    use dialog_lib::types::ConnectionStatus;
    
    // Check if we're connected to any relays
    if storage.connection_status != ConnectionStatus::Connected {
        return Err(CliError::General("Not connected to any relays. Use 'dialog_cli --sk env connect' first".to_string()));
    }
    
    println!("Accepting all pending invites...");
    
    // Use the persistent DialogLib instance from storage
    // This ensures we use the same MLS instance that created the key packages
    
    // Get list of pending invites
    let result = match storage.dialog_lib.list_pending_invites().await {
        Ok(result) => result,
        Err(e) => return Err(CliError::General(format!("Failed to list pending invites: {}", e))),
    };
    
    if result.invites.is_empty() {
        println!("No pending invites to accept");
        return Ok(());
    }
    
    println!("Found {} pending invites", result.total_count);
    
    let mut successful = 0;
    let mut failed = 0;
    
    for invite in result.invites {
        let group_id_hex = nostr::util::hex::encode(&invite.group_id);
        println!("\nAccepting invite for group: {} ({})", group_id_hex, invite.group_name);
        
        match storage.dialog_lib.accept_invite(&group_id_hex).await {
            Ok(_) => {
                println!("  ✓ Accepted");
                successful += 1;
            }
            Err(e) => {
                println!("  ✗ Failed: {}", e);
                failed += 1;
            }
        }
    }
    
    println!("\n--- Summary ---");
    println!("Successfully accepted: {}", successful);
    println!("Failed: {}", failed);
    
    Ok(())
}