# Fix MLS Group Storage Plan

## Problem Statement

Currently, MLS groups created in one CLI session are not found in subsequent sessions. The error "Group not found in storage - this may indicate the use of volatile MemoryStorage" occurs because:

1. **dialog_mls uses MemoryStorage** - which is ephemeral and loses all data when the process ends
2. **Each CLI run creates a new MemoryStorage instance** - losing all previous group state
3. **Our current workaround `recreate_group_from_metadata()`** creates "fresh" groups instead of restoring actual state

## Root Cause Analysis

The issue is NOT a limitation in OpenMLS. The problem is architectural:

- `MlsGroup::load()` works perfectly when using a persistent StorageProvider
- MemoryStorage is designed to be ephemeral (in-memory only)
- We need persistent storage for the MLS group state, not just metadata

## Investigation Results

From examining `vendor/openmls/`:

### How MlsGroup::load() Works

```rust
pub fn load<Storage: crate::storage::StorageProvider>(
    storage: &Storage,
    group_id: &GroupId,
) -> Result<Option<MlsGroup>, Storage::Error> {
    let public_group = PublicGroup::load(storage, group_id)?;
    let group_epoch_secrets = storage.group_epoch_secrets(group_id)?;
    let own_leaf_index = storage.own_leaf_index(group_id)?;
    let message_secrets_store = storage.message_secrets(group_id)?;
    let resumption_psk_store = storage.resumption_psk_store(group_id)?;
    let mls_group_config = storage.mls_group_join_config(group_id)?;
    let own_leaf_nodes = storage.own_leaf_nodes(group_id)?;
    let group_state = storage.group_state(group_id)?;
    // ... reconstruct MlsGroup from all this data
}
```

**Key insight**: MlsGroup::load() expects the StorageProvider to already contain all the necessary MLS data.

### MemoryStorage Has Built-in Persistence

From `vendor/openmls/memory_storage/src/persistence.rs`:

```rust
impl MemoryStorage {
    pub fn serialize(&self, w: &mut Vec<u8>) -> std::io::Result<usize>
    pub fn deserialize<R: std::io::Read>(r: &mut R) -> std::io::Result<Self>
    pub fn save_to_file(&self, output_file: &File) -> Result<(), String>
    pub fn load_from_file(&mut self, input_file: &File) -> Result<(), String>
}
```

**Key insight**: MemoryStorage already has serialization capabilities! We just need to persist it to LMDB instead of files.

## Solution: Persist MemoryStorage to LMDB

Instead of implementing a full StorageProvider trait (complex), we'll persist the MemoryStorage state to LMDB.

### Why This Approach

✅ **Simple**: Reuse existing MemoryStorage persistence infrastructure  
✅ **Compatible**: MlsGroup::load() works exactly as designed  
✅ **Complete**: All group state, keys, epochs, secrets are preserved  
✅ **LMDB Integration**: Fits with our existing storage strategy  
✅ **No Recreation**: True restoration of actual group state  

❌ **Ugly**: We're essentially treating MemoryStorage as a cache with LMDB backing  
❌ **Hacky**: Not the "proper" OpenMLS way, but practical  

## Implementation Plan

### Phase 1: Enable MemoryStorage Serialization

1. **Update dialog_mls dependencies**:
   ```toml
   [dependencies]
   openmls_memory_storage = { version = "0.3", features = ["test-utils"] }
   ```

2. **Add persistence methods to DialogMlsProvider**:
   ```rust
   impl DialogMlsProvider {
       pub fn save_to_lmdb(&self, lmdb_backend: &LmdbBackend) -> Result<()> {
           let mut serialized = Vec::new();
           self.storage.serialize(&mut serialized)?;
           lmdb_backend.store_mls_memory_storage(&serialized)?;
           Ok(())
       }
       
       pub fn load_from_lmdb(&mut self, lmdb_backend: &LmdbBackend) -> Result<()> {
           if let Some(serialized) = lmdb_backend.get_mls_memory_storage()? {
               let mut cursor = std::io::Cursor::new(serialized);
               let restored_storage = MemoryStorage::deserialize(&mut cursor)?;
               self.storage = restored_storage;
           }
           Ok(())
       }
   }
   ```

### Phase 2: Update LMDB Backend

3. **Add MemoryStorage blob storage to LmdbBackend**:
   ```rust
   impl LmdbBackend {
       pub fn store_mls_memory_storage(&self, data: &[u8]) -> Result<()> {
           // Store serialized MemoryStorage as a single blob
           // Key: "mls_memory_storage"
           // Value: serialized MemoryStorage data
       }
       
       pub fn get_mls_memory_storage(&self) -> Result<Option<Vec<u8>>> {
           // Retrieve the serialized MemoryStorage blob
       }
   }
   ```

### Phase 3: Update DialogMls Constructor

4. **Modify DialogMls to restore from LMDB**:
   ```rust
   impl DialogMls {
       pub fn new_with_lmdb_persistence(lmdb_backend: &LmdbBackend) -> Result<Self> {
           let mut provider = DialogMlsProvider::new();
           
           // Try to restore MemoryStorage from LMDB
           provider.load_from_lmdb(lmdb_backend)?;
           
           Ok(Self {
               ciphersuite: DEFAULT_CIPHERSUITE,
               provider,
           })
       }
   }
   ```

### Phase 4: Update MlsService Integration

5. **Simplify ensure_group_loaded()**:
   ```rust
   impl MlsService {
       async fn ensure_group_loaded(&self, group_id: &[u8]) -> Result<()> {
           // With restored MemoryStorage, MlsGroup::load() will work!
           if self.mls.has_group_in_memory(group_id) {
               return Ok(());
           }
           
           // If not in memory after restoration, group truly doesn't exist
           Err(crate::DialogError::General(format!(
               "Group {} not found",
               nostr::util::hex::encode(group_id)
           )))
       }
       
       async fn save_mls_state(&self) -> Result<()> {
           // Save MemoryStorage back to LMDB after any operation
           self.mls.provider().save_to_lmdb(&self.store.backend)?;
           Ok(())
       }
   }
   ```

6. **Add auto-save after MLS operations**:
   - After `create_group()`
   - After `add_members()`  
   - After `send_message()`
   - After `process_welcome()`

### Phase 5: Remove Workarounds

7. **Delete obsolete methods**:
   - `recreate_group_from_metadata()` - no longer needed!
   - `serialize_group_for_storage()` - no longer needed!
   - `deserialize_group_from_storage()` - no longer needed!

8. **Remove metadata storage workarounds**:
   - Keep group metadata in LMDB for CLI convenience
   - But don't rely on it for group restoration

## The New Flow

### CLI Session Start
1. **CliStorage::new()**: Load MemoryStorage from LMDB blob
2. **DialogMls**: Created with restored MemoryStorage containing all previous groups
3. **MlsGroup::load()**: Works immediately for any previously created groups

### During Operations
1. **All MLS operations**: Work normally with MemoryStorage
2. **Auto-save**: After each operation, serialize MemoryStorage back to LMDB

### CLI Session End
1. **Automatic**: MemoryStorage state is already persisted to LMDB
2. **Next session**: Will restore the exact same state

## Benefits

- ✅ **list-groups**: Will show all groups (already working)
- ✅ **get-group-info**: Will work (currently failing)
- ✅ **send-message**: Will work (currently failing)  
- ✅ **Cross-session continuity**: Groups persist with full state
- ✅ **Proper MLS semantics**: All cryptographic state preserved
- ✅ **No recreation**: True restoration of actual groups

## Implementation Order

1. **Phase 1-2**: Add MemoryStorage serialization and LMDB storage
2. **Phase 3-4**: Update constructors and MlsService
3. **Phase 5**: Remove workarounds
4. **Testing**: Verify persistence works end-to-end

## Testing Plan

```bash
# Test 1: Basic persistence
./dialog_cli create-group --name "Test" --description "Test"
# Note the group ID from output

# Test 2: Cross-session persistence  
./dialog_cli list-groups
# Should show the group from Test 1

# Test 3: Group info works
./dialog_cli get-group-info --group-id <GROUP_ID>
# Should show group metadata (currently fails)

# Test 4: Send message works
./dialog_cli send-message --group-id <GROUP_ID> --message "Hello"
# Should work (currently fails)
```

## Alternatives Considered

### Option A: Implement Full StorageProvider Trait
- **Pros**: "Proper" OpenMLS way
- **Cons**: Very complex, 50+ methods to implement, major architectural change

### Option B: Use OpenMLS SQLite Storage
- **Pros**: Official persistent storage
- **Cons**: Adds SQLite dependency, changes our LMDB strategy

### Option C: Persist MemoryStorage to LMDB (CHOSEN)
- **Pros**: Simple, leverages existing infrastructure, minimal changes
- **Cons**: Somewhat hacky, not the "canonical" approach

## Conclusion

This plan provides a practical solution to the MLS group persistence problem by leveraging OpenMLS's existing MemoryStorage serialization capabilities and persisting the state to our LMDB backend. While not the most elegant solution, it's simple, effective, and maintains compatibility with our existing architecture.