use crate::{CliError, CliStorage};
use dialog_mls::NostrGroupConfigData;
use nostr::PublicKey;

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
        let group_id = result.group_state.group_id;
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

pub async fn leave_group(storage: &CliStorage, group_id: &str) -> Result<(), CliError> {
    let group_id_bytes = nostr::util::hex::decode(group_id)?;
    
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
    
    // Note: To actually add members, we need their key packages
    // This would require fetching key packages from relays for each member
    // For now, we show what the process would be:
    
    println!("Note: To complete member addition, we need to:");
    println!("1. Fetch key packages for each member from relays");
    println!("2. Call storage.mls_service.add_members() with (pubkey, key_package) pairs");
    println!("3. Send welcome messages to new members");
    println!();
    println!("Key package fetching from relays is not yet implemented in CLI.");
    println!("This would require connecting to relays and querying for kind 104 events.");
    
    Ok(())
}

pub async fn remove_member_from_group(
    storage: &CliStorage,
    group_id: &str,
    member: &str
) -> Result<(), CliError> {
    let group_id_bytes = nostr::util::hex::decode(group_id)?;
    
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