#[cfg(test)]
mod tests {
    use dialog_lib::DialogLib;
    use nostr::{Keys, SecretKey};
    use tempfile::TempDir;
    
    #[tokio::test]
    async fn test_contact_persistence() {
        // Create test keys
        let alice_sk = SecretKey::from_hex("0000000000000000000000000000000000000000000000000000000000000001").unwrap();
        let alice_keys = Keys::new(alice_sk);
        
        let bob_sk = SecretKey::from_hex("0000000000000000000000000000000000000000000000000000000000000002").unwrap();
        let _bob_keys = Keys::new(bob_sk);
        
        // Use Bob's public key as a contact
        let bob_pubkey_hex = "c6047f9441ed7d6d3045406e95c07cd85c778e4b8cef3ca7abac09b95c709ee5";
        
        // Create temporary directory for persistent storage
        let temp_dir = TempDir::new().unwrap();
        let storage_path = temp_dir.path().join("test_storage");
        
        // Create a DialogLib instance with Alice's keys and persistent storage
        println!("Creating DialogLib instance with Alice's keys...");
        let dialog = DialogLib::new_with_storage(
            alice_keys.clone(), 
            "ws://localhost:4736", 
            &storage_path
        ).await.unwrap();
        
        // Check initial contacts (should be empty)
        let initial_contacts = dialog.get_contacts().await.unwrap();
        assert_eq!(initial_contacts.len(), 0);
        println!("Initial contacts: {}", initial_contacts.len());
        
        // Add Bob as a contact
        println!("Adding Bob as contact: {}", bob_pubkey_hex);
        dialog.add_contact(bob_pubkey_hex).await.unwrap();
        
        // Check contacts after adding
        let contacts_after_add = dialog.get_contacts().await.unwrap();
        assert_eq!(contacts_after_add.len(), 1);
        println!("Contacts after add: {}", contacts_after_add.len());
        
        // Create a new DialogLib instance with the same keys and storage path to test persistence
        println!("Creating new DialogLib instance to test persistence...");
        let dialog2 = DialogLib::new_with_storage(
            alice_keys, 
            "ws://localhost:4736", 
            &storage_path
        ).await.unwrap();
        
        // Check if contacts were persisted
        let persisted_contacts = dialog2.get_contacts().await.unwrap();
        assert_eq!(persisted_contacts.len(), 1);
        println!("Persisted contacts: {}", persisted_contacts.len());
        
        // Verify the contact data
        let contact = &persisted_contacts[0];
        assert_eq!(contact.pubkey.to_hex(), bob_pubkey_hex);
        
        println!("SUCCESS: Contact persistence is working!");
        println!("  - Contact: {}", contact.pubkey.to_hex());
    }
}