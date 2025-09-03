use crate::{CliError, CliStorage};
use crate::utils::parse_pubkey;

pub async fn add_contact(
    storage: &CliStorage,
    pubkey: &str,
    name: Option<&str>
) -> Result<(), CliError> {
    println!("Adding contact: {}", pubkey);
    
    // Validate pubkey format (supports both hex and npub)
    let pk = parse_pubkey(pubkey)
        .map_err(|e| CliError::General(format!("Invalid public key format: {}", e)))?;
    
    // Add contact using dialog_lib
    storage.dialog_lib()?.add_contact(&pk.to_hex()).await
        .map_err(|e| CliError::General(format!("Failed to add contact: {}", e)))?;
    
    if let Some(name) = name {
        println!("  Name: {}", name);
    }
    
    println!("Contact added successfully");
    Ok(())
}

pub async fn list_contacts(
    storage: &CliStorage,
    with_profiles: bool
) -> Result<(), CliError> {
    println!("Listing contacts...");
    
    // Get contacts from dialog_lib
    let contacts = storage.dialog_lib()?.get_contacts().await
        .map_err(|e| CliError::General(format!("Failed to get contacts: {}", e)))?;
    
    if contacts.is_empty() {
        println!("No contacts found.");
        return Ok(());
    }
    
    println!("\n--- Contacts ({}) ---", contacts.len());
    
    for contact in contacts {
        use nostr::ToBech32;
        let npub = contact.pubkey.to_bech32()
            .unwrap_or_else(|_| contact.pubkey.to_hex());
        println!("\nPublic key: {}", npub);
        
        if let Some(name) = &contact.name {
            println!("  Name: {}", name);
        }
        
        if with_profiles {
            if let Some(profile) = &contact.profile {
                if let Some(display_name) = &profile.display_name {
                    println!("  Display Name: {}", display_name);
                }
                if let Some(username) = &profile.name {
                    println!("  Username: {}", username);
                }
                if let Some(about) = &profile.about {
                    println!("  About: {}", about);
                }
            }
        }
    }
    
    Ok(())
}

pub async fn remove_contact(
    _storage: &CliStorage,
    pubkey: &str
) -> Result<(), CliError> {
    println!("Removing contact: {}", pubkey);
    
    // Validate pubkey format (supports both hex and npub)
    let _pk = parse_pubkey(pubkey)
        .map_err(|e| CliError::General(format!("Invalid public key format: {}", e)))?;
    
    // TODO: Implement contact removal
    // This would involve:
    // 1. Finding the contact in database
    // 2. Removing from storage
    // 3. Confirming removal
    
    println!("Contact removal not yet implemented");
    Ok(())
}

pub async fn sync_contacts(_storage: &CliStorage) -> Result<(), CliError> {
    println!("Syncing contacts (fetching latest profiles)...");
    
    // TODO: Implement contact sync
    // This would involve:
    // 1. Getting list of all contacts
    // 2. Fetching latest profiles for each
    // 3. Updating stored profile data
    // 4. Reporting sync results
    
    println!("Contact sync not yet implemented");
    Ok(())
}