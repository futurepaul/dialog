use crate::{CliError, CliStorage};
use dialog_lib::types::{ConnectionStatus, Message};
use nostr::EventId;

pub async fn send_message(
    storage: &CliStorage,
    group_id_hex: &str,
    message: &str
) -> Result<EventId, CliError> {
    let group_id = nostr::util::hex::decode(group_id_hex)?;
    
    // Handle both MLS group ID (16 bytes) and Nostr group ID (32 bytes)
    let mls_group_id = if group_id.len() == 32 {
        // This is a Nostr group ID, need to find the corresponding MLS group
        match storage.mls_service.load_group_by_nostr_id(&group_id).await? {
            Some(group_state) => group_state.group_id,
            None => return Err(CliError::General("Group not found by Nostr ID".to_string())),
        }
    } else {
        // This is an MLS group ID
        group_id.clone()
    };
    
    // Use DialogLib to send the message, which will handle relay publishing
    storage.dialog_lib()?.send_message(&mls_group_id, message).await?;
    
    // For now, we don't return the event ID since DialogLib doesn't return it
    // This is a temporary workaround - ideally DialogLib should return the event ID
    println!("Message sent successfully");
    
    // Return a dummy event ID for now (this should be fixed properly)
    Ok(EventId::from_slice(&[0; 32]).unwrap())
}

pub async fn fetch_all_messages(
    storage: &CliStorage,
    group_id: &str,
    limit: usize,
    since: Option<i64>
) -> Result<(), CliError> {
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
    
    println!("Fetching messages for group: {}", group_id);
    
    // Use the persistent DialogLib instance from storage
    // This ensures we use the same MLS instance that created the key packages
    
    match storage.dialog_lib()?.fetch_all_messages(&mls_group_id).await {
        Ok(result) => {
            if result.messages.is_empty() {
                println!("No messages found in this group");
            } else {
                println!("Messages ({}):", result.messages.len());
                
                let mut messages = result.messages;
                
                // Filter by timestamp if specified
                if let Some(since_timestamp) = since {
                    messages.retain(|msg| msg.timestamp >= since_timestamp);
                }
                
                // Limit the number of messages
                messages.truncate(limit);
                
                // Sort by timestamp (oldest first)
                messages.sort_by_key(|msg| msg.timestamp);
                
                for (i, message) in messages.iter().enumerate() {
                    println!("\n--- Message {} ---", i + 1);
                    use nostr::ToBech32;
                    let sender_npub = message.sender.to_bech32()
                        .unwrap_or_else(|_| message.sender.to_hex());
                    println!("From: {}", sender_npub);
                    println!("Content: {}", message.content);
                    
                    // Format timestamp
                    let timestamp = std::time::UNIX_EPOCH + std::time::Duration::from_secs(message.timestamp as u64);
                    if let Ok(datetime) = timestamp.elapsed() {
                        println!("Sent: {} ago", format_duration(datetime));
                    } else {
                        println!("Timestamp: {}", message.timestamp);
                    }
                    
                    if let Some(id) = &message.id {
                        println!("Event ID: {}", id);
                    }
                }
                
                if result.has_more {
                    println!("\n(There are more messages available)");
                }
            }
        }
        Err(e) => {
            return Err(CliError::General(format!("Failed to fetch messages: {}", e)));
        }
    }
    
    Ok(())
}

pub async fn fetch_all_messages_with_result(
    storage: &CliStorage,
    group_id: &str,
    limit: usize,
    since: Option<i64>
) -> Result<Vec<Message>, CliError> {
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
    
    // Use the persistent DialogLib instance from storage
    // This ensures we use the same MLS instance that created the key packages
    
    match storage.dialog_lib()?.fetch_all_messages(&mls_group_id).await {
        Ok(result) => {
            let mut messages = result.messages;
            
            // Filter by timestamp if specified
            if let Some(since_timestamp) = since {
                messages.retain(|msg| msg.timestamp >= since_timestamp);
            }
            
            // Limit the number of messages
            messages.truncate(limit);
            
            // Sort by timestamp (oldest first)
            messages.sort_by_key(|msg| msg.timestamp);
            
            Ok(messages)
        }
        Err(e) => {
            Err(CliError::General(format!("Failed to fetch messages: {}", e)))
        }
    }
}

pub async fn watch_group(
    storage: &CliStorage,
    group_id: &str
) -> Result<(), CliError> {
    // Check if we're connected to any relays
    if storage.connection_status != ConnectionStatus::Connected {
        return Err(CliError::General("Not connected to any relays. Use 'dialog_cli --sk env connect' first".to_string()));
    }
    
    let group_id_bytes = nostr::util::hex::decode(group_id)?;
    
    println!("👁️  Watching for new messages in group: {}", group_id);
    println!("Press Ctrl+C to stop watching");
    
    // Get group metadata for display
    if let Ok(metadata) = storage.mls_service.get_group_metadata(&group_id_bytes).await {
        println!("Group: {} ({})", metadata.name(), metadata.description());
    }
    
    // TODO: Implement real-time message watching
    // For now, we'll implement a polling approach
    
    let mut last_message_count = 0;
    
    // Create interval for polling
    let mut interval = tokio::time::interval(tokio::time::Duration::from_secs(5));
    
    loop {
        tokio::select! {
            _ = interval.tick() => {
                // Use the persistent DialogLib instance from storage
                // This ensures we use the same MLS instance that created the key packages
                
                match storage.dialog_lib()?.fetch_all_messages(&group_id_bytes).await {
                    Ok(result) => {
                        if result.messages.len() > last_message_count {
                            // New messages found
                            let new_messages = &result.messages[last_message_count..];
                            
                            for message in new_messages {
                                use nostr::ToBech32;
                                let sender_npub = message.sender.to_bech32()
                                    .unwrap_or_else(|_| message.sender.to_hex());
                                println!("\n🔔 New message from {}", sender_npub);
                                println!("   {}", message.content);
                                
                                // Format timestamp
                                let timestamp = std::time::UNIX_EPOCH + std::time::Duration::from_secs(message.timestamp as u64);
                                if let Ok(datetime) = timestamp.elapsed() {
                                    println!("   {} ago", format_duration(datetime));
                                }
                            }
                            
                            last_message_count = result.messages.len();
                        }
                    }
                    Err(e) => {
                        eprintln!("Error fetching messages: {}", e);
                        // Continue watching despite errors
                    }
                }
            }
            _ = tokio::signal::ctrl_c() => {
                println!("\n👋 Stopped watching group");
                break;
            }
        }
    }
    
    Ok(())
}

pub async fn watch_all_groups(storage: &CliStorage) -> Result<(), CliError> {
    // Check if we're connected to any relays
    if storage.connection_status != ConnectionStatus::Connected {
        return Err(CliError::General("Not connected to any relays. Use 'dialog_cli --sk env connect' first".to_string()));
    }
    
    println!("👁️  Watching for new messages in all groups");
    println!("Press Ctrl+C to stop watching");
    
    // Get list of groups
    let groups = storage.mls_service.list_groups().await?;
    
    if groups.is_empty() {
        println!("No groups to watch");
        return Ok(());
    }
    
    println!("Watching {} groups:", groups.len());
    for group_state in &groups {
        let group_id_hex = nostr::util::hex::encode(&group_state.group_id);
        if let Ok(metadata) = storage.mls_service.get_group_metadata(&group_state.group_id).await {
            println!("  {} - {}", group_id_hex, metadata.name());
        } else {
            println!("  {}", group_id_hex);
        }
    }
    
    // TODO: Implement real-time watching for all groups
    // For now, we'll implement a polling approach for all groups
    
    let mut last_message_counts = std::collections::HashMap::new();
    
    // Create interval for polling
    let mut interval = tokio::time::interval(tokio::time::Duration::from_secs(5));
    
    loop {
        tokio::select! {
            _ = interval.tick() => {
                for group_state in &groups {
                    let group_id_hex = nostr::util::hex::encode(&group_state.group_id);
                    
                    // Use the persistent DialogLib instance from storage
                    // This ensures we use the same MLS instance that created the key packages
                    
                    match storage.dialog_lib()?.fetch_all_messages(&group_state.group_id).await {
                        Ok(result) => {
                            let last_count = last_message_counts.get(&group_id_hex).copied().unwrap_or(0);
                            
                            if result.messages.len() > last_count {
                                // New messages found
                                let new_messages = &result.messages[last_count..];
                                
                                // Get group name for display
                                let group_name = storage.mls_service.get_group_metadata(&group_state.group_id).await
                                    .map(|m| m.name().to_string())
                                    .unwrap_or_else(|_| group_id_hex.clone());
                                
                                for message in new_messages {
                                    use nostr::ToBech32;
                                    let sender_npub = message.sender.to_bech32()
                                        .unwrap_or_else(|_| message.sender.to_hex());
                                    println!("\n🔔 [{group_name}] New message from {}", sender_npub);
                                    println!("   {}", message.content);
                                    
                                    // Format timestamp
                                    let timestamp = std::time::UNIX_EPOCH + std::time::Duration::from_secs(message.timestamp as u64);
                                    if let Ok(datetime) = timestamp.elapsed() {
                                        println!("   {} ago", format_duration(datetime));
                                    }
                                }
                                
                                last_message_counts.insert(group_id_hex, result.messages.len());
                            }
                        }
                        Err(e) => {
                            eprintln!("Error fetching messages for group {}: {}", group_id_hex, e);
                            // Continue watching despite errors
                        }
                    }
                }
            }
            _ = tokio::signal::ctrl_c() => {
                println!("\n👋 Stopped watching all groups");
                break;
            }
        }
    }
    
    Ok(())
}

// Helper function to format duration in a human-readable way
fn format_duration(duration: std::time::Duration) -> String {
    let total_seconds = duration.as_secs();
    
    if total_seconds < 60 {
        format!("{}s", total_seconds)
    } else if total_seconds < 3600 {
        format!("{}m {}s", total_seconds / 60, total_seconds % 60)
    } else if total_seconds < 86400 {
        let hours = total_seconds / 3600;
        let minutes = (total_seconds % 3600) / 60;
        format!("{}h {}m", hours, minutes)
    } else {
        let days = total_seconds / 86400;
        let hours = (total_seconds % 86400) / 3600;
        format!("{}d {}h", days, hours)
    }
}