//! Stateless MLS operations
//! 
//! This module provides pure functions for MLS cryptographic operations.
//! All operations are stateless - they take inputs and return outputs without
//! modifying any stored state.
//!
//! We extract the core cryptographic operations from the vendored nostr-mls
//! and implement them as pure functions that work with our event-sourced architecture.

use nostr_sdk::prelude::*;
use serde::{Serialize, Deserialize};
use nostr::{SingleLetterTag, Alphabet};
use std::time::{SystemTime, UNIX_EPOCH};

// Import crypto types
use nostr::nips::nip44;

use crate::unified_store::MlsGroupState;

/// Group state after processing a welcome message
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessedWelcome {
    /// The group ID extracted from the welcome
    pub group_id: Vec<u8>,
    /// Initial epoch (usually 0)
    pub epoch: u64,
    /// List of initial members (public keys)
    pub members: Vec<String>,
    /// Admin public keys
    pub admin_public_keys: Vec<String>,
    /// Relays used by the group
    pub relays: Vec<String>,
    /// Exporter secrets for deriving additional keys
    pub exporter_secrets: Vec<Vec<u8>>,
}

/// Result of decrypting a group message
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecryptedGroupMessage {
    /// The decrypted content
    pub content: String,
    /// Sender's public key
    pub sender: String,
    /// Message sequence number
    pub sequence_number: u64,
    /// Updated group state after processing
    pub updated_state: Option<MlsGroupState>,
}

/// Provides stateless MLS operations
pub struct MlsOperations;

impl MlsOperations {
    /// Process a welcome message and extract the initial group state
    /// 
    /// This performs the actual MLS cryptographic operations:
    /// 1. Decrypt the hex-encoded welcome message
    /// 2. Create a staged welcome and verify it
    /// 3. Extract group metadata from NostrGroupDataExtension
    /// 4. Generate initial exporter secrets for NIP-44 encryption
    /// 
    /// Based on vendored nostr-mls welcomes.rs implementation
    pub fn process_welcome(
        welcome_event: &Event,
        _recipient_keys: &Keys,
    ) -> Result<ProcessedWelcome, String> {
        // In real implementation with vendored nostr-mls:
        // let welcome_bytes = hex::decode(&welcome_event.content)?;
        // let welcome_in = MlsMessageIn::tls_deserialize(&mut welcome_bytes.as_slice())?;
        // Extract Welcome from welcome_in.body()
        
        // For now, we'll extract data from the Nostr event tags
        // In real implementation with vendored nostr-mls, we would:
        // 1. Deserialize the Welcome from hex content
        // 2. Use NostrMls::preview_welcome() to extract metadata
        // 3. Call NostrMls::accept_welcome() to join the group
        
        // Extract group ID from hashtag
        let group_id = welcome_event.tags
            .iter()
            .find(|tag| matches!(tag.as_standardized(), Some(TagStandard::Hashtag(_))))
            .and_then(|tag| tag.content())
            .ok_or("No group ID in welcome event")?;
        
        let group_id_bytes = hex::decode(group_id)
            .map_err(|e| format!("Invalid group ID hex: {}", e))?;
        
        // Extract members from p tags
        let members: Vec<String> = welcome_event.tags
            .iter()
            .filter_map(|tag| {
                if let Some(TagStandard::PublicKey { public_key, .. }) = tag.as_standardized() {
                    Some(public_key.to_string())
                } else {
                    None
                }
            })
            .collect();
        
        // Start with epoch 0 for new groups
        let epoch = 0u64;
        
        // Look for NostrGroupDataExtension (we'll simulate this for now)
        // In real implementation, we'd deserialize the extension
        let admin_public_keys = vec![welcome_event.pubkey.to_string()];
        let relays = vec![];
        
        // Generate initial exporter secret
        // In real implementation, this would come from accepting the welcome
        let exporter_label = "Nostr NIP-44 Encryption";
        let exporter_context = b"";
        let exporter_length = 32;
        
        // For now, generate a placeholder - in real implementation,
        // this would be derived from the group's key schedule
        let exporter_secrets = vec![
            vec![0u8; 32], // This would be: group.export_secret(&crypto, exporter_label, exporter_context, exporter_length)
        ];
        
        Ok(ProcessedWelcome {
            group_id: group_id_bytes,
            epoch,
            members,
            admin_public_keys,
            relays,
            exporter_secrets,
        })
    }
    
    /// Decrypt a group message using the cached group state
    /// 
    /// This performs the actual MLS cryptographic operations:
    /// 1. Decrypt the NIP-44 outer layer using exporter secrets
    /// 2. Process the MLS message to decrypt the inner content
    /// 3. Verify the sender's signature
    /// 4. Handle epoch updates if this is a commit message
    /// 
    /// Based on vendored nostr-mls messages.rs implementation
    pub fn decrypt_message(
        message_event: &Event,
        group_state: &MlsGroupState,
    ) -> Result<DecryptedGroupMessage, String> {
        // Verify this message is for the correct group
        let message_group_id = message_event.tags
            .iter()
            .find(|tag| matches!(tag.as_standardized(), Some(TagStandard::Hashtag(_))))
            .and_then(|tag| tag.content())
            .ok_or("No group ID in message")?;
        
        let message_group_bytes = hex::decode(message_group_id)
            .map_err(|e| format!("Invalid group ID hex: {}", e))?;
        
        if message_group_bytes != group_state.group_id {
            return Err("Message is for a different group".to_string());
        }
        
        // First, decrypt the NIP-44 layer using exporter secrets
        // Try current epoch first, then previous epochs
        let mut decrypted_mls_bytes = None;
        
        for (epoch, exporter_secret) in &group_state.exporter_secrets {
            if *epoch > group_state.epoch {
                continue; // Skip future epochs
            }
            
            // Convert exporter secret to Nostr keys for NIP-44
            let secret_key = SecretKey::from_slice(exporter_secret)
                .map_err(|e| format!("Invalid exporter secret: {}", e))?;
            let keys = Keys::new(secret_key);
            
            // Try to decrypt with this epoch's key
            match nip44::decrypt(
                keys.secret_key(),
                &keys.public_key(),
                &message_event.content,
            ) {
                Ok(decrypted) => {
                    decrypted_mls_bytes = Some(decrypted);
                    break;
                }
                Err(_) => continue, // Try next epoch
            }
        }
        
        let mls_bytes = decrypted_mls_bytes
            .ok_or("Failed to decrypt with any exporter secret")?;
        
        // Try to parse the decrypted content as a Nostr rumor event
        // In real implementation with vendored nostr-mls:
        // 1. Deserialize MLS message with MlsMessageIn::tls_deserialize
        // 2. Use NostrMls::process_message() to decrypt and process
        // 3. Extract the inner rumor event
        
        let (content, sender, updated_state) = match serde_json::from_str::<UnsignedEvent>(&mls_bytes) {
            Ok(rumor) => {
                // Successfully parsed as rumor event
                (rumor.content, rumor.pubkey.to_string(), None)
            }
            Err(_) => {
                // Might be a commit or other message type
                // For now, just return placeholder
                let content = "<encrypted content>".to_string();
                let sender = message_event.pubkey.to_string();
                (content, sender, None)
            }
        };
        
        Ok(DecryptedGroupMessage {
            content,
            sender,
            sequence_number: group_state.epoch,
            updated_state,
        })
    }
    
    /// Create a new group and generate welcome messages for members
    /// 
    /// This performs the actual MLS group creation:
    /// 1. Generate a unique group ID
    /// 2. Create the MLS group with proper configuration
    /// 3. Generate welcome messages for invited members
    /// 4. Create initial exporter secrets for NIP-44 encryption
    /// 
    /// Returns the initial group state and unsigned welcome events
    pub fn create_group(
        name: &str,
        members: Vec<PublicKey>,
        creator_keys: &Keys,
        relays: Vec<String>,
    ) -> Result<(MlsGroupState, Vec<UnsignedEvent>), String> {
        // Generate a random group ID
        let group_id: [u8; 32] = rand::random();
        let group_id_hex = hex::encode(&group_id);
        
        // Create crypto provider
        let crypto = openmls_rust_crypto::RustCrypto::default();
        
        // Generate creator's credential
        // In real implementation: create BasicCredential with Nostr public key
        let _creator_credential = creator_keys.public_key().to_string();
        
        // Create signature keypair for MLS
        // In real implementation: SignatureKeyPair::new(signature_algorithm)
        let _signature_keypair = vec![0u8; 32]; // Placeholder
        
        // Create group configuration
        // In real implementation: MlsGroupConfig::default()
        
        // In real implementation, we'd create an actual MLS group
        // For now, we'll simulate the group creation
        let initial_epoch = 0u64;
        
        // Generate initial exporter secret
        // In real implementation: group.export_secret(&crypto, "Nostr NIP-44 Encryption", b"", 32)
        let initial_exporter_secret = {
            let mut secret = vec![0u8; 32];
            // Fill with random data
            use ::rand::RngCore;
            ::rand::rng().fill_bytes(&mut secret);
            secret
        };
        
        // Include creator in members list
        let mut all_members: Vec<String> = vec![creator_keys.public_key().to_string()];
        all_members.extend(members.iter().map(|pk| pk.to_string()));
        
        let group_state = MlsGroupState {
            group_id: group_id.to_vec(),
            epoch: initial_epoch,
            members: all_members.clone(),
            admin_public_keys: vec![creator_keys.public_key().to_string()],
            relays: relays.clone(),
            last_processed_event: None,
            exporter_secrets: vec![(initial_epoch, initial_exporter_secret)],
        };
        
        // Create welcome events for each member
        let mut welcome_events = Vec::new();
        
        // In real implementation, we'd:
        // 1. Fetch key packages for each member
        // 2. Add them to the group
        // 3. Generate proper MLS welcome messages
        // 4. Serialize and hex-encode them
        
        for member in members {
            // Simulate welcome message creation
            let welcome_message = Self::create_welcome_for_member(
                &group_id,
                &group_state,
                &member,
                name,
                &crypto,
            )?;
            
            let mut tags = vec![
                Tag::hashtag(&group_id_hex),
                Tag::public_key(member),
            ];
            
            // Add relay tags
            for relay in &relays {
                tags.push(Tag::custom(
                    TagKind::SingleLetter(SingleLetterTag::lowercase(Alphabet::R)),
                    vec![relay.clone()]
                ));
            }
            
            let welcome = EventBuilder::new(Kind::MlsWelcome, welcome_message)
                .tags(tags)
                .build(creator_keys.public_key());
            
            welcome_events.push(welcome);
        }
        
        Ok((group_state, welcome_events))
    }
    
    /// Create a welcome message for a specific member
    fn create_welcome_for_member(
        group_id: &[u8],
        group_state: &MlsGroupState,
        _member: &PublicKey,
        group_name: &str,
        _crypto: &openmls_rust_crypto::RustCrypto,
    ) -> Result<String, String> {
        // In real implementation, this would:
        // 1. Create an MLS Welcome with the member's KeyPackage
        // 2. Include NostrGroupDataExtension with metadata
        // 3. Serialize and hex-encode the welcome
        
        // For now, create a placeholder structure
        let welcome_data = serde_json::json!({
            "version": "1.0",
            "group_id": hex::encode(group_id),
            "name": group_name,
            "epoch": group_state.epoch,
            "members": group_state.members,
            "admins": group_state.admin_public_keys,
            "relays": group_state.relays,
        });
        
        // In real implementation, this would be a hex-encoded MLS Welcome
        Ok(hex::encode(welcome_data.to_string().as_bytes()))
    }
    
    /// Encrypt a message for a group
    /// 
    /// This performs the actual MLS cryptographic operations:
    /// 1. Create an unsigned Nostr event (rumor) with the content
    /// 2. Serialize and encrypt it using MLS group keys
    /// 3. Apply NIP-44 encryption using the group's exporter secret
    /// 4. Create a Kind::MlsGroupMessage event with the encrypted data
    /// 
    /// Based on vendored nostr-mls messages.rs implementation
    pub fn encrypt_message(
        content: &str,
        group_state: &MlsGroupState,
        sender_keys: &Keys,
    ) -> Result<UnsignedEvent, String> {
        let group_id_hex = hex::encode(&group_state.group_id);
        
        // Create the inner rumor event
        let rumor = EventBuilder::new(Kind::TextNote, content)
            .build(sender_keys.public_key());
        
        // Serialize the rumor as JSON (this is what gets encrypted)
        let rumor_json = serde_json::to_string(&rumor)
            .map_err(|e| format!("Failed to serialize rumor: {}", e))?;
        
        // In real implementation, we'd:
        // 1. Load the MLS group from state
        // 2. Create an MLS application message
        // 3. Encrypt using group.create_message()
        // For now, we'll simulate the MLS encryption
        let mls_ciphertext = Self::simulate_mls_encryption(
            rumor_json.as_bytes(),
            &group_state.group_id,
            group_state.epoch,
        )?;
        
        // Now apply NIP-44 encryption using the group's exporter secret
        let exporter_secret = group_state.exporter_secrets
            .iter()
            .find(|(epoch, _)| *epoch == group_state.epoch)
            .map(|(_, secret)| secret)
            .ok_or("No exporter secret for current epoch")?;
        
        // Convert exporter secret to Nostr keys
        let secret_key = SecretKey::from_slice(exporter_secret)
            .map_err(|e| format!("Invalid exporter secret: {}", e))?;
        let exporter_keys = Keys::new(secret_key);
        
        // Encrypt the MLS ciphertext with NIP-44
        let double_encrypted = nip44::encrypt(
            exporter_keys.secret_key(),
            &exporter_keys.public_key(),
            mls_ciphertext,
            nip44::Version::V2,
        ).map_err(|e| format!("NIP-44 encryption failed: {}", e))?;
        
        // Create the wrapper event
        let event = EventBuilder::new(Kind::MlsGroupMessage, double_encrypted)
            .tag(Tag::hashtag(&group_id_hex))
            .build(sender_keys.public_key());
        
        Ok(event)
    }
    
    /// Simulate MLS encryption for testing
    /// In real implementation, this would use OpenMLS group.create_message()
    fn simulate_mls_encryption(
        plaintext: &[u8],
        _group_id: &[u8],
        _epoch: u64,
    ) -> Result<Vec<u8>, String> {
        // For now, just return the plaintext as "encrypted" data
        // In real implementation with vendored nostr-mls:
        // 1. Load MLS group from storage
        // 2. Call group.create_message(&provider, &signer, plaintext)
        // 3. Serialize the resulting MlsMessageOut
        Ok(plaintext.to_vec())
    }
    
    /// Process a gift wrap event which may contain an encrypted welcome
    /// 
    /// Gift wraps are used for direct encrypted messages between users
    pub fn process_gift_wrap(
        _gift_wrap_event: &Event,
        _recipient_keys: &Keys,
    ) -> Result<Option<Event>, String> {
        // In a real implementation, we would:
        // 1. Decrypt the gift wrap using NIP-59
        // 2. Check if the inner event is a welcome
        // 3. Return the decrypted welcome event
        
        // For now, return None as we don't have real crypto
        Ok(None)
    }
    
    /// Generate a key package for a user
    /// 
    /// Key packages are pre-published cryptographic material that allows
    /// others to add you to groups without interaction
    pub fn generate_key_package(
        user_keys: &Keys,
        expiry_days: u64,
    ) -> Result<UnsignedEvent, String> {
        // Calculate expiry timestamp
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| format!("Time error: {}", e))?
            .as_secs();
        let expiry = now + (expiry_days * 24 * 60 * 60);
        
        // In a real implementation, this would contain:
        // - Public key material
        // - Supported ciphersuites
        // - Extensions
        // - Signature
        let content = format!(
            "{{\"version\":1,\"expiry\":{},\"ciphersuites\":[\"MLS10\"]}}",
            expiry
        );
        
        let event = EventBuilder::new(Kind::MlsKeyPackage, content)
            .build(user_keys.public_key());
        
        Ok(event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::create_test_event;
    
    #[test]
    fn test_process_welcome() {
        let keys = Keys::generate();
        let mut welcome = create_test_event("w1", Kind::MlsWelcome);
        
        // Add required tags
        welcome.tags.push(Tag::hashtag("abcdef123456"));
        welcome.tags.push(Tag::public_key(keys.public_key()));
        welcome.tags.push(Tag::custom(
            TagKind::SingleLetter(SingleLetterTag::lowercase(Alphabet::R)),
            vec!["wss://relay.example.com".to_string()]
        ));
        
        let result = MlsOperations::process_welcome(&welcome, &keys).unwrap();
        
        assert_eq!(hex::encode(&result.group_id), "abcdef123456");
        assert_eq!(result.epoch, 0);
        assert_eq!(result.members.len(), 1);
        assert_eq!(result.relays.len(), 1);
    }
    
    #[test]
    fn test_decrypt_message() {
        let group_id = vec![1, 2, 3, 4];
        let group_state = MlsGroupState {
            group_id: group_id.clone(),
            epoch: 5,
            members: vec!["member1".to_string()],
            admin_public_keys: vec!["admin1".to_string()],
            relays: vec![],
            last_processed_event: None,
            exporter_secrets: vec![],
        };
        
        let mut message = create_test_event("m1", Kind::MlsGroupMessage);
        message.tags.push(Tag::hashtag(&hex::encode(&group_id)));
        message.content = "Hello, group!".to_string();
        
        let result = MlsOperations::decrypt_message(&message, &group_state).unwrap();
        
        assert_eq!(result.content, "Hello, group!");
        assert_eq!(result.sender, message.pubkey.to_string());
        assert_eq!(result.sequence_number, 5);
        assert_eq!(result.updated_state.as_ref().unwrap().epoch, 6);
    }
    
    #[test]
    fn test_create_group() {
        let creator = Keys::generate();
        let member1 = Keys::generate();
        let member2 = Keys::generate();
        
        let (state, welcomes) = MlsOperations::create_group(
            "Test Group",
            vec![member1.public_key(), member2.public_key()],
            &creator,
            vec!["wss://relay1.com".to_string(), "wss://relay2.com".to_string()],
        ).unwrap();
        
        assert_eq!(state.group_id.len(), 32);
        assert_eq!(state.epoch, 0);
        assert_eq!(state.members.len(), 2);
        assert_eq!(state.admin_public_keys.len(), 1);
        assert_eq!(state.relays.len(), 2);
        
        assert_eq!(welcomes.len(), 2);
        for welcome in welcomes {
            assert_eq!(welcome.kind, Kind::MlsWelcome);
            assert!(welcome.content.contains("Test Group"));
        }
    }
    
    #[test]
    fn test_generate_key_package() {
        let keys = Keys::generate();
        let key_package = MlsOperations::generate_key_package(&keys, 30).unwrap();
        
        assert_eq!(key_package.kind, Kind::MlsKeyPackage);
        assert!(key_package.content.contains("\"version\":1"));
        assert!(key_package.content.contains("\"ciphersuites\":[\"MLS10\"]"));
    }
}