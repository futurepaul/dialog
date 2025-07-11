# Implement MLS StorageProvider Trait Plan

## Problem Statement

Same as the MemoryStorage persistence plan: MLS groups created in one CLI session are not found in subsequent sessions because we're using ephemeral MemoryStorage.

## Solution: Implement StorageProvider Trait with LMDB Backend

Instead of persisting MemoryStorage, implement a proper `StorageProvider` trait that directly stores MLS data structures in LMDB. This is the "canonical" OpenMLS approach.

## Why This Approach

✅ **Proper**: Uses OpenMLS as intended with persistent StorageProvider  
✅ **Performance**: Direct LMDB access, no serialization overhead  
✅ **Granular**: Store/retrieve individual MLS components  
✅ **Official**: How OpenMLS is designed to be used  
✅ **Future-proof**: Won't break with OpenMLS updates  

❌ **Complex**: ~50 methods to implement in StorageProvider trait  
❌ **Development time**: Significant implementation effort  
❌ **Testing**: Need to verify all storage operations work correctly  

## Investigation: What We Need to Implement

From `vendor/openmls/traits/src/storage.rs`, the StorageProvider trait has these categories:

### Core Storage Methods (Required for MlsGroup::load())
```rust
// Group configuration
fn write_mls_join_config<GroupId, MlsGroupJoinConfig>(...) -> Result<(), Self::Error>;
fn mls_group_join_config<GroupId>(...) -> Result<Option<MlsGroupJoinConfig>, Self::Error>;

// Group state  
fn write_group_state<GroupState, GroupId>(...) -> Result<(), Self::Error>;
fn group_state<GroupId>(...) -> Result<Option<GroupState>, Self::Error>;

// Own leaf nodes
fn append_own_leaf_node<GroupId, LeafNode>(...) -> Result<(), Self::Error>;
fn own_leaf_nodes<GroupId>(...) -> Result<Vec<LeafNode>, Self::Error>;

// Own leaf index
fn write_own_leaf_index<GroupId, LeafNodeIndex>(...) -> Result<(), Self::Error>;
fn own_leaf_index<GroupId>(...) -> Result<Option<LeafNodeIndex>, Self::Error>;

// Group epoch secrets
fn write_group_epoch_secrets<GroupId, GroupEpochSecrets>(...) -> Result<(), Self::Error>;
fn group_epoch_secrets<GroupId>(...) -> Result<Option<GroupEpochSecrets>, Self::Error>;

// Message secrets
fn write_message_secrets<GroupId, MessageSecrets>(...) -> Result<(), Self::Error>;
fn message_secrets<GroupId>(...) -> Result<Option<MessageSecrets>, Self::Error>;

// Resumption PSK store
fn write_resumption_psk_store<GroupId, ResumptionPskStore>(...) -> Result<(), Self::Error>;
fn resumption_psk_store<GroupId>(...) -> Result<Option<ResumptionPskStore>, Self::Error>;

// Tree and context (for PublicGroup)
fn write_tree<GroupId, TreeSync>(...) -> Result<(), Self::Error>;
fn write_context<GroupId, GroupContext>(...) -> Result<(), Self::Error>;
fn write_interim_transcript_hash<GroupId, InterimTranscriptHash>(...) -> Result<(), Self::Error>;
fn write_confirmation_tag<GroupId, ConfirmationTag>(...) -> Result<(), Self::Error>;

// Getters for PublicGroup::load()
fn tree<GroupId>(...) -> Result<Option<TreeSync>, Self::Error>;
fn group_context<GroupId>(...) -> Result<Option<GroupContext>, Self::Error>;
fn interim_transcript_hash<GroupId>(...) -> Result<Option<InterimTranscriptHash>, Self::Error>;
fn confirmation_tag<GroupId>(...) -> Result<Option<ConfirmationTag>, Self::Error>;
```

### Proposal Queue Methods
```rust
fn queue_proposal<GroupId, ProposalRef, QueuedProposal>(...) -> Result<(), Self::Error>;
fn queued_proposal<GroupId, ProposalRef>(...) -> Result<Option<QueuedProposal>, Self::Error>;
fn remove_proposal<GroupId, ProposalRef>(...) -> Result<(), Self::Error>;
fn queued_proposals<GroupId>(...) -> Result<Vec<(ProposalRef, QueuedProposal)>, Self::Error>;
fn clear_proposal_queue<GroupId, ProposalRef>(...) -> Result<(), Self::Error>;
```

### Key Management Methods
```rust
// Signature key pairs
fn write_signature_key_pair<SignaturePublicKey, SignatureKeyPair>(...) -> Result<(), Self::Error>;
fn signature_key_pair<SignaturePublicKey>(...) -> Result<Option<SignatureKeyPair>, Self::Error>;
fn delete_signature_key_pair<SignaturePublicKey>(...) -> Result<(), Self::Error>;

// Encryption key pairs  
fn write_encryption_key_pair<EncryptionKey, HpkeKeyPair>(...) -> Result<(), Self::Error>;
fn encryption_key_pair<EncryptionKey>(...) -> Result<Option<HpkeKeyPair>, Self::Error>;
fn delete_encryption_key_pair<EncryptionKey>(...) -> Result<(), Self::Error>;

// PSK bundles
fn write_psk_bundle<PskId, PskBundle>(...) -> Result<(), Self::Error>;
fn psk_bundle<PskId>(...) -> Result<Option<PskBundle>, Self::Error>;
fn delete_psk_bundle<PskId>(...) -> Result<(), Self::Error>;

// Key packages
fn write_key_package<HashReference, KeyPackage>(...) -> Result<(), Self::Error>;
fn key_package<HashReference>(...) -> Result<Option<KeyPackage>, Self::Error>;
fn delete_key_package<HashReference>(...) -> Result<(), Self::Error>;
```

### Deletion Methods
```rust
fn delete_own_leaf_index<GroupId>(...) -> Result<(), Self::Error>;
fn delete_group_epoch_secrets<GroupId>(...) -> Result<(), Self::Error>;
fn delete_message_secrets<GroupId>(...) -> Result<(), Self::Error>;
fn delete_all_resumption_psk_secrets<GroupId>(...) -> Result<(), Self::Error>;
fn delete_group_config<GroupId>(...) -> Result<(), Self::Error>;
fn delete_own_leaf_nodes<GroupId>(...) -> Result<(), Self::Error>;
fn delete_group_state<GroupId>(...) -> Result<(), Self::Error>;
fn delete_tree<GroupId>(...) -> Result<(), Self::Error>;
fn delete_confirmation_tag<GroupId>(...) -> Result<(), Self::Error>;
fn delete_context<GroupId>(...) -> Result<(), Self::Error>;
fn delete_interim_transcript_hash<GroupId>(...) -> Result<(), Self::Error>;
```

## Implementation Strategy: Copy from MemoryStorage

From `vendor/openmls/memory_storage/src/lib.rs`, we can see the pattern:

### MemoryStorage Structure
```rust
#[derive(Debug, Default)]
pub struct MemoryStorage {
    pub values: RwLock<HashMap<Vec<u8>, Vec<u8>>>,
}

impl MemoryStorage {
    #[inline(always)]
    fn write<const VERSION: u16>(&self, label: &[u8], key: &[u8], value: Vec<u8>) -> Result<(), Error> {
        let mut values = self.values.write().unwrap();
        let storage_key = build_key_from_vec::<VERSION>(label, key.to_vec());
        values.insert(storage_key, value);
        Ok(())
    }

    #[inline(always)]
    fn read<const VERSION: u16>(&self, label: &[u8], key: &[u8]) -> Option<Vec<u8>> {
        let values = self.values.read().unwrap();
        let storage_key = build_key_from_vec::<VERSION>(label, key.to_vec());
        values.get(&storage_key).cloned()
    }

    #[inline(always)]
    fn delete_key<const VERSION: u16>(&self, label: &[u8], key: &[u8]) -> Result<(), Error> {
        let mut values = self.values.write().unwrap();
        let storage_key = build_key_from_vec::<VERSION>(label, key.to_vec());
        values.remove(&storage_key);
        Ok(())
    }
}
```

### Key Generation Pattern
```rust
fn build_key_from_vec<const VERSION: u16>(label: &[u8], key: Vec<u8>) -> Vec<u8> {
    let mut storage_key = Vec::new();
    storage_key.extend_from_slice(&VERSION.to_be_bytes());
    storage_key.extend_from_slice(label);
    storage_key.extend(key);
    storage_key
}
```

### Example StorageProvider Implementation
```rust
impl<const VERSION: u16> StorageProvider<VERSION> for MemoryStorage {
    type Error = Error;

    fn write_mls_join_config<
        GroupId: traits::GroupId<VERSION>,
        MlsGroupJoinConfig: traits::MlsGroupJoinConfig<VERSION>,
    >(&self, group_id: &GroupId, config: &MlsGroupJoinConfig) -> Result<(), Self::Error> {
        let label = MLS_GROUP_JOIN_CONFIG_LABEL;
        let key = group_id.tls_serialize_detached()?;
        let value = config.tls_serialize_detached()?;
        self.write::<VERSION>(label, &key, value)
    }

    fn mls_group_join_config<GroupId: traits::GroupId<VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<MlsGroupJoinConfig>, Self::Error> {
        let label = MLS_GROUP_JOIN_CONFIG_LABEL;
        let key = group_id.tls_serialize_detached()?;
        self.read::<VERSION>(label, &key)
            .map(|bytes| MlsGroupJoinConfig::tls_deserialize(&mut bytes.as_slice()))
            .transpose()
            .map_err(Error::from)
    }
}
```

## Our Implementation Plan

### Phase 1: Create LmdbStorageProvider Structure

```rust
// In dialog_mls/src/lmdb_storage_provider.rs

use openmls_traits::storage::*;
use crate::unified_store::LmdbBackend;
use std::sync::Arc;

#[derive(Debug)]
pub struct LmdbStorageProvider {
    backend: Arc<LmdbBackend>,
}

impl LmdbStorageProvider {
    pub fn new(backend: Arc<LmdbBackend>) -> Self {
        Self { backend }
    }

    // Copy the helper methods from MemoryStorage
    #[inline(always)]
    fn write<const VERSION: u16>(&self, label: &[u8], key: &[u8], value: Vec<u8>) -> Result<(), LmdbError> {
        let storage_key = build_key_from_vec::<VERSION>(label, key.to_vec());
        self.backend.store_mls_data(&storage_key, &value)
    }

    #[inline(always)]
    fn read<const VERSION: u16>(&self, label: &[u8], key: &[u8]) -> Result<Option<Vec<u8>>, LmdbError> {
        let storage_key = build_key_from_vec::<VERSION>(label, key.to_vec());
        self.backend.get_mls_data(&storage_key)
    }

    #[inline(always)]
    fn delete_key<const VERSION: u16>(&self, label: &[u8], key: &[u8]) -> Result<(), LmdbError> {
        let storage_key = build_key_from_vec::<VERSION>(label, key.to_vec());
        self.backend.delete_mls_data(&storage_key)
    }
}

// Copy the key building function from MemoryStorage
fn build_key_from_vec<const VERSION: u16>(label: &[u8], key: Vec<u8>) -> Vec<u8> {
    let mut storage_key = Vec::new();
    storage_key.extend_from_slice(&VERSION.to_be_bytes());
    storage_key.extend_from_slice(label);
    storage_key.extend(key);
    storage_key
}
```

### Phase 2: Copy All Label Constants

```rust
// Copy from vendor/openmls/memory_storage/src/lib.rs
const MLS_GROUP_JOIN_CONFIG_LABEL: &[u8] = b"MlsGroupJoinConfig";
const LEAF_NODE_LABEL: &[u8] = b"LeafNode";
const PROPOSAL_QUEUE_LABEL: &[u8] = b"ProposalQueue";
const QUEUED_PROPOSAL_LABEL: &[u8] = b"QueuedProposal";
const TREE_LABEL: &[u8] = b"Tree";
const GROUP_CONTEXT_LABEL: &[u8] = b"GroupContext";
const INTERIM_TRANSCRIPT_HASH_LABEL: &[u8] = b"InterimTranscriptHash";
const CONFIRMATION_TAG_LABEL: &[u8] = b"ConfirmationTag";
const GROUP_STATE_LABEL: &[u8] = b"GroupState";
const MESSAGE_SECRETS_LABEL: &[u8] = b"MessageSecrets";
const RESUMPTION_PSK_STORE_LABEL: &[u8] = b"ResumptionPskStore";
const OWN_LEAF_INDEX_LABEL: &[u8] = b"OwnLeafIndex";
const GROUP_EPOCH_SECRETS_LABEL: &[u8] = b"GroupEpochSecrets";
const SIGNATURE_KEY_PAIR_LABEL: &[u8] = b"SignatureKeyPair";
const ENCRYPTION_KEY_PAIR_LABEL: &[u8] = b"HpkeKeyPair";
const PSK_BUNDLE_LABEL: &[u8] = b"PskBundle";
const KEY_PACKAGE_LABEL: &[u8] = b"KeyPackage";
```

### Phase 3: Implement StorageProvider Trait

```rust
impl<const VERSION: u16> StorageProvider<VERSION> for LmdbStorageProvider {
    type Error = LmdbError;

    // Copy and adapt each method from MemoryStorage
    fn write_mls_join_config<
        GroupId: traits::GroupId<VERSION>,
        MlsGroupJoinConfig: traits::MlsGroupJoinConfig<VERSION>,
    >(&self, group_id: &GroupId, config: &MlsGroupJoinConfig) -> Result<(), Self::Error> {
        let label = MLS_GROUP_JOIN_CONFIG_LABEL;
        let key = group_id.tls_serialize_detached().map_err(LmdbError::from)?;
        let value = config.tls_serialize_detached().map_err(LmdbError::from)?;
        self.write::<VERSION>(label, &key, value)
    }

    fn mls_group_join_config<GroupId: traits::GroupId<VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<MlsGroupJoinConfig>, Self::Error> {
        let label = MLS_GROUP_JOIN_CONFIG_LABEL;
        let key = group_id.tls_serialize_detached().map_err(LmdbError::from)?;
        match self.read::<VERSION>(label, &key)? {
            Some(bytes) => {
                let config = MlsGroupJoinConfig::tls_deserialize(&mut bytes.as_slice())
                    .map_err(LmdbError::from)?;
                Ok(Some(config))
            }
            None => Ok(None),
        }
    }

    // ... repeat for all ~50 methods
}
```

### Phase 4: Update LmdbBackend

```rust
// In dialog_lib/src/unified_store/lmdb_backend.rs

impl LmdbBackend {
    /// Store MLS storage provider data
    pub fn store_mls_data(&self, key: &[u8], value: &[u8]) -> Result<()> {
        let env = self.db.env();
        let mut txn = env.begin_rw_txn()?;
        let db = self.db.open_db(&txn, Some("mls_storage"))?;
        txn.put(db, &key, &value, WriteFlags::empty())?;
        txn.commit()?;
        Ok(())
    }

    /// Get MLS storage provider data
    pub fn get_mls_data(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        let env = self.db.env();
        let txn = env.begin_ro_txn()?;
        let db = self.db.open_db(&txn, Some("mls_storage"))?;
        match txn.get(db, &key) {
            Ok(value) => Ok(Some(value.to_vec())),
            Err(lmdb::Error::NotFound) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Delete MLS storage provider data
    pub fn delete_mls_data(&self, key: &[u8]) -> Result<()> {
        let env = self.db.env();
        let mut txn = env.begin_rw_txn()?;
        let db = self.db.open_db(&txn, Some("mls_storage"))?;
        match txn.del(db, &key, None) {
            Ok(()) => {
                txn.commit()?;
                Ok(())
            }
            Err(lmdb::Error::NotFound) => Ok(()), // Already deleted
            Err(e) => Err(e.into()),
        }
    }
}
```

### Phase 5: Update DialogMlsProvider

```rust
// In dialog_mls/src/crypto_provider.rs

use crate::lmdb_storage_provider::LmdbStorageProvider;

pub struct DialogMlsProvider {
    crypto: RustCrypto,
    storage: LmdbStorageProvider,
}

impl DialogMlsProvider {
    pub fn new_with_lmdb(backend: Arc<LmdbBackend>) -> Self {
        Self {
            crypto: RustCrypto::default(),
            storage: LmdbStorageProvider::new(backend),
        }
    }
}

impl OpenMlsProvider for DialogMlsProvider {
    type StorageProvider = LmdbStorageProvider;
    type CryptoProvider = RustCrypto;
    type RandProvider = RustCrypto;

    fn storage(&self) -> &Self::StorageProvider {
        &self.storage
    }

    fn crypto(&self) -> &Self::CryptoProvider {
        &self.crypto
    }

    fn rand(&self) -> &Self::RandProvider {
        &self.crypto
    }
}
```

### Phase 6: Update DialogMls Constructor

```rust
impl DialogMls {
    pub fn new_with_lmdb(backend: Arc<LmdbBackend>) -> Self {
        Self {
            ciphersuite: DEFAULT_CIPHERSUITE,
            provider: DialogMlsProvider::new_with_lmdb(backend),
        }
    }
}
```

### Phase 7: Remove All Workarounds

```rust
impl MlsService {
    async fn ensure_group_loaded(&self, group_id: &[u8]) -> Result<()> {
        // With persistent StorageProvider, this is simple!
        if self.mls.has_group_in_memory(group_id) {
            return Ok(());
        }
        
        // Try to load from LMDB via StorageProvider
        let group_id_obj = GroupId::from_slice(group_id);
        match MlsGroup::load(self.mls.provider().storage(), &group_id_obj) {
            Ok(Some(_)) => Ok(()), // Group loaded successfully!
            Ok(None) => Err(crate::DialogError::General(format!(
                "Group {} not found",
                nostr::util::hex::encode(group_id)
            ))),
            Err(e) => Err(e.into()),
        }
    }
}

// Delete these methods - no longer needed!
// - recreate_group_from_metadata()
// - serialize_group_for_storage()  
// - deserialize_group_from_storage()
```

## Copy Strategy

1. **Start with constants**: Copy all label constants from MemoryStorage
2. **Copy helper methods**: Copy `write()`, `read()`, `delete_key()`, `build_key_from_vec()`
3. **Copy implementations**: For each StorageProvider method, copy from MemoryStorage and adapt for LMDB
4. **Copy error handling**: Adapt error types from MemoryStorage errors to LMDB errors

## Estimated Work

- **Constants and helpers**: 1 hour
- **Core storage methods**: 4-6 hours (20-30 methods)
- **Key management methods**: 2-3 hours (15-20 methods)  
- **Proposal queue methods**: 1-2 hours (5-10 methods)
- **LMDB backend updates**: 1 hour
- **Integration and testing**: 2-3 hours

**Total: 11-16 hours of development**

## Benefits vs. MemoryStorage Persistence Plan

### Performance
- ✅ **Direct LMDB access**: No serialization of entire storage
- ✅ **Granular operations**: Only affected data is read/written
- ✅ **Memory efficient**: Don't need entire storage in memory

### Architecture
- ✅ **Clean separation**: MLS storage is separate from our event storage
- ✅ **Official pattern**: How OpenMLS is meant to be used
- ✅ **Type safety**: Full type checking for all MLS data structures

### Maintenance
- ✅ **Future-proof**: Won't break with OpenMLS updates
- ✅ **No hacks**: No `test-utils` feature dependency
- ✅ **Debuggable**: Can inspect individual MLS components in LMDB

## Conclusion

This approach requires more initial development but provides a cleaner, more maintainable, and more performant solution. The bulk of the work is mechanical copying and adapting from the existing MemoryStorage implementation.

The trade-off is development time vs. architectural cleanliness. Both plans will solve the persistence problem, but this one does it "the right way" according to OpenMLS design principles.