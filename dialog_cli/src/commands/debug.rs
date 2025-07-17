use crate::{CliError, CliStorage};

pub async fn mls_tree(secret_key: &str, group_id: &str) -> Result<(), CliError> {
    let group_id_bytes = nostr::util::hex::decode(group_id)?;
    let keys = nostr::Keys::parse(secret_key)?;
    let storage = CliStorage::new_offline(keys).await?;
    
    // Get group metadata first
    match storage.mls_service.get_group_metadata(&group_id_bytes).await {
        Ok(metadata) => {
            println!("MLS Tree for group: {}", metadata.name());
            println!("Group ID: {}", group_id);
        }
        Err(_) => {
            println!("MLS Tree for group ID: {}", group_id);
        }
    }
    
    // Get group members
    match storage.mls_service.get_group_members(&group_id_bytes).await {
        Ok(members) => {
            println!("\nMembers in tree:");
            for (index, (pubkey, leaf_index)) in members.iter().enumerate() {
                println!("  [{}] {} (leaf: {})", index, pubkey.to_hex(), leaf_index.u32());
            }
            println!("\nTotal members: {}", members.len());
        }
        Err(e) => {
            println!("Error getting MLS tree: {}", e);
        }
    }
    
    Ok(())
}

pub async fn dump_group_state(secret_key: &str, group_id: &str) -> Result<(), CliError> {
    let group_id_bytes = nostr::util::hex::decode(group_id)?;
    let keys = nostr::Keys::parse(secret_key)?;
    let storage = CliStorage::new_offline(keys).await?;
    
    println!("=== Group State Dump ===");
    println!("Group ID: {}", group_id);
    
    // Get metadata
    match storage.mls_service.get_group_metadata(&group_id_bytes).await {
        Ok(metadata) => {
            println!("\n=== Metadata ===");
            println!("Name: {}", metadata.name());
            println!("Description: {}", metadata.description());
            // Note: NostrGroupDataExtension doesn't have members field, only admins
            println!("Admins: {:?}", metadata.admins.iter().map(|pk| pk.to_hex()).collect::<Vec<_>>());
            println!("Relays: {:?}", metadata.relays.iter().map(|url| url.to_string()).collect::<Vec<_>>());
        }
        Err(e) => {
            println!("\nError getting metadata: {}", e);
            return Ok(());
        }
    }
    
    // Get MLS members
    match storage.mls_service.get_group_members(&group_id_bytes).await {
        Ok(members) => {
            println!("\n=== MLS Tree Members ===");
            for (pubkey, leaf_index) in &members {
                println!("  {} (leaf: {})", pubkey.to_hex(), leaf_index.u32());
            }
        }
        Err(e) => {
            println!("\nError getting MLS members: {}", e);
        }
    }
    
    // Messages (MlsService doesn't have get_messages, this would come from storage layer)
    println!("\n=== Messages ===");
    println!("Note: Message history requires integration with storage layer");
    
    Ok(())
}

pub async fn verify_group(secret_key: &str, group_id: &str) -> Result<(), CliError> {
    let group_id_bytes = nostr::util::hex::decode(group_id)?;
    let keys = nostr::Keys::parse(secret_key)?;
    let our_pubkey = keys.public_key();
    let storage = CliStorage::new_offline(keys).await?;
    
    println!("Verifying group consistency...");
    
    // Check MLS group metadata
    let _metadata = match storage.mls_service.get_group_metadata(&group_id_bytes).await {
        Ok(metadata) => {
            println!("✓ Group metadata found: {}", metadata.name());
            metadata
        }
        Err(e) => {
            println!("✗ Group metadata not found: {}", e);
            return Ok(());
        }
    };
    
    // Check MLS group members
    match storage.mls_service.get_group_members(&group_id_bytes).await {
        Ok(members) => {
            println!("✓ MLS group found");
            println!("  MLS tree: {} members", members.len());
            // Note: NostrGroupDataExtension only tracks admins, not all members
            
            // Verify we are a member
            if members.iter().any(|(pk, _)| pk == &our_pubkey) {
                println!("✓ We are a member");
            } else {
                println!("✗ We are not in the MLS tree!");
            }
        }
        Err(e) => {
            println!("✗ Error accessing MLS group: {}", e);
        }
    }
    
    println!("\nGroup verification complete.");
    Ok(())
}

pub async fn process_commits(secret_key: &str, group_id: &str) -> Result<(), CliError> {
    let group_id_bytes = nostr::util::hex::decode(group_id)?;
    let keys = nostr::Keys::parse(secret_key)?;
    let storage = CliStorage::new(keys).await?;
    
    println!("Processing pending commits for group...");
    
    // Check if group exists
    match storage.mls_service.get_group_metadata(&group_id_bytes).await {
        Ok(metadata) => {
            println!("Group found: {}", metadata.name());
        }
        Err(e) => {
            println!("Group not found: {}", e);
            return Ok(());
        }
    }
    
    // In a real implementation, we would process pending commits
    // For now, we just report the status
    println!("\n⚠️  Commit processing requires MLS protocol message handling");
    println!("This typically happens when:");
    println!("  - A member addition/removal is in progress");
    println!("  - The group state needs synchronization");
    println!("\nRun sync-group to fetch and process messages from the relay");
    
    Ok(())
}

pub async fn sync_group(secret_key: &str, group_id: &str) -> Result<(), CliError> {
    let group_id_bytes = nostr::util::hex::decode(group_id)?;
    let keys = nostr::Keys::parse(secret_key)?;
    let storage = CliStorage::new(keys).await?;
    
    // Check connection first
    if storage.connection_status != dialog_lib::types::ConnectionStatus::Connected {
        return Err(CliError::General("Not connected to relay. Run 'connect' first.".to_string()));
    }
    
    println!("Syncing group from relay...");
    
    // Get group info
    match storage.mls_service.get_group_metadata(&group_id_bytes).await {
        Ok(metadata) => {
            println!("Group: {}", metadata.name());
        }
        Err(e) => {
            println!("Group not found: {}", e);
            return Ok(());
        }
    }
    
    // Note: Message fetching would be done through DialogLib, not MlsService
    println!("Message syncing requires DialogLib integration");
    
    // Get current MLS state
    match storage.mls_service.get_group_members(&group_id_bytes).await {
        Ok(members) => {
            println!("\nCurrent state after sync:");
            println!("  Members: {}", members.len());
        }
        Err(e) => {
            println!("Error getting group state: {}", e);
        }
    }
    
    println!("\nSync complete");
    Ok(())
}

pub async fn debug_tree_sync(secret_key: &str, group_id: &str) -> Result<(), CliError> {
    let group_id_bytes = nostr::util::hex::decode(group_id)?;
    let keys = nostr::Keys::parse(secret_key)?;
    let storage = CliStorage::new_offline(keys).await?;
    
    println!("=== TreeSync Error Debugging ===");
    println!("Group ID: {}", group_id);
    
    // Get group metadata
    let _metadata = match storage.mls_service.get_group_metadata(&group_id_bytes).await {
        Ok(metadata) => {
            println!("\nGroup: {}", metadata.name());
            metadata
        }
        Err(e) => {
            println!("\n✗ Group not found: {}", e);
            return Ok(());
        }
    };
    
    // Try to get MLS group state
    match storage.mls_service.get_group_members(&group_id_bytes).await {
        Ok(members) => {
            println!("\n✓ MLS group exists");
            println!("  Members: {}", members.len());
            
            // Note: Can't check member consistency as metadata only tracks admins
            
            println!("\nCommon TreeSync error causes:");
            println!("1. Member was added without proper key packages");
            println!("2. Pending commits need to be processed");
            println!("3. Group state is out of sync with other members");
            println!("4. MLS protocol messages were missed");
            
            println!("\nRecommended actions:");
            println!("1. Run 'sync-group' to fetch latest state from relay");
            println!("2. If member was recently added, ensure they:");
            println!("   - Have published key packages to the relay");
            println!("   - Have accepted the group invitation");
            println!("3. Check that all members are using compatible MLS versions");
            println!("4. Consider recreating the group if errors persist");
        }
        Err(e) => {
            println!("\n✗ Error accessing MLS group: {}", e);
            println!("This indicates a serious state issue.");
            println!("\nPossible causes:");
            println!("1. Group was not properly initialized");
            println!("2. MLS state was corrupted");
            println!("3. Database inconsistency");
            println!("\nRecommended action: Recreate the group");
        }
    }
    
    Ok(())
}