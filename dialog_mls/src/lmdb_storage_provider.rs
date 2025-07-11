use openmls_traits::storage::*;
use serde::Serialize;
use std::sync::Arc;

use crate::constants::DIALOG_STORAGE_VERSION;

/// Trait for the LMDB backend operations needed by the storage provider
pub trait LmdbBackend: Send + Sync {
    type Error: std::error::Error + Send + Sync + 'static;
    
    /// Store MLS storage provider data
    fn store_mls_data(&self, key: &[u8], value: &[u8]) -> Result<(), Self::Error>;
    
    /// Get MLS storage provider data
    fn get_mls_data(&self, key: &[u8]) -> Result<Option<Vec<u8>>, Self::Error>;
    
    /// Delete MLS storage provider data
    fn delete_mls_data(&self, key: &[u8]) -> Result<(), Self::Error>;
}

/// LMDB-backed storage provider for OpenMLS
#[derive(Debug)]
pub struct LmdbStorageProvider<B: LmdbBackend> {
    backend: Arc<B>,
}

impl<B: LmdbBackend> LmdbStorageProvider<B> {
    pub fn new(backend: Arc<B>) -> Self {
        Self { backend }
    }

    /// Internal helper to abstract write operations.
    #[inline(always)]
    fn write<const VERSION: u16>(
        &self,
        label: &[u8],
        key: &[u8],
        value: Vec<u8>,
    ) -> Result<(), LmdbStorageError<B::Error>> {
        let storage_key = build_key_from_vec::<VERSION>(label, key.to_vec());
        self.backend.store_mls_data(&storage_key, &value)
            .map_err(LmdbStorageError::Backend)
    }

    fn append<const VERSION: u16>(
        &self,
        label: &[u8],
        key: &[u8],
        value: Vec<u8>,
    ) -> Result<(), LmdbStorageError<B::Error>> {
        let storage_key = build_key_from_vec::<VERSION>(label, key.to_vec());

        // fetch value from db, falling back to an empty list if doesn't exist
        let existing_data = self.backend.get_mls_data(&storage_key)
            .map_err(LmdbStorageError::Backend)?
            .unwrap_or_else(|| b"[]".to_vec());

        // parse old value and push new data
        let mut list: Vec<Vec<u8>> = serde_json::from_slice(&existing_data)
            .map_err(|_| LmdbStorageError::SerializationError)?;
        list.push(value);

        // write back
        let new_data = serde_json::to_vec(&list)
            .map_err(|_| LmdbStorageError::SerializationError)?;
        
        self.backend.store_mls_data(&storage_key, &new_data)
            .map_err(LmdbStorageError::Backend)
    }

    fn remove_item<const VERSION: u16>(
        &self,
        label: &[u8],
        key: &[u8],
        value: Vec<u8>,
    ) -> Result<(), LmdbStorageError<B::Error>> {
        let storage_key = build_key_from_vec::<VERSION>(label, key.to_vec());

        // fetch value from db, falling back to an empty list if doesn't exist
        let existing_data = self.backend.get_mls_data(&storage_key)
            .map_err(LmdbStorageError::Backend)?
            .unwrap_or_else(|| b"[]".to_vec());

        // parse old value, find value to delete and remove it from list
        let mut list: Vec<Vec<u8>> = serde_json::from_slice(&existing_data)
            .map_err(|_| LmdbStorageError::SerializationError)?;
        if let Some(pos) = list.iter().position(|stored_item| stored_item == &value) {
            list.remove(pos);
        }

        // write back
        let new_data = serde_json::to_vec(&list)
            .map_err(|_| LmdbStorageError::SerializationError)?;
        
        self.backend.store_mls_data(&storage_key, &new_data)
            .map_err(LmdbStorageError::Backend)
    }

    /// Internal helper to abstract read operations.
    #[inline(always)]
    fn read<const VERSION: u16, V: Entity<VERSION>>(
        &self,
        label: &[u8],
        key: &[u8],
    ) -> Result<Option<V>, LmdbStorageError<B::Error>> {
        let storage_key = build_key_from_vec::<VERSION>(label, key.to_vec());

        match self.backend.get_mls_data(&storage_key).map_err(LmdbStorageError::Backend)? {
            Some(value) => {
                let entity = serde_json::from_slice(&value)
                    .map_err(|_| LmdbStorageError::SerializationError)?;
                Ok(Some(entity))
            }
            None => Ok(None),
        }
    }

    /// Internal helper to abstract read list operations.
    #[inline(always)]
    fn read_list<const VERSION: u16, V: Entity<VERSION>>(
        &self,
        label: &[u8],
        key: &[u8],
    ) -> Result<Vec<V>, LmdbStorageError<B::Error>> {
        let mut storage_key = label.to_vec();
        storage_key.extend_from_slice(key);
        storage_key.extend_from_slice(&u16::to_be_bytes(VERSION));

        let value: Vec<Vec<u8>> = match self.backend.get_mls_data(&storage_key).map_err(LmdbStorageError::Backend)? {
            Some(list_bytes) => serde_json::from_slice(&list_bytes)
                .map_err(|_| LmdbStorageError::SerializationError)?,
            None => vec![],
        };

        value
            .iter()
            .map(|value_bytes| serde_json::from_slice(value_bytes))
            .collect::<Result<Vec<V>, _>>()
            .map_err(|_| LmdbStorageError::SerializationError)
    }

    /// Internal helper to abstract delete operations.
    #[inline(always)]
    fn delete<const VERSION: u16>(
        &self,
        label: &[u8],
        key: &[u8],
    ) -> Result<(), LmdbStorageError<B::Error>> {
        let mut storage_key = label.to_vec();
        storage_key.extend_from_slice(key);
        storage_key.extend_from_slice(&u16::to_be_bytes(VERSION));

        self.backend.delete_mls_data(&storage_key)
            .map_err(LmdbStorageError::Backend)
    }
}

/// Errors thrown by the LMDB storage provider.
#[derive(thiserror::Error, Debug)]
pub enum LmdbStorageError<E: std::error::Error> {
    #[error("The key store does not allow storing serialized values.")]
    UnsupportedValueTypeBytes,
    #[error("Updating is not supported by this key store.")]
    UnsupportedMethod,
    #[error("Error serializing value.")]
    SerializationError,
    #[error("LMDB backend error: {0}")]
    Backend(#[source] E),
}

impl<E: std::error::Error> From<serde_json::Error> for LmdbStorageError<E> {
    fn from(_: serde_json::Error) -> Self {
        Self::SerializationError
    }
}

// Label constants copied from MemoryStorage
const KEY_PACKAGE_LABEL: &[u8] = b"KeyPackage";
const PSK_LABEL: &[u8] = b"Psk";
const ENCRYPTION_KEY_PAIR_LABEL: &[u8] = b"EncryptionKeyPair";
const SIGNATURE_KEY_PAIR_LABEL: &[u8] = b"SignatureKeyPair";
const EPOCH_KEY_PAIRS_LABEL: &[u8] = b"EpochKeyPairs";

// related to PublicGroup
const TREE_LABEL: &[u8] = b"Tree";
const GROUP_CONTEXT_LABEL: &[u8] = b"GroupContext";
const INTERIM_TRANSCRIPT_HASH_LABEL: &[u8] = b"InterimTranscriptHash";
const CONFIRMATION_TAG_LABEL: &[u8] = b"ConfirmationTag";

// related to MlsGroup
const JOIN_CONFIG_LABEL: &[u8] = b"MlsGroupJoinConfig";
const OWN_LEAF_NODES_LABEL: &[u8] = b"OwnLeafNodes";
const GROUP_STATE_LABEL: &[u8] = b"GroupState";
const QUEUED_PROPOSAL_LABEL: &[u8] = b"QueuedProposal";
const PROPOSAL_QUEUE_REFS_LABEL: &[u8] = b"ProposalQueueRefs";
const OWN_LEAF_NODE_INDEX_LABEL: &[u8] = b"OwnLeafNodeIndex";
const EPOCH_SECRETS_LABEL: &[u8] = b"EpochSecrets";
const RESUMPTION_PSK_STORE_LABEL: &[u8] = b"ResumptionPsk";
const MESSAGE_SECRETS_LABEL: &[u8] = b"MessageSecrets";

/// Build a key with version and label.
fn build_key_from_vec<const V: u16>(label: &[u8], key: Vec<u8>) -> Vec<u8> {
    let mut key_out = label.to_vec();
    key_out.extend_from_slice(&key);
    key_out.extend_from_slice(&u16::to_be_bytes(V));
    key_out
}

/// Build a key with version and label.
fn build_key<const V: u16, K: Serialize>(label: &[u8], key: K) -> Vec<u8> {
    build_key_from_vec::<V>(label, serde_json::to_vec(&key).unwrap())
}

fn epoch_key_pairs_id<E: std::error::Error>(
    group_id: &impl traits::GroupId<DIALOG_STORAGE_VERSION>,
    epoch: &impl traits::EpochKey<DIALOG_STORAGE_VERSION>,
    leaf_index: u32,
) -> Result<Vec<u8>, LmdbStorageError<E>> {
    let mut key = serde_json::to_vec(group_id)?;
    key.extend_from_slice(&serde_json::to_vec(epoch)?);
    key.extend_from_slice(&serde_json::to_vec(&leaf_index)?);
    Ok(key)
}

impl<B: LmdbBackend> StorageProvider<DIALOG_STORAGE_VERSION> for LmdbStorageProvider<B> {
    type Error = LmdbStorageError<B::Error>;

    // ============================================================================
    // Core Group Configuration Methods
    // ============================================================================

    fn write_mls_join_config<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        MlsGroupJoinConfig: traits::MlsGroupJoinConfig<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        config: &MlsGroupJoinConfig,
    ) -> Result<(), Self::Error> {
        let key = serde_json::to_vec(group_id)?;
        let value = serde_json::to_vec(config)?;
        self.write::<DIALOG_STORAGE_VERSION>(JOIN_CONFIG_LABEL, &key, value)
    }

    fn mls_group_join_config<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        MlsGroupJoinConfig: traits::MlsGroupJoinConfig<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<MlsGroupJoinConfig>, Self::Error> {
        self.read(JOIN_CONFIG_LABEL, &serde_json::to_vec(group_id)?)
    }

    // ============================================================================
    // Group State Methods
    // ============================================================================

    fn write_group_state<
        GroupState: traits::GroupState<DIALOG_STORAGE_VERSION>,
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        group_state: &GroupState,
    ) -> Result<(), Self::Error> {
        self.write::<DIALOG_STORAGE_VERSION>(
            GROUP_STATE_LABEL,
            &serde_json::to_vec(group_id)?,
            serde_json::to_vec(group_state)?,
        )
    }

    fn group_state<
        GroupState: traits::GroupState<DIALOG_STORAGE_VERSION>,
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<GroupState>, Self::Error> {
        self.read(GROUP_STATE_LABEL, &serde_json::to_vec(group_id)?)
    }

    // ============================================================================
    // Own Leaf Node Methods
    // ============================================================================

    fn append_own_leaf_node<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        LeafNode: traits::LeafNode<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        leaf_node: &LeafNode,
    ) -> Result<(), Self::Error> {
        let key = serde_json::to_vec(group_id)?;
        let value = serde_json::to_vec(leaf_node)?;
        self.append::<DIALOG_STORAGE_VERSION>(OWN_LEAF_NODES_LABEL, &key, value)
    }

    fn own_leaf_nodes<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        LeafNode: traits::LeafNode<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Vec<LeafNode>, Self::Error> {
        self.read_list(OWN_LEAF_NODES_LABEL, &serde_json::to_vec(group_id)?)
    }

    // ============================================================================
    // Own Leaf Index Methods
    // ============================================================================

    fn write_own_leaf_index<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        LeafNodeIndex: traits::LeafNodeIndex<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        own_leaf_index: &LeafNodeIndex,
    ) -> Result<(), Self::Error> {
        self.write::<DIALOG_STORAGE_VERSION>(
            OWN_LEAF_NODE_INDEX_LABEL,
            &serde_json::to_vec(group_id)?,
            serde_json::to_vec(own_leaf_index)?,
        )
    }

    fn own_leaf_index<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        LeafNodeIndex: traits::LeafNodeIndex<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<LeafNodeIndex>, Self::Error> {
        self.read(OWN_LEAF_NODE_INDEX_LABEL, &serde_json::to_vec(group_id)?)
    }

    // ============================================================================
    // Group Epoch Secrets Methods
    // ============================================================================

    fn write_group_epoch_secrets<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        GroupEpochSecrets: traits::GroupEpochSecrets<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        group_epoch_secrets: &GroupEpochSecrets,
    ) -> Result<(), Self::Error> {
        self.write::<DIALOG_STORAGE_VERSION>(
            EPOCH_SECRETS_LABEL,
            &serde_json::to_vec(group_id)?,
            serde_json::to_vec(group_epoch_secrets)?,
        )
    }

    fn group_epoch_secrets<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        GroupEpochSecrets: traits::GroupEpochSecrets<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<GroupEpochSecrets>, Self::Error> {
        self.read(EPOCH_SECRETS_LABEL, &serde_json::to_vec(group_id)?)
    }

    // ============================================================================
    // Message Secrets Methods
    // ============================================================================

    fn write_message_secrets<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        MessageSecrets: traits::MessageSecrets<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        message_secrets: &MessageSecrets,
    ) -> Result<(), Self::Error> {
        self.write::<DIALOG_STORAGE_VERSION>(
            MESSAGE_SECRETS_LABEL,
            &serde_json::to_vec(group_id)?,
            serde_json::to_vec(message_secrets)?,
        )
    }

    fn message_secrets<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        MessageSecrets: traits::MessageSecrets<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<MessageSecrets>, Self::Error> {
        self.read(MESSAGE_SECRETS_LABEL, &serde_json::to_vec(group_id)?)
    }

    // ============================================================================
    // Resumption PSK Store Methods
    // ============================================================================

    fn write_resumption_psk_store<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        ResumptionPskStore: traits::ResumptionPskStore<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        resumption_psk_store: &ResumptionPskStore,
    ) -> Result<(), Self::Error> {
        self.write::<DIALOG_STORAGE_VERSION>(
            RESUMPTION_PSK_STORE_LABEL,
            &serde_json::to_vec(group_id)?,
            serde_json::to_vec(resumption_psk_store)?,
        )
    }

    fn resumption_psk_store<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        ResumptionPskStore: traits::ResumptionPskStore<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<ResumptionPskStore>, Self::Error> {
        self.read(RESUMPTION_PSK_STORE_LABEL, &serde_json::to_vec(group_id)?)
    }

    // ============================================================================
    // Tree and Context Methods (for PublicGroup)
    // ============================================================================

    fn write_tree<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        TreeSync: traits::TreeSync<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        tree: &TreeSync,
    ) -> Result<(), Self::Error> {
        self.write::<DIALOG_STORAGE_VERSION>(
            TREE_LABEL,
            &serde_json::to_vec(group_id)?,
            serde_json::to_vec(tree)?,
        )
    }

    fn tree<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        TreeSync: traits::TreeSync<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<TreeSync>, Self::Error> {
        self.read(TREE_LABEL, &serde_json::to_vec(group_id)?)
    }

    fn write_context<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        GroupContext: traits::GroupContext<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        group_context: &GroupContext,
    ) -> Result<(), Self::Error> {
        let storage_key = build_key::<DIALOG_STORAGE_VERSION, &GroupId>(GROUP_CONTEXT_LABEL, group_id);
        let value = serde_json::to_vec(group_context)?;
        self.backend.store_mls_data(&storage_key, &value)
            .map_err(LmdbStorageError::Backend)
    }

    fn group_context<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        GroupContext: traits::GroupContext<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<GroupContext>, Self::Error> {
        let storage_key = build_key::<DIALOG_STORAGE_VERSION, &GroupId>(GROUP_CONTEXT_LABEL, group_id);
        
        match self.backend.get_mls_data(&storage_key).map_err(LmdbStorageError::Backend)? {
            Some(value) => {
                let context = serde_json::from_slice(&value)
                    .map_err(|_| LmdbStorageError::SerializationError)?;
                Ok(Some(context))
            }
            None => Ok(None),
        }
    }

    fn write_interim_transcript_hash<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        InterimTranscriptHash: traits::InterimTranscriptHash<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        interim_transcript_hash: &InterimTranscriptHash,
    ) -> Result<(), Self::Error> {
        let storage_key = build_key::<DIALOG_STORAGE_VERSION, &GroupId>(INTERIM_TRANSCRIPT_HASH_LABEL, group_id);
        let value = serde_json::to_vec(interim_transcript_hash)?;
        self.backend.store_mls_data(&storage_key, &value)
            .map_err(LmdbStorageError::Backend)
    }

    fn interim_transcript_hash<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        InterimTranscriptHash: traits::InterimTranscriptHash<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<InterimTranscriptHash>, Self::Error> {
        let storage_key = build_key::<DIALOG_STORAGE_VERSION, &GroupId>(INTERIM_TRANSCRIPT_HASH_LABEL, group_id);
        
        match self.backend.get_mls_data(&storage_key).map_err(LmdbStorageError::Backend)? {
            Some(value) => {
                let hash = serde_json::from_slice(&value)
                    .map_err(|_| LmdbStorageError::SerializationError)?;
                Ok(Some(hash))
            }
            None => Ok(None),
        }
    }

    fn write_confirmation_tag<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        ConfirmationTag: traits::ConfirmationTag<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        confirmation_tag: &ConfirmationTag,
    ) -> Result<(), Self::Error> {
        let storage_key = build_key::<DIALOG_STORAGE_VERSION, &GroupId>(CONFIRMATION_TAG_LABEL, group_id);
        let value = serde_json::to_vec(confirmation_tag)?;
        self.backend.store_mls_data(&storage_key, &value)
            .map_err(LmdbStorageError::Backend)
    }

    fn confirmation_tag<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        ConfirmationTag: traits::ConfirmationTag<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<ConfirmationTag>, Self::Error> {
        let storage_key = build_key::<DIALOG_STORAGE_VERSION, &GroupId>(CONFIRMATION_TAG_LABEL, group_id);
        
        match self.backend.get_mls_data(&storage_key).map_err(LmdbStorageError::Backend)? {
            Some(value) => {
                let tag = serde_json::from_slice(&value)
                    .map_err(|_| LmdbStorageError::SerializationError)?;
                Ok(Some(tag))
            }
            None => Ok(None),
        }
    }

    // ============================================================================
    // Proposal Queue Methods
    // ============================================================================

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
        // write proposal to key (group_id, proposal_ref)
        let key = serde_json::to_vec(&(group_id, proposal_ref))?;
        let value = serde_json::to_vec(proposal)?;
        self.write::<DIALOG_STORAGE_VERSION>(QUEUED_PROPOSAL_LABEL, &key, value)?;

        // update proposal list for group_id
        let key = serde_json::to_vec(group_id)?;
        let value = serde_json::to_vec(proposal_ref)?;
        self.append::<DIALOG_STORAGE_VERSION>(PROPOSAL_QUEUE_REFS_LABEL, &key, value)?;

        Ok(())
    }

    fn queued_proposal_refs<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        ProposalRef: traits::ProposalRef<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Vec<ProposalRef>, Self::Error> {
        self.read_list(PROPOSAL_QUEUE_REFS_LABEL, &serde_json::to_vec(group_id)?)
    }

    fn queued_proposals<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        ProposalRef: traits::ProposalRef<DIALOG_STORAGE_VERSION>,
        QueuedProposal: traits::QueuedProposal<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Vec<(ProposalRef, QueuedProposal)>, Self::Error> {
        let refs: Vec<ProposalRef> =
            self.read_list(PROPOSAL_QUEUE_REFS_LABEL, &serde_json::to_vec(group_id)?)?;

        refs.into_iter()
            .map(|proposal_ref| -> Result<_, _> {
                let key = (group_id, &proposal_ref);
                let key = serde_json::to_vec(&key)?;

                let proposal = self.read(QUEUED_PROPOSAL_LABEL, &key)?.unwrap();
                Ok((proposal_ref, proposal))
            })
            .collect::<Result<Vec<_>, _>>()
    }

    fn remove_proposal<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        ProposalRef: traits::ProposalRef<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        proposal_ref: &ProposalRef,
    ) -> Result<(), Self::Error> {
        let key = serde_json::to_vec(group_id)?;
        let value = serde_json::to_vec(proposal_ref)?;

        self.remove_item::<DIALOG_STORAGE_VERSION>(PROPOSAL_QUEUE_REFS_LABEL, &key, value)?;

        let key = serde_json::to_vec(&(group_id, proposal_ref))?;
        self.delete::<DIALOG_STORAGE_VERSION>(QUEUED_PROPOSAL_LABEL, &key)
    }

    fn clear_proposal_queue<
        GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>,
        ProposalRef: traits::ProposalRef<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        // Get all proposal refs for this group.
        let proposal_refs: Vec<ProposalRef> =
            self.read_list(PROPOSAL_QUEUE_REFS_LABEL, &serde_json::to_vec(group_id)?)?;
        
        for proposal_ref in proposal_refs {
            // Delete all proposals.
            let key = serde_json::to_vec(&(group_id, proposal_ref))?;
            self.delete::<DIALOG_STORAGE_VERSION>(QUEUED_PROPOSAL_LABEL, &key)?;
        }

        // Delete the proposal refs from the store.
        let key = build_key::<DIALOG_STORAGE_VERSION, &GroupId>(PROPOSAL_QUEUE_REFS_LABEL, group_id);
        self.backend.delete_mls_data(&key)
            .map_err(LmdbStorageError::Backend)
    }

    // ============================================================================
    // Key Management Methods
    // ============================================================================

    fn write_signature_key_pair<
        SignaturePublicKey: traits::SignaturePublicKey<DIALOG_STORAGE_VERSION>,
        SignatureKeyPair: traits::SignatureKeyPair<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        public_key: &SignaturePublicKey,
        signature_key_pair: &SignatureKeyPair,
    ) -> Result<(), Self::Error> {
        let storage_key =
            build_key::<DIALOG_STORAGE_VERSION, &SignaturePublicKey>(SIGNATURE_KEY_PAIR_LABEL, public_key);
        let value = serde_json::to_vec(signature_key_pair)?;
        self.backend.store_mls_data(&storage_key, &value)
            .map_err(LmdbStorageError::Backend)
    }

    fn signature_key_pair<
        SignaturePublicKey: traits::SignaturePublicKey<DIALOG_STORAGE_VERSION>,
        SignatureKeyPair: traits::SignatureKeyPair<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        public_key: &SignaturePublicKey,
    ) -> Result<Option<SignatureKeyPair>, Self::Error> {
        let storage_key =
            build_key::<DIALOG_STORAGE_VERSION, &SignaturePublicKey>(SIGNATURE_KEY_PAIR_LABEL, public_key);

        match self.backend.get_mls_data(&storage_key).map_err(LmdbStorageError::Backend)? {
            Some(value) => {
                let key_pair = serde_json::from_slice(&value)
                    .map_err(|_| LmdbStorageError::SerializationError)?;
                Ok(Some(key_pair))
            }
            None => Ok(None),
        }
    }

    fn write_encryption_key_pair<
        EncryptionKey: traits::EncryptionKey<DIALOG_STORAGE_VERSION>,
        HpkeKeyPair: traits::HpkeKeyPair<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        public_key: &EncryptionKey,
        key_pair: &HpkeKeyPair,
    ) -> Result<(), Self::Error> {
        self.write::<DIALOG_STORAGE_VERSION>(
            ENCRYPTION_KEY_PAIR_LABEL,
            &serde_json::to_vec(public_key)?,
            serde_json::to_vec(key_pair)?,
        )
    }

    fn encryption_key_pair<
        HpkeKeyPair: traits::HpkeKeyPair<DIALOG_STORAGE_VERSION>,
        EncryptionKey: traits::EncryptionKey<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        public_key: &EncryptionKey,
    ) -> Result<Option<HpkeKeyPair>, Self::Error> {
        self.read(
            ENCRYPTION_KEY_PAIR_LABEL,
            &serde_json::to_vec(public_key)?,
        )
    }

    fn write_key_package<
        HashReference: traits::HashReference<DIALOG_STORAGE_VERSION>,
        KeyPackage: traits::KeyPackage<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        hash_ref: &HashReference,
        key_package: &KeyPackage,
    ) -> Result<(), Self::Error> {
        let key = serde_json::to_vec(hash_ref)?;
        let value = serde_json::to_vec(key_package)?;
        self.write::<DIALOG_STORAGE_VERSION>(KEY_PACKAGE_LABEL, &key, value)
    }

    fn key_package<
        KeyPackageRef: traits::HashReference<DIALOG_STORAGE_VERSION>,
        KeyPackage: traits::KeyPackage<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        hash_ref: &KeyPackageRef,
    ) -> Result<Option<KeyPackage>, Self::Error> {
        let key = serde_json::to_vec(hash_ref)?;
        self.read(KEY_PACKAGE_LABEL, &key)
    }

    fn write_psk<
        PskId: traits::PskId<DIALOG_STORAGE_VERSION>,
        PskBundle: traits::PskBundle<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        psk_id: &PskId,
        psk: &PskBundle,
    ) -> Result<(), Self::Error> {
        self.write::<DIALOG_STORAGE_VERSION>(
            PSK_LABEL,
            &serde_json::to_vec(psk_id)?,
            serde_json::to_vec(psk)?,
        )
    }

    fn psk<PskBundle: traits::PskBundle<DIALOG_STORAGE_VERSION>, PskId: traits::PskId<DIALOG_STORAGE_VERSION>>(
        &self,
        psk_id: &PskId,
    ) -> Result<Option<PskBundle>, Self::Error> {
        self.read(PSK_LABEL, &serde_json::to_vec(psk_id)?)
    }

    // ============================================================================
    // Deletion Methods (Most Critical Ones)
    // ============================================================================

    fn delete_group_state<GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete::<DIALOG_STORAGE_VERSION>(GROUP_STATE_LABEL, &serde_json::to_vec(group_id)?)
    }

    fn delete_signature_key_pair<
        SignaturePublicKey: traits::SignaturePublicKey<DIALOG_STORAGE_VERSION>,
    >(
        &self,
        public_key: &SignaturePublicKey,
    ) -> Result<(), Self::Error> {
        self.delete::<DIALOG_STORAGE_VERSION>(
            SIGNATURE_KEY_PAIR_LABEL,
            &serde_json::to_vec(public_key)?,
        )
    }

    fn delete_encryption_key_pair<EncryptionKey: traits::EncryptionKey<DIALOG_STORAGE_VERSION>>(
        &self,
        public_key: &EncryptionKey,
    ) -> Result<(), Self::Error> {
        self.delete::<DIALOG_STORAGE_VERSION>(
            ENCRYPTION_KEY_PAIR_LABEL,
            &serde_json::to_vec(public_key)?,
        )
    }

    fn delete_key_package<KeyPackageRef: traits::HashReference<DIALOG_STORAGE_VERSION>>(
        &self,
        hash_ref: &KeyPackageRef,
    ) -> Result<(), Self::Error> {
        self.delete::<DIALOG_STORAGE_VERSION>(KEY_PACKAGE_LABEL, &serde_json::to_vec(hash_ref)?)
    }

    fn delete_psk<PskKey: traits::PskId<DIALOG_STORAGE_VERSION>>(
        &self,
        psk_id: &PskKey,
    ) -> Result<(), Self::Error> {
        self.delete::<DIALOG_STORAGE_VERSION>(PSK_LABEL, &serde_json::to_vec(psk_id)?)
    }

    fn delete_own_leaf_index<GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete::<DIALOG_STORAGE_VERSION>(OWN_LEAF_NODE_INDEX_LABEL, &serde_json::to_vec(group_id)?)
    }

    fn delete_group_epoch_secrets<GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete::<DIALOG_STORAGE_VERSION>(EPOCH_SECRETS_LABEL, &serde_json::to_vec(group_id)?)
    }

    fn delete_message_secrets<GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete::<DIALOG_STORAGE_VERSION>(MESSAGE_SECRETS_LABEL, &serde_json::to_vec(group_id)?)
    }

    fn delete_all_resumption_psk_secrets<GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete::<DIALOG_STORAGE_VERSION>(RESUMPTION_PSK_STORE_LABEL, &serde_json::to_vec(group_id)?)
    }

    fn delete_group_config<GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete::<DIALOG_STORAGE_VERSION>(JOIN_CONFIG_LABEL, &serde_json::to_vec(group_id)?)
    }

    fn delete_own_leaf_nodes<GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete::<DIALOG_STORAGE_VERSION>(OWN_LEAF_NODES_LABEL, &serde_json::to_vec(group_id)?)
    }

    fn delete_tree<GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete::<DIALOG_STORAGE_VERSION>(TREE_LABEL, &serde_json::to_vec(group_id)?)
    }

    fn delete_confirmation_tag<GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete::<DIALOG_STORAGE_VERSION>(
            CONFIRMATION_TAG_LABEL,
            &serde_json::to_vec(group_id)?,
        )
    }

    fn delete_context<GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete::<DIALOG_STORAGE_VERSION>(GROUP_CONTEXT_LABEL, &serde_json::to_vec(group_id)?)
    }

    fn delete_interim_transcript_hash<GroupId: traits::GroupId<DIALOG_STORAGE_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete::<DIALOG_STORAGE_VERSION>(
            INTERIM_TRANSCRIPT_HASH_LABEL,
            &serde_json::to_vec(group_id)?,
        )
    }

    // ============================================================================
    // Epoch Key Pairs Methods (Critical for advanced features)
    // ============================================================================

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
        let key = epoch_key_pairs_id(group_id, epoch, leaf_index)?;
        let value = serde_json::to_vec(key_pairs)?;
        self.write::<DIALOG_STORAGE_VERSION>(EPOCH_KEY_PAIRS_LABEL, &key, value)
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
        let key = epoch_key_pairs_id(group_id, epoch, leaf_index)?;
        let storage_key = build_key_from_vec::<DIALOG_STORAGE_VERSION>(EPOCH_KEY_PAIRS_LABEL, key);

        match self.backend.get_mls_data(&storage_key).map_err(LmdbStorageError::Backend)? {
            Some(value) => {
                let key_pairs = serde_json::from_slice(&value)
                    .map_err(|_| LmdbStorageError::SerializationError)?;
                Ok(key_pairs)
            }
            None => Ok(vec![]),
        }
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
        let key = epoch_key_pairs_id(group_id, epoch, leaf_index)?;
        self.delete::<DIALOG_STORAGE_VERSION>(EPOCH_KEY_PAIRS_LABEL, &key)
    }
}