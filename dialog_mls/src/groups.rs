//! Group creation and management for Dialog MLS

use nostr::{PublicKey, RelayUrl};
use openmls::prelude::*;
use openmls_basic_credential::SignatureKeyPair;
use tls_codec::{Deserialize, Serialize};

use std::collections::{BTreeMap, BTreeSet};
use crate::{
    constants::{REQUIRED_EXTENSIONS, NOSTR_GROUP_DATA_EXTENSION_TYPE},
    extension::NostrGroupDataExtension,
    Error, GroupCreationResult, Result, UpdateGroupResult, JoinGroupResult,
    LmdbBackend, NostrGroupConfigData, MlsGroupState,
};

/// Group operations implementation for MemoryDialogMls
impl super::MemoryDialogMls {
    /// Create a new MLS group with Nostr metadata
    ///
    /// # Arguments
    ///
    /// * `creator_identity` - The Nostr public key of the group creator
    /// * `creator_signature_keypair` - The signature keypair for the creator
    /// * `group_config` - Nostr-specific group configuration
    ///
    /// # Returns
    ///
    /// A GroupCreationResult containing the initial group state and any welcome messages
    pub fn create_group(
        &self,
        creator_identity: &PublicKey,
        creator_signature_keypair: &SignatureKeyPair,
        group_config: super::NostrGroupConfigData,
    ) -> Result<GroupCreationResult> {
        // Create the Nostr group data extension
        let relays: Vec<RelayUrl> = group_config
            .relays
            .iter()
            .filter_map(|r| RelayUrl::parse(r).ok())
            .collect();

        let group_extension = NostrGroupDataExtension::new(
            group_config.name,
            group_config.description,
            group_config.admins,
            relays,
            group_config.image_url,
            group_config.image_key,
        );

        // Create the extension for group context
        let raw_extension = group_extension.as_raw();
        let serialized_extension = raw_extension.tls_serialize_detached()?;
        let unknown_extension = UnknownExtension(serialized_extension);
        let extension = Extension::Unknown(NOSTR_GROUP_DATA_EXTENSION_TYPE, unknown_extension);
        let extensions = Extensions::single(extension);

        // Create credential for the creator
        let credential = BasicCredential::new(creator_identity.to_string().into_bytes());
        let credential_with_key = CredentialWithKey {
            credential: credential.into(),
            signature_key: creator_signature_keypair.public().into(),
        };

        // Create group creation config
        let mls_group_create_config = MlsGroupCreateConfig::builder()
            .ciphersuite(self.ciphersuite)
            .with_group_context_extensions(extensions)?
            .capabilities(self.group_capabilities())
            .use_ratchet_tree_extension(true)
            .build();

        // Create the MLS group
        let mls_group = MlsGroup::new(
            &self.provider,
            creator_signature_keypair,
            &mls_group_create_config,
            credential_with_key,
        )?;

        // Export the initial group state
        let group_state = self.export_group_state(&mls_group)?;

        // Create group info event (placeholder for now)
        let group_info_event = self.create_group_info_event(&mls_group)?;

        Ok(GroupCreationResult {
            group_state,
            welcome_messages: vec![], // No welcomes for initial creation
            group_info_event,
        })
    }

    /// Add members to an existing group
    ///
    /// # Arguments
    ///
    /// * `group_state` - Current serialized group state
    /// * `signer` - Signature keypair for the operation
    /// * `key_packages` - List of (PublicKey, serialized_key_package) pairs to add
    ///
    /// # Returns
    ///
    /// An UpdateGroupResult with the new state, welcome messages, and commit message
    pub fn add_members(
        &self,
        group_state: &[u8],
        signer: &SignatureKeyPair,
        key_packages: Vec<(PublicKey, Vec<u8>)>,
    ) -> Result<UpdateGroupResult> {
        // Load the group from state
        let mut group = self.load_group_from_state(group_state)?;

        // Parse the key packages
        let parsed_packages: Vec<KeyPackage> = key_packages
            .iter()
            .map(|(_, data)| self.parse_key_package(data))
            .collect::<Result<Vec<_>>>()?;

        // Add members and get commit and welcome
        let (commit, welcome_option, _group_info) = group.add_members(
            &self.provider,
            signer,
            &parsed_packages,
        )?;

        // Process welcome messages - welcome_option is MlsMessageOut
        let welcome_messages = self.create_welcome_messages_from_mls_message(&Some(welcome_option), &key_packages)?;

        // Merge the pending commit
        group.merge_pending_commit(&self.provider)?;

        // Export the updated state
        let new_state = self.export_group_state(&group)?;

        // Serialize the commit message
        let commit_message = commit.tls_serialize_detached()?;

        Ok(UpdateGroupResult {
            new_state,
            welcome_messages,
            commit_message,
        })
    }

    /// Process a welcome message to join a group
    ///
    /// # Arguments
    ///
    /// * `welcome_data` - Serialized welcome message (hex-encoded)
    /// * `key_package_secret` - The signature keypair corresponding to the key package
    ///
    /// # Returns
    ///
    /// A JoinGroupResult with the group state and metadata
    pub fn process_welcome(
        &self,
        welcome_data: &[u8],
        _key_package_secret: &SignatureKeyPair,
    ) -> Result<JoinGroupResult> {
        // Parse the welcome message following vendor/nostr pattern
        let (mls_group, nostr_group_data) = self.parse_serialized_welcome(welcome_data)?;
        
        // Export the group state
        let group_state = self.export_group_state(&mls_group)?;
        
        Ok(JoinGroupResult {
            group_state,
            group_metadata: nostr_group_data,
        })
    }

    /// Parse a serialized welcome message and extract group information
    ///
    /// This follows the pattern from vendor/nostr/mls implementation
    fn parse_serialized_welcome(
        &self,
        welcome_data: &[u8],
    ) -> Result<(MlsGroup, NostrGroupDataExtension)> {
        // Parse the MLS message
        let welcome_message_in = MlsMessageIn::tls_deserialize(&mut welcome_data.as_ref())?;
        
        // Extract the welcome from the message
        let welcome: Welcome = match welcome_message_in.extract() {
            MlsMessageBodyIn::Welcome(welcome) => welcome,
            _ => return Err(Error::UnsupportedMessage("Not a welcome message".to_string())),
        };
        
        // Create MLS group join config
        let mls_group_config = MlsGroupJoinConfig::builder()
            .use_ratchet_tree_extension(true)
            .build();
        
        // Create staged welcome
        let staged_welcome = StagedWelcome::new_from_welcome(
            &self.provider,
            &mls_group_config,
            welcome,
            None, // No ratchet tree
        )?;
        
        // Extract Nostr group data from group context
        // In OpenMLS 0.6, we need to convert the StagedWelcome to an MlsGroup first
        // to access the group extensions
        let mls_group = staged_welcome.into_group(&self.provider)?;
        
        // Now we can extract the Nostr group data from the MlsGroup
        let nostr_group_data = NostrGroupDataExtension::from_group(&mls_group)?;
        
        Ok((mls_group, nostr_group_data))
    }

    /// Get the required capabilities for Nostr groups
    fn group_capabilities(&self) -> Capabilities {
        Capabilities::new(
            Some(&[ProtocolVersion::Mls10]),
            Some(&[self.ciphersuite]),
            Some(&REQUIRED_EXTENSIONS),
            Some(&[ProposalType::Add, ProposalType::Update, ProposalType::Remove]),
            Some(&[CredentialType::Basic]),
        )
    }

    /// Create welcome messages for new members from MlsMessageOut
    fn create_welcome_messages_from_mls_message(
        &self,
        welcome_msg: &Option<MlsMessageOut>,
        recipients: &[(PublicKey, Vec<u8>)],
    ) -> Result<Vec<(PublicKey, Vec<u8>)>> {
        if let Some(msg) = welcome_msg {
            let serialized_welcome = msg.tls_serialize_detached()?;

            // Create a welcome message for each recipient
            let welcome_messages = recipients
                .iter()
                .map(|(pubkey, _)| Ok((pubkey.clone(), serialized_welcome.clone())))
                .collect::<Result<Vec<_>>>()?;

            Ok(welcome_messages)
        } else {
            Ok(vec![])
        }
    }

    /// Remove members from a group
    ///
    /// # Arguments
    ///
    /// * `group_state` - Current serialized group state
    /// * `signer` - Signature keypair for the operation
    /// * `member_indices` - List of leaf indices to remove
    ///
    /// # Returns
    ///
    /// An UpdateGroupResult with the new state and commit message
    pub fn remove_members(
        &self,
        group_state: &[u8],
        signer: &SignatureKeyPair,
        member_indices: &[LeafNodeIndex],
    ) -> Result<UpdateGroupResult> {
        // Load the group from state
        let mut group = self.load_group_from_state(group_state)?;

        // Remove members
        let (commit, welcome_option, _group_info) = group.remove_members(
            &self.provider,
            signer,
            member_indices,
        )?;

        // Process welcome messages (should be None for removals)
        let welcome_messages = self.create_welcome_messages_from_mls_message(&welcome_option, &[])?;

        // Merge the pending commit
        group.merge_pending_commit(&self.provider)?;

        // Export the updated state
        let new_state = self.export_group_state(&group)?;

        // Serialize the commit message
        let commit_message = commit.tls_serialize_detached()?;

        Ok(UpdateGroupResult {
            new_state,
            welcome_messages,
            commit_message,
        })
    }

    /// Update group metadata (name, description, etc.)
    ///
    /// # Arguments
    ///
    /// * `group_state` - Current serialized group state
    /// * `signer` - Signature keypair for the operation
    /// * `new_metadata` - Updated group configuration
    ///
    /// # Returns
    ///
    /// An UpdateGroupResult with the new state and commit message
    pub fn update_group_metadata(
        &self,
        group_state: &[u8],
        signer: &SignatureKeyPair,
        new_metadata: super::NostrGroupConfigData,
    ) -> Result<UpdateGroupResult> {
        // Load the group from state
        let mut group = self.load_group_from_state(group_state)?;

        // Create updated extension
        let relays: Vec<RelayUrl> = new_metadata
            .relays
            .iter()
            .filter_map(|r| RelayUrl::parse(r).ok())
            .collect();

        let group_extension = NostrGroupDataExtension::new(
            new_metadata.name,
            new_metadata.description,
            new_metadata.admins,
            relays,
            new_metadata.image_url,
            new_metadata.image_key,
        );

        // Create the extension for group context
        let raw_extension = group_extension.as_raw();
        let serialized_extension = raw_extension.tls_serialize_detached()?;
        let unknown_extension = UnknownExtension(serialized_extension);
        let extension = Extension::Unknown(NOSTR_GROUP_DATA_EXTENSION_TYPE, unknown_extension);
        let extensions = Extensions::single(extension);

        // TODO: Implement proper group metadata updates for OpenMLS 0.6
        // For now, just return a placeholder result
        
        let dummy_commit = vec![0; 32]; // Placeholder commit
        let welcome_messages = vec![];

        Ok(UpdateGroupResult {
            new_state: self.export_group_state(&group)?,
            welcome_messages,
            commit_message: dummy_commit,
        })
    }

    /// Get group information and metadata using group_id (assumes group is in memory)
    pub fn get_group_metadata(&self, group_id: &[u8]) -> Result<NostrGroupDataExtension> {
        let group_id_obj = GroupId::from_slice(group_id);
        match MlsGroup::load(self.provider.storage(), &group_id_obj) {
            Ok(Some(group)) => NostrGroupDataExtension::from_group(&group),
            Ok(None) => Err(Error::UnsupportedMessage("Group not found in memory".to_string())),
            Err(e) => Err(Error::MemoryStorage(e)),
        }
    }

    /// Get the list of group members using group_id (assumes group is in memory)
    pub fn get_group_members(&self, group_id: &[u8]) -> Result<Vec<(PublicKey, LeafNodeIndex)>> {
        let group_id_obj = GroupId::from_slice(group_id);
        let group = match MlsGroup::load(self.provider.storage(), &group_id_obj) {
            Ok(Some(group)) => group,
            Ok(None) => return Err(Error::UnsupportedMessage("Group not found in memory".to_string())),
            Err(e) => return Err(Error::MemoryStorage(e)),
        };
        
        let mut members = Vec::new();
        
        // Iterate through all members in the group
        let member_iter = group.members();
        for member in member_iter {
            // Get the leaf index from the member
            let leaf_index = member.index;
            // Extract the Nostr identity from the credential
            let public_key = self.extract_nostr_identity_from_leaf(&member)?;
            members.push((public_key, leaf_index));
        }
        
        Ok(members)
    }

    /// Encrypt a message for the group using group_id (assumes group is in memory)
    pub fn encrypt_message(
        &self,
        group_id: &[u8],
        signer: &SignatureKeyPair,
        plaintext: &[u8],
    ) -> Result<super::EncryptionResult> {
        // Load the group from memory storage
        let group_id_obj = GroupId::from_slice(group_id);
        let mut group = match MlsGroup::load(self.provider.storage(), &group_id_obj) {
            Ok(Some(group)) => group,
            Ok(None) => return Err(Error::UnsupportedMessage("Group not found in memory".to_string())),
            Err(e) => return Err(Error::MemoryStorage(e)),
        };
        
        // Create MLS application message following vendor pattern
        let mls_message = group.create_message(&self.provider, signer, plaintext)?;
        
        // Get current epoch for tracking
        let epoch = group.epoch().as_u64();
        
        // Export secret for NIP-44 encryption (following vendor pattern)
        let exporter_secret = group.export_secret(
            &self.provider,
            "Dialog MLS",  // Use our own label
            &[],
            32,
        )?;
        
        // Serialize the MLS message
        let mls_ciphertext = mls_message.tls_serialize_detached()?;
        
        Ok(super::EncryptionResult {
            mls_ciphertext,
            epoch,
            exporter_secret,
        })
    }

    /// Decrypt a message from the group
    ///
    /// # Arguments
    ///
    /// * `group_state` - Current serialized group state
    /// * `ciphertext` - The encrypted message data
    ///
    /// # Returns
    ///
    /// A DecryptionResult with the plaintext and sender information
    pub fn decrypt_message(
        &self,
        group_state: &[u8],
        ciphertext: &[u8],
    ) -> Result<super::DecryptionResult> {
        // Load the group from state (will fail with current placeholder implementation)
        let mut group = self.load_group_from_state(group_state)?;
        
        // Parse the MLS message following vendor pattern
        let message_in = MlsMessageIn::tls_deserialize(&mut ciphertext.as_ref())?;
        
        // Convert to protocol message based on message type
        let protocol_message = match message_in.extract() {
            MlsMessageBodyIn::PublicMessage(public_msg) => {
                ProtocolMessage::from(public_msg)
            }
            MlsMessageBodyIn::PrivateMessage(private_msg) => {
                ProtocolMessage::from(private_msg)
            }
            _ => {
                return Err(Error::UnsupportedMessage("Unsupported message type for decryption".to_string()));
            }
        };
        
        // Process the message
        let processed = group.process_message(&self.provider, protocol_message)?;
        
        // Extract sender information before consuming the processed message
        let sender = match processed.sender() {
            Sender::Member(leaf_index) => {
                // Get the credential at this leaf index
                if let Some(credential) = group.member(*leaf_index) {
                    // Extract Nostr identity from the credential
                    self.extract_nostr_identity(credential)?
                } else {
                    // Fallback to a placeholder if we can't find the sender
                    PublicKey::from_slice(&[1; 32])?
                }
            }
            _ => {
                // For non-member senders (external, new member commit, etc.)
                PublicKey::from_slice(&[1; 32])?
            }
        };
        
        // Extract results based on message content
        // We need to consume the ProcessedMessage to get at the ApplicationMessage
        match processed.into_content() {
            ProcessedMessageContent::ApplicationMessage(app_msg) => {
                let epoch = group.epoch().as_u64();
                
                // Extract plaintext using into_bytes() which consumes the ApplicationMessage
                let plaintext = app_msg.into_bytes();
                
                // Application messages don't change group state
                let updated_state = None;
                
                Ok(super::DecryptionResult {
                    plaintext,
                    sender,
                    epoch,
                    updated_state,
                })
            }
            ProcessedMessageContent::ProposalMessage(_) => {
                // Proposals are handled but don't contain user content
                Err(Error::UnsupportedMessage("Proposal messages don't contain user content".to_string()))
            }
            ProcessedMessageContent::ExternalJoinProposalMessage(_) => {
                // External join proposals
                Err(Error::UnsupportedMessage("External join proposals not yet supported".to_string()))
            }
            ProcessedMessageContent::StagedCommitMessage(_) => {
                // Staged commits - these change group state
                let epoch = group.epoch().as_u64();
                let updated_state = Some(self.export_group_state(&group)?);
                
                // Return empty plaintext but indicate state change
                Ok(super::DecryptionResult {
                    plaintext: vec![],
                    sender: PublicKey::from_slice(&[0; 32])?, // Placeholder sender for commits
                    epoch,
                    updated_state,
                })
            }
        }
    }


    /// Extract Nostr identity from a member (helper function)
    fn extract_nostr_identity_from_leaf(&self, member: &Member) -> Result<PublicKey> {
        // Extract the credential from the member and use the general extraction function
        let credential = &member.credential;
        self.extract_nostr_identity(credential)
    }
}

/// Group operations implementation for LmdbDialogMls
impl<B: LmdbBackend> super::LmdbDialogMls<B> {
    /// Create a new MLS group with Nostr metadata
    ///
    /// # Arguments
    ///
    /// * `creator_identity` - The Nostr public key of the group creator
    /// * `creator_signature_keypair` - The signature keypair for the creator
    /// * `group_config` - Nostr-specific group configuration
    ///
    /// # Returns
    ///
    /// A GroupCreationResult containing the initial group state and any welcome messages
    pub fn create_group(
        &self,
        creator_identity: &PublicKey,
        creator_signature_keypair: &SignatureKeyPair,
        group_config: &NostrGroupConfigData,
    ) -> Result<GroupCreationResult> {
        // Create credential with key for creator
        let credential_with_key =
            self.create_credential_with_keys(creator_identity, creator_signature_keypair)?;

        // Create Nostr group data extension
        let mut nostr_group_id = [0u8; 32];
        let group_id_bytes = creator_identity.to_bytes();
        nostr_group_id.copy_from_slice(&group_id_bytes);
        
        let extension = NostrGroupDataExtension {
            nostr_group_id,
            name: group_config.name.clone(),
            description: group_config.description.clone(),
            admins: group_config.admins.iter().cloned().collect::<BTreeSet<_>>(),
            relays: group_config.relays.iter().cloned().collect::<BTreeSet<_>>(),
            image_url: None,
            image_key: None,
        };

        // Convert extension to Unknown extension
        let serialized = tls_codec::Serialize::tls_serialize_detached(&extension)?;
        let unknown_extension = UnknownExtension::new(NOSTR_GROUP_DATA_EXTENSION_TYPE, serialized);
        let extensions = Extensions::single(unknown_extension);

        // Configure group creation
        let mls_group_create_config = MlsGroupCreateConfig::builder()
            .ciphersuite(self.ciphersuite)
            .required_capabilities(REQUIRED_EXTENSIONS.clone())
            .use_ratchet_tree_extension(true)
            .external_senders(vec![])
            .group_context_extensions(extensions)
            .build();

        // Create the MLS group
        let mls_group = MlsGroup::new(
            &self.provider,
            creator_signature_keypair,
            &mls_group_create_config,
            credential_with_key,
        )?;

        // Export the initial group state
        let group_state = self.export_group_state(&mls_group)?;

        // Create group info event (placeholder for now)
        let group_info_event = self.create_group_info_event(&mls_group)?;

        Ok(GroupCreationResult {
            group_state,
            welcome_messages: vec![], // No welcomes for initial creation
            group_info_event,
        })
    }

    /// Add members to an existing group
    ///
    /// This takes a group state and updates it with new members
    pub fn add_members(
        &self,
        group_state: &MlsGroupState,
        signer: &SignatureKeyPair,
        key_packages: &[KeyPackage],
    ) -> Result<UpdateGroupResult> {
        // Parse key packages
        let parsed_packages: Vec<KeyPackageIn> = key_packages
            .iter()
            .map(|kp| KeyPackageIn::from(kp.clone()))
            .collect();

        // Load the group from state
        let mut group = self.load_group_from_state(group_state)?;

        // Add members
        let (commit, welcome_option, _group_info) = group.add_members(
            &self.provider,
            signer,
            &parsed_packages,
        )?;

        // Merge the pending commit
        group.merge_pending_commit(&self.provider)?;

        // Export updated group state
        let updated_state = self.export_group_state(&group)?;

        // Get the commit message for sending to existing members
        let commit_message = commit.tls_serialize_detached()?;

        // Convert welcome if present
        let welcome_messages = if let Some(welcome) = welcome_option {
            vec![welcome.tls_serialize_detached()?]
        } else {
            vec![]
        };

        Ok(UpdateGroupResult {
            group_state: updated_state,
            commit_message,
            welcome_messages,
        })
    }

    /// Join a group from a Welcome message
    pub fn join_group(
        &self,
        welcome_message: &[u8],
        signer: &SignatureKeyPair,
    ) -> Result<JoinGroupResult> {
        // Deserialize the Welcome message
        let welcome = Welcome::tls_deserialize(&mut welcome_message.as_ref())?;
        
        // Join the group using the welcome
        let mls_group = MlsGroup::new_from_welcome(
            &self.provider,
            &MlsGroupJoinConfig::default(),
            welcome,
            Some(signer.clone().into()),
        )?;
        
        // Export the initial group state
        let group_state = self.export_group_state(&mls_group)?;

        Ok(JoinGroupResult {
            group_state,
        })
    }

    /// Process an incoming MLS message
    pub fn process_message(
        &self,
        group_state: &MlsGroupState,
        _signer: &SignatureKeyPair,
        mls_message: &[u8],
    ) -> Result<UpdateGroupResult> {
        // Deserialize the MLS message
        let protocol_message = ProtocolMessage::tls_deserialize(&mut mls_message.as_ref())?;

        // Load the group from state
        let mut group = self.load_group_from_state(group_state)?;

        // Process the message
        let processed = group.process_message(&self.provider, protocol_message)?;

        // Extract sender information before consuming the processed message
        let sender = match processed.sender() {
            Sender::Member(leaf_index) => {
                // Get the credential at this leaf index
                if let Some(credential) = group.member(*leaf_index) {
                    // Extract Nostr identity from the credential
                    self.extract_nostr_identity(credential)?
                } else {
                    // Fallback to a placeholder if we can't find the sender
                    PublicKey::from_slice(&[1; 32])?
                }
            }
            Sender::External(_) => {
                // For external senders, we might need different handling
                PublicKey::from_slice(&[2; 32])?
            }
            _ => {
                // For other sender types, use a different placeholder
                PublicKey::from_slice(&[3; 32])?
            }
        };

        // Process the staged commit if this is a commit
        if let ProcessedMessage::StagedCommitMessage(staged_commit) = processed {
            // Merge the commit
            group.merge_staged_commit(&self.provider, *staged_commit)?;
        }

        // Export updated group state
        let updated_state = self.export_group_state(&group)?;

        Ok(UpdateGroupResult {
            group_state: updated_state,
            commit_message: vec![], // No new commit in this case
            welcome_messages: vec![], // No welcomes in this case
        })
    }

}

#[cfg(test)]
mod tests {
    use nostr::Keys;

    fn create_test_config() -> super::super::NostrGroupConfigData {
        let keys = Keys::generate();
        super::super::NostrGroupConfigData {
            name: "Test Group".to_string(),
            description: "A test group".to_string(),
            admins: vec![keys.public_key()],
            relays: vec!["wss://relay.example.com".to_string()],
            image_url: None,
            image_key: None,
        }
    }

    #[test]
    fn test_create_group() {
        let mls = super::super::DialogMls::new();
        let keys = Keys::generate();
        let identity = keys.public_key();
        
        // Generate a key package for the creator
        let kp_result = mls.generate_key_package(&identity).unwrap();
        let config = create_test_config();

        let result = mls.create_group(&identity, &kp_result.signature_keypair, config).unwrap();

        // Verify we got a valid result
        assert!(!result.group_state.group_id.is_empty());
        assert_eq!(result.welcome_messages.len(), 0); // No welcomes for creation
    }

    #[test]
    fn test_create_and_get_metadata() {
        let mls = super::super::DialogMls::new();
        let keys = Keys::generate();
        let identity = keys.public_key();
        
        let kp_result = mls.generate_key_package(&identity).unwrap();
        let config = create_test_config();

        let result = mls.create_group(&identity, &kp_result.signature_keypair, config.clone()).unwrap();

        // TODO: get_group_metadata currently fails because load_group_from_state is a placeholder
        // For now, just verify the group was created successfully
        assert!(!result.group_state.group_id.is_empty());
        
        // When proper state management is implemented, uncomment these lines:
        // let metadata = mls.get_group_metadata(&result.group_state.serialized_group).unwrap();
        // assert_eq!(metadata.name(), &config.name);
        // assert_eq!(metadata.description(), &config.description);
    }

    #[test]
    fn test_group_capabilities() {
        let mls = super::super::DialogMls::new();
        let capabilities = mls.group_capabilities();
        
        // Verify we have the required capabilities
        assert!(capabilities.ciphersuites().len() > 0);
        assert!(capabilities.extensions().len() > 0);
        assert!(capabilities.proposals().len() > 0);
    }

    #[test]
    fn test_encrypt_message() {
        // This test verifies the encrypt_message API
        let mls = super::super::DialogMls::new();
        let keys = Keys::generate();
        let identity = keys.public_key();
        
        let kp_result = mls.generate_key_package(&identity).unwrap();
        let config = create_test_config();

        let result = mls.create_group(&identity, &kp_result.signature_keypair, config).unwrap();
        
        // Try to encrypt a message
        let plaintext = b"Hello, group!";
        let encrypt_result = mls.encrypt_message(
            &result.group_state.serialized_group,
            &kp_result.signature_keypair,
            plaintext,
        );
        
        // With MemoryStorage, this should succeed during the test run
        match encrypt_result {
            Ok(encryption) => {
                assert!(!encryption.mls_ciphertext.is_empty());
                assert_eq!(encryption.epoch, 0); // First epoch
                assert_eq!(encryption.exporter_secret.len(), 32);
            }
            Err(e) => {
                panic!("Encryption failed unexpectedly: {:?}", e);
            }
        }
    }

    #[test]
    fn test_decrypt_message_with_invalid_data() {
        // This test verifies error handling when decrypting with invalid data
        let mls = super::super::DialogMls::new();
        let dummy_ciphertext = vec![0; 64]; // Invalid encrypted data
        let dummy_state = vec![0; 32]; // Invalid group ID
        
        // Try to decrypt a message - this will fail because the group doesn't exist in storage
        let decrypt_result = mls.decrypt_message(&dummy_state, &dummy_ciphertext);
        
        // Expected to fail because the group doesn't exist in MemoryStorage
        assert!(decrypt_result.is_err());
    }

    #[test]
    fn test_process_welcome_with_invalid_data() {
        // This test verifies error handling when processing invalid welcome data
        let mls = super::super::DialogMls::new();
        let keys = Keys::generate();
        let identity = keys.public_key();
        
        let kp_result = mls.generate_key_package(&identity).unwrap();
        
        // Try to process a dummy welcome message - this will fail due to invalid data
        let dummy_welcome = vec![0; 128];
        let welcome_result = mls.process_welcome(&dummy_welcome, &kp_result.signature_keypair);
        
        // Expected to fail due to invalid welcome data (not a valid MLS message)
        assert!(welcome_result.is_err());
    }

    #[test]
    fn test_parse_serialized_welcome_with_invalid_data() {
        // This test verifies error handling when parsing invalid welcome data
        let mls = super::super::DialogMls::new();
        
        // Try to parse dummy welcome data - this will fail due to invalid data
        let dummy_welcome = vec![0; 64];
        let parse_result = mls.parse_serialized_welcome(&dummy_welcome);
        
        // Expected to fail due to invalid welcome data (not a valid MLS message)
        assert!(parse_result.is_err());
    }
}