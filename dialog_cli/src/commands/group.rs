use crate::{CliError, CliStorage};
use crate::utils::{parse_pubkey, parse_pubkey_list};
use dialog_lib::mls::NostrGroupConfigData;
use nostr::{PublicKey, Kind, EventId};
use nostr_sdk::prelude::*;

pub async fn create_group_with_members(
    storage: &mut CliStorage,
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
        relays: vec![storage.relay_url.clone()],
        image_url: None,
        image_key: None,
    };
    
    // Generate key package first (required for group creation)
    let kp_result = storage.mls_service.generate_key_package().await?;
    
    let result = storage.mls_service.create_group(&config, &kp_result).await?;
    
    // Get the Nostr group ID from the metadata (32 bytes) instead of MLS group ID (16 bytes)
    let group_metadata = storage.mls_service.get_group_metadata(&result.group_state.group_id).await?;
    let nostr_group_id_hex = nostr::util::hex::encode(&group_metadata.nostr_group_id);
    
    println!("Created group: {}", nostr_group_id_hex);
    println!("Group epoch: {}", result.group_state.epoch);
    
    // Add members if specified
    if let Some(member_list) = members {
        println!("Adding members to group...");
        add_members_to_group(storage, &nostr_group_id_hex, member_list).await?;
    }
    
    Ok(())
}


pub async fn list_groups_verbose(storage: &CliStorage) -> Result<(), CliError> {
    let groups = storage.mls_service.list_groups().await?;
    
    if groups.is_empty() {
        println!("No groups found");
        return Ok(());
    }
    
    println!("Groups ({}):", groups.len());
    for group_state in groups {
        // Get group metadata to display Nostr group ID (32 bytes)
        match storage.mls_service.get_group_metadata(&group_state.group_id).await {
            Ok(metadata) => {
                let nostr_group_id_hex = nostr::util::hex::encode(&metadata.nostr_group_id);
                println!("\n  Group ID: {}", nostr_group_id_hex);
                println!("    Name: {}", metadata.name());
                println!("    Description: {}", metadata.description());
                use nostr::ToBech32;
                let admin_npubs: Vec<String> = metadata.admins.iter()
                    .map(|pk| pk.to_bech32().unwrap_or_else(|_| pk.to_hex()))
                    .collect();
                println!("    Admins: {:?}", admin_npubs);
                println!("    Relays: {:?}", metadata.relays.iter().map(|url| url.to_string()).collect::<Vec<_>>());
            }
            Err(e) => {
                // Fall back to showing MLS group ID if metadata fails
                let mls_group_id_hex = nostr::util::hex::encode(&group_state.group_id);
                println!("\n  Group ID (MLS): {}", mls_group_id_hex);
                println!("    Error getting metadata: {}", e);
            }
        }
        
        // Get group members
        match storage.mls_service.get_group_members(&group_state.group_id).await {
            Ok(members) => {
                println!("    Members ({}):", members.len());
                for (pubkey, leaf_index) in members {
                    use nostr::ToBech32;
                    let npub = pubkey.to_bech32()
                        .unwrap_or_else(|_| pubkey.to_hex());
                    println!("      {} (leaf: {})", npub, leaf_index.u32());
                }
            }
            Err(e) => println!("    Error getting members: {}", e),
        }
    }
    
    Ok(())
}

pub async fn get_group_members(storage: &CliStorage, group_id: &str) -> Result<(), CliError> {
    let group_id_bytes = nostr::util::hex::decode(group_id)?;
    
    // Handle both MLS group ID (16 bytes) and Nostr group ID (32 bytes)
    let mls_group_id = if group_id_bytes.len() == 32 {
        // This is a Nostr group ID, need to find the corresponding MLS group
        match storage.mls_service.load_group_by_nostr_id(&group_id_bytes).await? {
            Some(group_state) => group_state.group_id,
            None => return Err(CliError::General("Group not found by Nostr ID".to_string())),
        }
    } else {
        // This is an MLS group ID
        group_id_bytes.clone()
    };
    
    println!("Members for group {}:", group_id);
    
    match storage.mls_service.get_group_members(&mls_group_id).await {
        Ok(members) => {
            if members.is_empty() {
                println!("  No members found");
            } else {
                println!("  {} members:", members.len());
                for (pubkey, leaf_index) in members {
                    use nostr::ToBech32;
                    let npub = pubkey.to_bech32()
                        .unwrap_or_else(|_| pubkey.to_hex());
                    println!("    {} (leaf: {})", npub, leaf_index.u32());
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
    
    // Handle both MLS group ID (16 bytes) and Nostr group ID (32 bytes)
    let mls_group_id = if group_id_bytes.len() == 32 {
        // This is a Nostr group ID, need to find the corresponding MLS group
        match storage.mls_service.load_group_by_nostr_id(&group_id_bytes).await? {
            Some(group_state) => group_state.group_id,
            None => return Err(CliError::General("Group not found by Nostr ID".to_string())),
        }
    } else {
        // This is an MLS group ID
        group_id_bytes.clone()
    };
    
    println!("Deleting group: {}", group_id);
    
    // Check if user is admin
    match storage.mls_service.get_group_metadata(&mls_group_id).await {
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
    storage: &mut CliStorage,
    group_id: &str,
    members: &str
) -> Result<(), CliError> {
    let group_id_bytes = nostr::util::hex::decode(group_id)?;
    
    // Parse member list (comma-separated public keys, supports hex and npub)
    let member_pubkeys = parse_pubkey_list(members)
        .map_err(|e| CliError::General(format!("Invalid public key format in member list: {}", e)))?;
    
    if member_pubkeys.is_empty() {
        return Err(CliError::General("No valid members specified".to_string()));
    }
    
    println!("Adding {} members to group {}:", member_pubkeys.len(), group_id);
    for pk in &member_pubkeys {
        use nostr::ToBech32;
        let npub = pk.to_bech32()
            .unwrap_or_else(|_| pk.to_hex());
        println!("  {}", npub);
    }
    
    // Ensure we have an active connection to fetch key packages
    storage.ensure_connected().await?;
    
    // Fetch key packages for each member from relays
    let mut members_with_key_packages = Vec::new();
    let mut key_package_event_ids = std::collections::HashMap::new();
    
    for pubkey in &member_pubkeys {
        use nostr::ToBech32;
        let npub = pubkey.to_bech32()
            .unwrap_or_else(|_| pubkey.to_hex());
        println!("Fetching key package for {}...", npub);
        
        // Create filter for key package events (Kind 443)
        // CRITICAL FIX: Fetch multiple key packages and select the newest one
        // This ensures we get a key package that Bob has in his current storage
        let filter = Filter::new()
            .kind(Kind::Custom(443))
            .author(*pubkey)
            .limit(20); // Get up to 20 most recent key packages
        
        println!("  Using filter: Kind 443, Author: {}, Limit: 20", npub);
        
        // Fetch events with timeout
        let timeout = std::time::Duration::from_secs(10);
        match storage.dialog_lib()?.client().fetch_events(filter, timeout).await {
            Ok(events) => {
                println!("  Received {} key package events", events.len());
                
                // CRITICAL FIX: Convert to vec and sort by timestamp to get the newest key package
                // This ensures we use a key package that Bob has in his current storage
                let mut events_vec: Vec<_> = events.into_iter().collect();
                events_vec.sort_by(|a, b| b.created_at.cmp(&a.created_at));
                
                if let Some(newest_event) = events_vec.first() {
                    println!("  Using newest key package from {}", newest_event.created_at);
                    
                    // Extract key package data from event content
                    match nostr::util::hex::decode(&newest_event.content) {
                        Ok(key_package_bytes) => {
                            println!("  ✓ Found key package for {} (created: {})", 
                                npub, newest_event.created_at);
                            members_with_key_packages.push((*pubkey, key_package_bytes));
                            key_package_event_ids.insert(*pubkey, newest_event.id);
                        }
                        Err(e) => {
                            println!("  ✗ Invalid key package format for {}: {}", npub, e);
                            return Err(CliError::General(format!("Invalid key package for {}", npub)));
                        }
                    }
                } else {
                    println!("  ✗ No key package found for {}", npub);
                    return Err(CliError::General(format!("No key package found for {}. User may need to publish key packages first.", npub)));
                }
            }
            Err(e) => {
                println!("  ✗ Failed to fetch key package for {}: {}", npub, e);
                return Err(CliError::General(format!("Failed to fetch key package for {}: {}", npub, e)));
            }
        }
    }
    
    if members_with_key_packages.is_empty() {
        return Err(CliError::General("No valid key packages found for any members".to_string()));
    }
    
    println!("\nAdding {} members to MLS group...", members_with_key_packages.len());
    
    // Load group state - handle both MLS group ID (16 bytes) and Nostr group ID (32 bytes)
    let group_state = if group_id_bytes.len() == 32 {
        // This is a Nostr group ID, need to find the corresponding MLS group
        match storage.mls_service.load_group_by_nostr_id(&group_id_bytes).await? {
            Some(state) => {
                state
            }
            None => {
                return Err(CliError::General("Group not found by Nostr ID".to_string()));
            }
        }
    } else {
        // This is an MLS group ID
        storage.mls_service.load_group(&group_id_bytes).await?
            .ok_or_else(|| CliError::General("Group not found by MLS ID".to_string()))?
    };
    
    // Add members to the MLS group using dialog_lib
    match storage.mls_service.add_members(&group_state, members_with_key_packages).await {
        Ok(result) => {
            let welcome_messages = result.welcome_messages;
            println!("✓ Successfully added members to group");
            println!("  Welcome messages to send: {}", welcome_messages.len());
            
            // Send welcome messages to new members
            if !welcome_messages.is_empty() {
                println!("\nSending welcome messages...");
                for (recipient_pubkey, welcome_data) in &welcome_messages {
                    use nostr::ToBech32;
                    let recipient_npub = recipient_pubkey.to_bech32()
                        .unwrap_or_else(|_| recipient_pubkey.to_hex());
                    println!("  Sending welcome to {}...", recipient_npub);
                    
                    // Get the key package event ID for this recipient
                    match key_package_event_ids.get(recipient_pubkey) {
                        Some(key_package_event_id) => {
                            // Create both gift-wrapped and non-gift-wrapped welcome messages
                            match create_welcome_messages(&storage.keys, &recipient_pubkey, welcome_data, group_id, key_package_event_id).await {
                        Ok((gift_wrap_event, non_wrapped_event)) => {
                            println!("    DEBUG: Created gift wrap event: {}", gift_wrap_event.id);
                            println!("    DEBUG: Gift wrap pubkey: {}", gift_wrap_event.pubkey);
                            println!("    DEBUG: Created non-wrapped event: {}", non_wrapped_event.id);
                            
                            // Check relay status before sending from CLI
                            let relays = storage.dialog_lib()?.client().relays().await;
                            println!("    DEBUG: CLI sending via DialogLib client - {} relay(s)", relays.len());
                            for (url, info) in &relays {
                                println!("    DEBUG: CLI relay {} status: {:?}", url, info.status());
                            }
                            
                            // Send the gift-wrapped version first
                            match storage.dialog_lib()?.client().send_event(&gift_wrap_event).await {
                                Ok(output) => {
                                    println!("    ✓ Gift-wrapped welcome message sent: {}", output.id());
                                    println!("    DEBUG: CLI send success details: {:?}", output);
                                },
                                Err(e) => {
                                    println!("    ✗ Failed to send gift-wrapped welcome message: {}", e);
                                    println!("    DEBUG: CLI send failed with error: {}", e);
                                },
                            }
                            
                            // Also send the non-gift-wrapped version for compatibility
                            println!("    Sending non-gift-wrapped welcome for compatibility...");
                            match storage.dialog_lib()?.client().send_event(&non_wrapped_event).await {
                                Ok(output) => {
                                    println!("    ✓ Non-gift-wrapped welcome message sent: {}", output.id());
                                },
                                Err(e) => {
                                    println!("    ✗ Failed to send non-gift-wrapped welcome message: {}", e);
                                },
                            }
                        }
                        Err(e) => println!("    ✗ Failed to create welcome messages: {}", e),
                            }
                        }
                        None => {
                            println!("    ✗ Key package event ID not found for recipient");
                        }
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

// Helper function to create both gift-wrapped and non-gift-wrapped welcome messages
async fn create_welcome_messages(
    sender_keys: &nostr::Keys,
    recipient_pubkey: &PublicKey,
    welcome_data: &[u8],
    group_id: &str,
    key_package_event_id: &EventId,
) -> Result<(nostr::Event, nostr::Event), Box<dyn std::error::Error>> {
    use nostr::{EventBuilder, Tag, TagKind, UnsignedEvent, SingleLetterTag};
    
    // Create the rumor (unsigned event) containing the welcome data  
    let rumor = UnsignedEvent::new(
        sender_keys.public_key(),
        nostr::Timestamp::now(),
        Kind::MlsWelcome, // Kind 444 - MLS Welcome message kind
        vec![
            Tag::custom(TagKind::SingleLetter(SingleLetterTag::lowercase(nostr::Alphabet::H)), vec![group_id.to_string()]),
            Tag::custom(TagKind::Custom("type".into()), vec!["welcome".to_string()]),
            // Add the e tag pointing to the key package event ID (required by Whitenoise)
            Tag::event(*key_package_event_id),
            // Add p tag for the recipient
            Tag::public_key(*recipient_pubkey),
        ],
        nostr::util::hex::encode(welcome_data)
    );
    
    // Create non-gift-wrapped version by signing the rumor directly
    let non_wrapped = sender_keys.sign_event(rumor.clone()).await?;
    
    // Gift wrap the rumor for the recipient
    let gift_wrapped = EventBuilder::gift_wrap(sender_keys, recipient_pubkey, rumor, None).await?;
    
    Ok((gift_wrapped, non_wrapped))
}

pub async fn remove_member_from_group(
    _storage: &CliStorage,
    group_id: &str,
    member: &str
) -> Result<(), CliError> {
    let _group_id_bytes = nostr::util::hex::decode(group_id)?;
    
    let member_pubkey = parse_pubkey(member)
        .map_err(|e| CliError::General(format!("Invalid public key format: {}", e)))?;
    
    use nostr::ToBech32;
    let member_npub = member_pubkey.to_bech32()
        .unwrap_or_else(|_| member_pubkey.to_hex());
    println!("Removing member {} from group {}", member_npub, group_id);
    
    // TODO: Implement remove member functionality
    // This would involve:
    // 1. Creating a remove proposal
    // 2. Committing the proposal
    // 3. Notifying the removed member
    
    println!("Remove member not yet implemented");
    Ok(())
}

pub async fn list_pending_invites(storage: &mut CliStorage) -> Result<(), CliError> {
    // Ensure we have an active connection to fetch invites
    storage.ensure_connected().await?;
    
    println!("Fetching pending invites...");
    
    // Use the persistent DialogLib instance from storage
    // This ensures we use the same MLS instance that created the key packages
    
    // Use dialog_lib's list_pending_invites function
    match storage.dialog_lib()?.list_pending_invites().await {
        Ok(result) => {
            if result.invites.is_empty() {
                println!("No pending invites found");
            } else {
                println!("Pending invites ({}):", result.total_count);
                for invite in result.invites {
                    // Try to get the Nostr group ID from metadata if possible
                    let group_id_display = match storage.mls_service.get_group_metadata(&invite.group_id).await {
                        Ok(metadata) => nostr::util::hex::encode(&metadata.nostr_group_id),
                        Err(_) => {
                            // Fall back to MLS group ID if we can't get metadata yet
                            nostr::util::hex::encode(&invite.group_id)
                        }
                    };
                    println!("\n  Group ID: {}", group_id_display);
                    println!("    Group Name: {}", invite.group_name);
                    
                    if let Some(inviter) = invite.inviter {
                        use nostr::ToBech32;
                        let inviter_npub = inviter.to_bech32()
                            .unwrap_or_else(|_| inviter.to_hex());
                        println!("    Inviter: {}", inviter_npub);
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

pub async fn accept_invite(storage: &mut CliStorage, group_id: &str) -> Result<(), CliError> {
    println!("🎯 GROUP: accept_invite called for group: {}", group_id);
    
    // Ensure we have an active connection
    println!("🔌 GROUP: Ensuring relay connection...");
    storage.ensure_connected().await?;
    println!("✅ GROUP: Relay connection established");
    
    println!("Accepting invite for group: {}", group_id);
    
    // Use the persistent DialogLib instance from storage
    // This ensures we use the same MLS instance that created the key packages
    
    // First populate the cache by listing invites
    println!("📝 GROUP: Populating invite cache...");
    storage.dialog_lib()?.list_pending_invites().await?;
    println!("✅ GROUP: Invite cache populated");
    
    // Use dialog_lib's accept_invite function
    println!("🎭 GROUP: Processing accept_invite via DialogLib...");
    match storage.dialog_lib()?.accept_invite(group_id).await {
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
                    use nostr::ToBech32;
                    let npub = pubkey.to_bech32()
                        .unwrap_or_else(|_| pubkey.to_hex());
                    println!("    {} (leaf: {})", npub, leaf_index.u32());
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

pub async fn accept_all_invites(storage: &mut CliStorage) -> Result<(), CliError> {
    // Ensure we have an active connection
    storage.ensure_connected().await?;
    
    println!("Accepting all pending invites...");
    
    // Use the persistent DialogLib instance from storage
    // This ensures we use the same MLS instance that created the key packages
    
    // Get list of pending invites
    let result = match storage.dialog_lib()?.list_pending_invites().await {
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
        
        match storage.dialog_lib()?.accept_invite(&group_id_hex).await {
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

pub async fn get_group_info(storage: &CliStorage, group_id: &str) -> Result<(), CliError> {
    let group_id_bytes = nostr::util::hex::decode(group_id)?;
    
    // Handle both MLS group ID (16 bytes) and Nostr group ID (32 bytes)
    let mls_group_id = if group_id_bytes.len() == 32 {
        // This is a Nostr group ID, need to find the corresponding MLS group
        match storage.mls_service.load_group_by_nostr_id(&group_id_bytes).await? {
            Some(group_state) => group_state.group_id,
            None => return Err(CliError::General("Group not found by Nostr ID".to_string())),
        }
    } else {
        // This is an MLS group ID
        group_id_bytes.clone()
    };
    
    let group_metadata = storage.mls_service.get_group_metadata(&mls_group_id).await?;
    
    // Display the Nostr group ID (32 bytes) from the metadata
    let nostr_group_id = nostr::util::hex::encode(&group_metadata.nostr_group_id);
    println!("Group ID: {}", nostr_group_id);
    println!("Name: {}", group_metadata.name());
    println!("Description: {}", group_metadata.description());
    use nostr::ToBech32;
    let admin_npubs: Vec<String> = group_metadata.admins.iter()
        .map(|pk| pk.to_bech32().unwrap_or_else(|_| pk.to_hex()))
        .collect();
    println!("Admins: {:?}", admin_npubs);
    println!("Relays: {:?}", group_metadata.relays);
    
    Ok(())
}