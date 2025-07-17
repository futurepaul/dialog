//! Unified storage provider that bridges UnifiedEventStore with OpenMLS storage
//!
//! This provider allows OpenMLS to directly use our custom UnifiedEventStore
//! which stores data as Nostr events in LMDB, solving the key package persistence issue.

use openmls_traits::storage::{StorageProvider, traits};
use serde::{Serialize, de::DeserializeOwned};
use std::sync::Arc;
use crate::constants::DIALOG_STORAGE_VERSION;

// Storage labels following MemoryStorage pattern
const KEY_PACKAGE_LABEL: &[u8] = b"KeyPackage";
const PSK_LABEL: &[u8] = b"Psk";
const ENCRYPTION_KEY_PAIR_LABEL: &[u8] = b"EncryptionKeyPair";
const SIGNATURE_KEY_PAIR_LABEL: &[u8] = b"SignatureKeyPair";
const EPOCH_KEY_PAIRS_LABEL: &[u8] = b"EpochKeyPairs";
const TREE_LABEL: &[u8] = b"Tree";
const GROUP_CONTEXT_LABEL: &[u8] = b"GroupContext";
const INTERIM_TRANSCRIPT_HASH_LABEL: &[u8] = b"InterimTranscriptHash";
const CONFIRMATION_TAG_LABEL: &[u8] = b"ConfirmationTag";
const JOIN_CONFIG_LABEL: &[u8] = b"MlsGroupJoinConfig";
const OWN_LEAF_NODES_LABEL: &[u8] = b"OwnLeafNodes";
const GROUP_STATE_LABEL: &[u8] = b"GroupState";
const QUEUED_PROPOSAL_LABEL: &[u8] = b"QueuedProposal";
const PROPOSAL_QUEUE_REFS_LABEL: &[u8] = b"ProposalQueueRefs";
const OWN_LEAF_NODE_INDEX_LABEL: &[u8] = b"OwnLeafNodeIndex";
const EPOCH_SECRETS_LABEL: &[u8] = b"EpochSecrets";
const RESUMPTION_PSK_STORE_LABEL: &[u8] = b"ResumptionPsk";
const MESSAGE_SECRETS_LABEL: &[u8] = b"MessageSecrets";

/// Error type for unified storage operations
#[derive(Debug, thiserror::Error)]
pub enum UnifiedStorageError {
    #[error("Backend error: {0}")]
    Backend(String),
    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("Key not found")]
    NotFound,
    #[error("Operation not supported: {0}")]
    NotSupported(String),
}

/// Backend trait that our UnifiedEventStore can implement for OpenMLS storage
pub trait UnifiedBackend: Send + Sync {
    type Error: std::error::Error + Send + Sync + 'static;
    
    /// Store a value with a composite key
    fn store(&self, namespace: &str, key: &[u8], value: &[u8]) -> Result<(), Self::Error>;
    
    /// Retrieve a value by composite key
    fn get(&self, namespace: &str, key: &[u8]) -> Result<Option<Vec<u8>>, Self::Error>;
    
    /// Delete a value by composite key
    fn delete(&self, namespace: &str, key: &[u8]) -> Result<(), Self::Error>;
    
    /// List all keys in a namespace (for debugging/cleanup)
    fn list_keys(&self, namespace: &str) -> Result<Vec<Vec<u8>>, Self::Error>;
}

/// OpenMLS storage provider that uses our UnifiedEventStore
pub struct UnifiedStorageProvider<B: UnifiedBackend> {
    backend: Arc<B>,
}

impl<B: UnifiedBackend> UnifiedStorageProvider<B> {
    pub fn new(backend: Arc<B>) -> Self {
        Self { backend }
    }
    
    /// Helper to create storage key following MemoryStorage pattern
    fn make_key_from_bytes(&self, label: &[u8], key_bytes: &[u8]) -> Vec<u8> {
        let version_bytes = u16::to_be_bytes(DIALOG_STORAGE_VERSION);
        let mut storage_key = Vec::with_capacity(label.len() + key_bytes.len() + version_bytes.len());
        storage_key.extend_from_slice(label);
        storage_key.extend_from_slice(key_bytes);
        storage_key.extend_from_slice(&version_bytes);
        storage_key
    }
    
    /// Generic write helper using serde for key serialization (following MemoryStorage pattern)
    fn write_item<K, V>(&self, label: &[u8], key: &K, value: &V) -> Result<(), UnifiedStorageError>
    where
        K: Serialize,
        V: Serialize + ?Sized,
    {
        let key_bytes = serde_json::to_vec(key)?;
        let value_bytes = serde_json::to_vec(value)?;
        let storage_key = self.make_key_from_bytes(label, &key_bytes);
        
        self.backend.store("openmls", &storage_key, &value_bytes)
            .map_err(|e| UnifiedStorageError::Backend(e.to_string()))
    }
    
    /// Generic read helper using serde for key serialization
    fn read_item<K, V>(&self, label: &[u8], key: &K) -> Result<Option<V>, UnifiedStorageError>
    where
        K: Serialize,
        V: DeserializeOwned,
    {
        let key_bytes = serde_json::to_vec(key)?;
        let storage_key = self.make_key_from_bytes(label, &key_bytes);
        
        match self.backend.get("openmls", &storage_key)
            .map_err(|e| UnifiedStorageError::Backend(e.to_string()))? {
            Some(data) => {
                let value = serde_json::from_slice(&data)?;
                Ok(Some(value))
            }
            None => Ok(None)
        }
    }
    
    /// Generic delete helper using serde for key serialization
    fn delete_item<K>(&self, label: &[u8], key: &K) -> Result<(), UnifiedStorageError>
    where
        K: Serialize,
    {
        let key_bytes = serde_json::to_vec(key)?;
        let storage_key = self.make_key_from_bytes(label, &key_bytes);
        
        self.backend.delete("openmls", &storage_key)
            .map_err(|e| UnifiedStorageError::Backend(e.to_string()))
    }
    
    /// Append to list helper following MemoryStorage pattern
    fn append_to_list<K, V>(&self, label: &[u8], key: &K, item: &V) -> Result<(), UnifiedStorageError>
    where
        K: Serialize,
        V: Serialize,
    {
        let key_bytes = serde_json::to_vec(key)?;
        let storage_key = self.make_key_from_bytes(label, &key_bytes);
        
        // Get existing list or start with empty
        let mut items: Vec<Vec<u8>> = match self.backend.get("openmls", &storage_key)
            .map_err(|e| UnifiedStorageError::Backend(e.to_string()))? {
            Some(data) => serde_json::from_slice(&data)?,
            None => Vec::new(),
        };
        
        // Add new item as serialized bytes
        let item_bytes = serde_json::to_vec(item)?;
        items.push(item_bytes);
        
        // Store back
        let serialized = serde_json::to_vec(&items)?;
        self.backend.store("openmls", &storage_key, &serialized)
            .map_err(|e| UnifiedStorageError::Backend(e.to_string()))
    }
    
    /// Get list helper following MemoryStorage pattern
    fn get_list<K, V>(&self, label: &[u8], key: &K) -> Result<Vec<V>, UnifiedStorageError>
    where
        K: Serialize,
        V: DeserializeOwned,
    {
        let key_bytes = serde_json::to_vec(key)?;
        let storage_key = self.make_key_from_bytes(label, &key_bytes);
        
        match self.backend.get("openmls", &storage_key)
            .map_err(|e| UnifiedStorageError::Backend(e.to_string()))? {
            Some(data) => {
                let items: Vec<Vec<u8>> = serde_json::from_slice(&data)?;
                items
                    .iter()
                    .map(|item_bytes| serde_json::from_slice(item_bytes))
                    .collect::<Result<Vec<V>, _>>()
                    .map_err(|e| UnifiedStorageError::Serialization(e))
            }
            None => Ok(Vec::new())
        }
    }
}

impl<B: UnifiedBackend> StorageProvider<DIALOG_STORAGE_VERSION> for UnifiedStorageProvider<B> {
    type Error = UnifiedStorageError;

    // The essential methods - implement the ones we actually need for basic functionality
    
    fn write_mls_join_config<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        MlsGroupJoinConfig: traits::MlsGroupJoinConfig<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        config: &MlsGroupJoinConfig,
    ) -> Result<(), Self::Error> {
        self.write_item(JOIN_CONFIG_LABEL, group_id, config)
    }

    fn mls_group_join_config<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        MlsGroupJoinConfig: traits::MlsGroupJoinConfig<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<MlsGroupJoinConfig>, Self::Error> {
        self.read_item(JOIN_CONFIG_LABEL, group_id)
    }

    fn append_own_leaf_node<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        LeafNode: traits::LeafNode<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        leaf_node: &LeafNode,
    ) -> Result<(), Self::Error> {
        self.append_to_list(OWN_LEAF_NODES_LABEL, group_id, leaf_node)
    }

    fn own_leaf_nodes<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        LeafNode: traits::LeafNode<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Vec<LeafNode>, Self::Error> {
        self.get_list(OWN_LEAF_NODES_LABEL, group_id)
    }

    // Key package storage - THE CRITICAL PART for fixing our test
    fn write_key_package<
        HashReference: traits::HashReference<DIALOG_STORAGE_VERSION>,
        KeyPackage: traits::KeyPackage<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        hash_ref: &HashReference,
        key_package: &KeyPackage,
    ) -> Result<(), Self::Error> {
        self.write_item(KEY_PACKAGE_LABEL, hash_ref, key_package)
    }

    fn key_package<
        KeyPackageRef: traits::HashReference<DIALOG_STORAGE_VERSION>,
        KeyPackage: traits::KeyPackage<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        hash_ref: &KeyPackageRef,
    ) -> Result<Option<KeyPackage>, Self::Error> {
        self.read_item(KEY_PACKAGE_LABEL, hash_ref)
    }

    fn write_signature_key_pair<
        SignaturePublicKey: traits::SignaturePublicKey<DIALOG_STORAGE_VERSION>,
        SignatureKeyPair: traits::SignatureKeyPair<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        public_key: &SignaturePublicKey,
        signature_key_pair: &SignatureKeyPair,
    ) -> Result<(), Self::Error> {
        self.write_item(SIGNATURE_KEY_PAIR_LABEL, public_key, signature_key_pair)
    }

    fn signature_key_pair<
        SignaturePublicKey: traits::SignaturePublicKey<DIALOG_STORAGE_VERSION>,
        SignatureKeyPair: traits::SignatureKeyPair<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        public_key: &SignaturePublicKey,
    ) -> Result<Option<SignatureKeyPair>, Self::Error> {
        self.read_item(SIGNATURE_KEY_PAIR_LABEL, public_key)
    }

    // Tree and group context storage for basic group operations
    fn write_tree<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        TreeSync: traits::TreeSync<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        tree: &TreeSync,
    ) -> Result<(), Self::Error> {
        self.write_item(TREE_LABEL, group_id, tree)
    }

    fn tree<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        TreeSync: traits::TreeSync<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<TreeSync>, Self::Error> {
        self.read_item(TREE_LABEL, group_id)
    }

    fn write_context<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        GroupContext: traits::GroupContext<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        group_context: &GroupContext,
    ) -> Result<(), Self::Error> {
        self.write_item(GROUP_CONTEXT_LABEL, group_id, group_context)
    }

    fn group_context<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        GroupContext: traits::GroupContext<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<GroupContext>, Self::Error> {
        self.read_item(GROUP_CONTEXT_LABEL, group_id)
    }

    fn write_group_state<
        GroupState: traits::GroupState<DIALOG_STORAGE_VERSION>,
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        group_state: &GroupState,
    ) -> Result<(), Self::Error> {
        self.write_item(GROUP_STATE_LABEL, group_id, group_state)
    }

    fn group_state<
        GroupState: traits::GroupState<DIALOG_STORAGE_VERSION>,
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<GroupState>, Self::Error> {
        self.read_item(GROUP_STATE_LABEL, group_id)
    }

    // Minimal implementations for all remaining required methods
    // These can be expanded as needed

    fn queue_proposal<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        ProposalRef: traits::ProposalRef<DIALOG_STORAGE_VERSION>,
        QueuedProposal: traits::QueuedProposal<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        proposal_ref: &ProposalRef,
        proposal: &QueuedProposal,
    ) -> Result<(), Self::Error> {
        let key = (group_id, proposal_ref);
        self.write_item(QUEUED_PROPOSAL_LABEL, &key, proposal)
    }

    fn queued_proposals<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        ProposalRef: traits::ProposalRef<DIALOG_STORAGE_VERSION>,
        QueuedProposal: traits::QueuedProposal<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        _group_id: &GroupId,
    ) -> Result<Vec<(ProposalRef, QueuedProposal)>, Self::Error> {
        Ok(Vec::new()) // Return empty for now
    }

    fn queued_proposal_refs<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        ProposalRef: traits::ProposalRef<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        _group_id: &GroupId,
    ) -> Result<Vec<ProposalRef>, Self::Error> {
        Ok(Vec::new()) // Return empty for now
    }

    // Delete methods - basic implementations
    fn remove_proposal<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        ProposalRef: traits::ProposalRef<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        proposal_ref: &ProposalRef,
    ) -> Result<(), Self::Error> {
        let key = (group_id, proposal_ref);
        self.delete_item(QUEUED_PROPOSAL_LABEL, &key)
    }

    fn clear_proposal_queue<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        ProposalRef: traits::ProposalRef<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        _group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        Ok(()) // No-op for now
    }

    fn delete_own_leaf_nodes<GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete_item(OWN_LEAF_NODES_LABEL, group_id)
    }

    fn delete_group_config<GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete_item(JOIN_CONFIG_LABEL, group_id)
    }

    fn delete_tree<GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete_item(TREE_LABEL, group_id)
    }

    fn delete_context<GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete_item(GROUP_CONTEXT_LABEL, group_id)
    }

    fn delete_group_state<GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete_item(GROUP_STATE_LABEL, group_id)
    }

    fn delete_signature_key_pair<
        SignaturePublicKey: traits::SignaturePublicKey<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        public_key: &SignaturePublicKey,
    ) -> Result<(), Self::Error> {
        self.delete_item(SIGNATURE_KEY_PAIR_LABEL, public_key)
    }

    fn delete_key_package<
        KeyPackageRef: traits::HashReference<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        hash_ref: &KeyPackageRef,
    ) -> Result<(), Self::Error> {
        self.delete_item(KEY_PACKAGE_LABEL, hash_ref)
    }

    // Stub implementations for all other required methods (no-op for now)
    
    fn write_interim_transcript_hash<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        InterimTranscriptHash: traits::InterimTranscriptHash<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        interim_transcript_hash: &InterimTranscriptHash,
    ) -> Result<(), Self::Error> {
        self.write_item(INTERIM_TRANSCRIPT_HASH_LABEL, group_id, interim_transcript_hash)
    }

    fn interim_transcript_hash<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        InterimTranscriptHash: traits::InterimTranscriptHash<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<InterimTranscriptHash>, Self::Error> {
        self.read_item(INTERIM_TRANSCRIPT_HASH_LABEL, group_id)
    }

    fn delete_interim_transcript_hash<GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete_item(INTERIM_TRANSCRIPT_HASH_LABEL, group_id)
    }

    fn write_confirmation_tag<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        ConfirmationTag: traits::ConfirmationTag<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        confirmation_tag: &ConfirmationTag,
    ) -> Result<(), Self::Error> {
        self.write_item(CONFIRMATION_TAG_LABEL, group_id, confirmation_tag)
    }

    fn confirmation_tag<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        ConfirmationTag: traits::ConfirmationTag<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<ConfirmationTag>, Self::Error> {
        self.read_item(CONFIRMATION_TAG_LABEL, group_id)
    }

    fn delete_confirmation_tag<GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete_item(CONFIRMATION_TAG_LABEL, group_id)
    }

    fn write_message_secrets<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        MessageSecrets: traits::MessageSecrets<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        message_secrets: &MessageSecrets,
    ) -> Result<(), Self::Error> {
        self.write_item(MESSAGE_SECRETS_LABEL, group_id, message_secrets)
    }

    fn message_secrets<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        MessageSecrets: traits::MessageSecrets<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<MessageSecrets>, Self::Error> {
        self.read_item(MESSAGE_SECRETS_LABEL, group_id)
    }

    fn delete_message_secrets<GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete_item(MESSAGE_SECRETS_LABEL, group_id)
    }

    fn write_resumption_psk_store<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        ResumptionPskStore: traits::ResumptionPskStore<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        resumption_psk_store: &ResumptionPskStore,
    ) -> Result<(), Self::Error> {
        self.write_item(RESUMPTION_PSK_STORE_LABEL, group_id, resumption_psk_store)
    }

    fn resumption_psk_store<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        ResumptionPskStore: traits::ResumptionPskStore<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<ResumptionPskStore>, Self::Error> {
        self.read_item(RESUMPTION_PSK_STORE_LABEL, group_id)
    }

    fn delete_all_resumption_psk_secrets<GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete_item(RESUMPTION_PSK_STORE_LABEL, group_id)
    }

    fn write_own_leaf_index<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        LeafNodeIndex: traits::LeafNodeIndex<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        own_leaf_index: &LeafNodeIndex,
    ) -> Result<(), Self::Error> {
        self.write_item(OWN_LEAF_NODE_INDEX_LABEL, group_id, own_leaf_index)
    }

    fn own_leaf_index<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        LeafNodeIndex: traits::LeafNodeIndex<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<LeafNodeIndex>, Self::Error> {
        self.read_item(OWN_LEAF_NODE_INDEX_LABEL, group_id)
    }

    fn delete_own_leaf_index<GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete_item(OWN_LEAF_NODE_INDEX_LABEL, group_id)
    }

    fn write_group_epoch_secrets<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        GroupEpochSecrets: traits::GroupEpochSecrets<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        group_epoch_secrets: &GroupEpochSecrets,
    ) -> Result<(), Self::Error> {
        self.write_item(EPOCH_SECRETS_LABEL, group_id, group_epoch_secrets)
    }

    fn group_epoch_secrets<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        GroupEpochSecrets: traits::GroupEpochSecrets<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<GroupEpochSecrets>, Self::Error> {
        self.read_item(EPOCH_SECRETS_LABEL, group_id)
    }

    fn delete_group_epoch_secrets<GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete_item(EPOCH_SECRETS_LABEL, group_id)
    }

    fn write_encryption_key_pair<
        EncryptionKey: traits::EncryptionKey<DIALOG_STORAGE_VERSION>,
        HpkeKeyPair: traits::HpkeKeyPair<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        public_key: &EncryptionKey,
        key_pair: &HpkeKeyPair,
    ) -> Result<(), Self::Error> {
        self.write_item(ENCRYPTION_KEY_PAIR_LABEL, public_key, key_pair)
    }

    fn encryption_key_pair<
        HpkeKeyPair: traits::HpkeKeyPair<DIALOG_STORAGE_VERSION>,
        EncryptionKey: traits::EncryptionKey<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        public_key: &EncryptionKey,
    ) -> Result<Option<HpkeKeyPair>, Self::Error> {
        self.read_item(ENCRYPTION_KEY_PAIR_LABEL, public_key)
    }

    fn delete_encryption_key_pair<
        EncryptionKey: traits::EncryptionKey<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        public_key: &EncryptionKey,
    ) -> Result<(), Self::Error> {
        self.delete_item(ENCRYPTION_KEY_PAIR_LABEL, public_key)
    }

    fn write_encryption_epoch_key_pairs<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        EpochKey: traits::EpochKey<DIALOG_STORAGE_VERSION>,
        HpkeKeyPair: traits::HpkeKeyPair<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        epoch: &EpochKey,
        leaf_index: u32,
        key_pairs: &[HpkeKeyPair],
    ) -> Result<(), Self::Error> {
        let key = (group_id, epoch, leaf_index);
        self.write_item(EPOCH_KEY_PAIRS_LABEL, &key, key_pairs)
    }

    fn encryption_epoch_key_pairs<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        EpochKey: traits::EpochKey<DIALOG_STORAGE_VERSION>,
        HpkeKeyPair: traits::HpkeKeyPair<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        epoch: &EpochKey,
        leaf_index: u32,
    ) -> Result<Vec<HpkeKeyPair>, Self::Error> {
        let key = (group_id, epoch, leaf_index);
        self.read_item(EPOCH_KEY_PAIRS_LABEL, &key).map(|opt| opt.unwrap_or_default())
    }

    fn delete_encryption_epoch_key_pairs<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        EpochKey: traits::EpochKey<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        epoch: &EpochKey,
        leaf_index: u32,
    ) -> Result<(), Self::Error> {
        let key = (group_id, epoch, leaf_index);
        self.delete_item(EPOCH_KEY_PAIRS_LABEL, &key)
    }

    fn write_psk<
        PskId: traits::PskId<DIALOG_STORAGE_VERSION>,
        PskBundle: traits::PskBundle<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        psk_id: &PskId,
        psk: &PskBundle,
    ) -> Result<(), Self::Error> {
        self.write_item(PSK_LABEL, psk_id, psk)
    }

    fn psk<
        PskBundle: traits::PskBundle<DIALOG_STORAGE_VERSION>,
        PskId: traits::PskId<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        psk_id: &PskId,
    ) -> Result<Option<PskBundle>, Self::Error> {
        self.read_item(PSK_LABEL, psk_id)
    }

    fn delete_psk<PskKey: traits::PskId<DIALOG_STORAGE_VERSION>>(
        &self,
        psk_id: &PskKey,
    ) -> Result<(), Self::Error> {
        self.delete_item(PSK_LABEL, psk_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Arc, RwLock};

    /// Simple in-memory backend for testing
    #[derive(Debug, Default)]
    struct TestBackend {
        data: RwLock<HashMap<(String, Vec<u8>), Vec<u8>>>,
    }

    #[derive(Debug, thiserror::Error)]
    #[error("Test backend error: {0}")]
    struct TestBackendError(String);

    impl UnifiedBackend for TestBackend {
        type Error = TestBackendError;

        fn store(&self, namespace: &str, key: &[u8], value: &[u8]) -> Result<(), Self::Error> {
            let mut data = self.data.write().map_err(|_| TestBackendError("Lock poisoned".to_string()))?;
            let composite_key = (namespace.to_string(), key.to_vec());
            data.insert(composite_key, value.to_vec());
            Ok(())
        }

        fn get(&self, namespace: &str, key: &[u8]) -> Result<Option<Vec<u8>>, Self::Error> {
            let data = self.data.read().map_err(|_| TestBackendError("Lock poisoned".to_string()))?;
            let composite_key = (namespace.to_string(), key.to_vec());
            Ok(data.get(&composite_key).cloned())
        }

        fn delete(&self, namespace: &str, key: &[u8]) -> Result<(), Self::Error> {
            let mut data = self.data.write().map_err(|_| TestBackendError("Lock poisoned".to_string()))?;
            let composite_key = (namespace.to_string(), key.to_vec());
            data.remove(&composite_key);
            Ok(())
        }

        fn list_keys(&self, namespace: &str) -> Result<Vec<Vec<u8>>, Self::Error> {
            let data = self.data.read().map_err(|_| TestBackendError("Lock poisoned".to_string()))?;
            let mut keys = Vec::new();
            for ((stored_namespace, key), _) in data.iter() {
                if stored_namespace == namespace {
                    keys.push(key.clone());
                }
            }
            Ok(keys)
        }
    }

    #[test]
    fn test_unified_storage_provider_basic_operations() {
        let backend = Arc::new(TestBackend::default());
        let provider = UnifiedStorageProvider::new(backend);
        
        // Test basic write/read operations with simple data
        let test_key = "test_key";
        let test_value = "test_value";
        
        // Write
        provider.write_item(b"test_label", &test_key, &test_value).unwrap();
        
        // Read
        let result: Option<String> = provider.read_item(b"test_label", &test_key).unwrap();
        assert_eq!(result, Some(test_value.to_string()));
        
        // Test non-existent key
        let missing: Option<String> = provider.read_item(b"test_label", &"missing_key").unwrap();
        assert_eq!(missing, None);
        
        // Delete
        provider.delete_item(b"test_label", &test_key).unwrap();
        let deleted: Option<String> = provider.read_item(b"test_label", &test_key).unwrap();
        assert_eq!(deleted, None);
    }

    #[test]
    fn test_unified_storage_provider_list_operations() {
        let backend = Arc::new(TestBackend::default());
        let provider = UnifiedStorageProvider::new(backend);
        
        let list_key = "list_test";
        
        // Test empty list
        let empty_list: Vec<String> = provider.get_list(b"list_label", &list_key).unwrap();
        assert_eq!(empty_list, Vec::<String>::new());
        
        // Add items to list
        provider.append_to_list(b"list_label", &list_key, &"item1").unwrap();
        provider.append_to_list(b"list_label", &list_key, &"item2").unwrap();
        provider.append_to_list(b"list_label", &list_key, &"item3").unwrap();
        
        // Read list
        let list: Vec<String> = provider.get_list(b"list_label", &list_key).unwrap();
        assert_eq!(list, vec!["item1", "item2", "item3"]);
    }

    #[test]
    fn test_persistent_group_operations() {
        use std::sync::Arc;
        use nostr::Keys;
        use crate::{UnifiedDialogMls, NostrGroupConfigData};
        
        // Create a shared backend that persists across operations
        let backend = Arc::new(TestBackend::default());
        
        // Create a DialogMls instance with persistent storage
        let mls = UnifiedDialogMls::new_with_unified_backend(backend);
        
        // Generate keys and create config (same as failing test)
        let keys = Keys::generate();
        let identity = keys.public_key();
        
        let kp_result = mls.generate_key_package(&identity).unwrap();
        
        let config = NostrGroupConfigData {
            name: "Test Group".to_string(),
            description: "A test group".to_string(),
            admins: vec![identity],
            relays: vec!["wss://relay.example.com".to_string()],
            image_url: None,
            image_key: None,
        };

        // Create group - this stores data in our persistent storage
        let result = mls.create_group(&identity, &kp_result.signature_keypair, &config).unwrap();
        
        // Extract the group ID from the group state JSON
        let group_state_str = String::from_utf8(result.group_state.serialized_group.clone()).unwrap();
        let group_state: serde_json::Value = serde_json::from_str(&group_state_str).unwrap();
        let group_id_hex = group_state["group_id"].as_str().unwrap();
        let group_id_bytes = nostr::util::hex::decode(group_id_hex).unwrap();
        
        // Now try to encrypt a message using the same group
        // This should work because we're using the same persistent storage backend
        let plaintext = b"Hello, persistent group!";
        let encrypt_result = mls.encrypt_message(
            &group_id_bytes,
            &kp_result.signature_keypair,
            plaintext,
        );
        
        // This should succeed now because the group data persists in our UnifiedStorageProvider
        match encrypt_result {
            Ok(encryption) => {
                assert!(!encryption.mls_ciphertext.is_empty());
                assert_eq!(encryption.epoch, 0); // First epoch
                assert_eq!(encryption.exporter_secret.len(), 32);
            }
            Err(e) => {
                panic!("Encryption failed with persistent storage: {:?}", e);
            }
        }
    }
}