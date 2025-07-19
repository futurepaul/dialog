# Cleanup Old Storage Methodology Plan

## Overview

Now that we're using OpenMLS's MemoryStorage with full serialization/deserialization, we can remove ALL manual MLS state persistence code. The new approach is beautifully simple:

1. **LMDB stores**: Nostr events + One serialized MemoryStorage blob per user
2. **OpenMLS manages**: All MLS state internally in MemoryStorage
3. **We just**: Save/load the entire MemoryStorage blob on operations

## Code to Remove

### 1. Remove LmdbStorageProvider and LmdbBackend trait for MLS
- [ ] Delete `dialog_mls/src/lmdb_storage_provider.rs` entirely
- [ ] Remove `LmdbBackend` trait from `dialog_mls/src/lib.rs`
- [ ] Remove `LmdbDialogMls` type and implementation
- [ ] Remove `LmdbDialogMlsProvider` type

### 2. Remove MLS-specific storage from UnifiedStore
- [ ] In `dialog_lib/src/unified_store/lmdb_backend.rs`:
  - [ ] Remove `mls_storage` database
  - [ ] Remove `store_mls_data()`, `get_mls_data()`, `delete_mls_data()` (keep the new memory storage methods)
  - [ ] Remove `debug_list_mls_keys()`
  - [ ] Remove the `LmdbBackend` trait implementation for dialog_mls
  - [ ] Keep only `store_mls_memory_storage()`, `load_mls_memory_storage()`, `delete_mls_memory_storage()`

### 3. Remove manual MLS state persistence
- [ ] In `dialog_lib/src/unified_store/mod.rs`:
  - [ ] Remove `store_mls_group_state()`
  - [ ] Remove `get_mls_group_state()`
  - [ ] Remove `list_mls_groups()`
  - [ ] Remove `store_group_metadata()`
  - [ ] Remove `get_group_metadata()`
  - [ ] Remove any other MLS-specific storage methods

### 4. Clean up MLS events extended
- [ ] Review `dialog_lib/src/mls_events_extended.rs`:
  - [ ] Remove `store_complete_key_package()` - OpenMLS handles this now
  - [ ] Remove `load_user_key_packages()` - OpenMLS handles this now
  - [ ] Remove `MlsKeyPackageBundleEvent` struct
  - [ ] Keep only Nostr event creation/parsing functions

### 5. Simplify MlsService
- [ ] In `dialog_lib/src/mls_service.rs`:
  - [ ] Remove all manual state storage calls
  - [ ] Remove `ensure_group_exists()` - OpenMLS handles this
  - [ ] Simplify methods to just call dialog_mls and persist MemoryStorage

### 6. Clean up initialization
- [ ] Simplify or remove `dialog_lib/src/mls_service_init.rs`:
  - [ ] Remove key package restoration logic
  - [ ] Keep only group restoration from Nostr events if needed

### 7. Remove key package persistence module
- [ ] Delete `dialog_mls/src/key_package_persistence.rs` entirely
- [ ] Remove references from `dialog_mls/src/lib.rs`

### 8. Update tests
- [ ] Remove tests that check manual MLS storage
- [ ] Update tests to work with the new MemoryStorage approach
- [ ] Remove `dialog_lib/src/tests/storage_separation_tests.rs` if it's all about MLS storage

### 9. Remove unused dependencies and features
- [ ] Remove `heed` dependency from `dialog_mls/Cargo.toml`
- [ ] Clean up any unused imports throughout the codebase

### 10. Update error types
- [ ] Remove `LmdbStorage` error variant from `dialog_mls/src/error.rs`
- [ ] Remove any other storage-related error types that are no longer needed

## Benefits After Cleanup

1. **Massive code reduction** - Probably 1000+ lines of code removed
2. **Simpler mental model** - LMDB for Nostr, MemoryStorage for MLS
3. **No more storage bugs** - OpenMLS handles all the complex MLS state
4. **Easier to maintain** - Less custom storage code to worry about
5. **Better performance** - One blob read/write instead of many small operations

## Migration Steps

1. First ensure all tests pass with the new MemoryStorage approach
2. Remove code module by module, running tests after each removal
3. Update documentation to reflect the new simpler architecture
4. No need to migrate existing data - we're starting fresh with MemoryStorage

## Future Considerations

- The serialized MemoryStorage blob might grow large over time
- Consider implementing blob compression if needed
- Monitor performance with large numbers of groups/messages
- The blob is opaque - we can't query MLS state directly from LMDB anymore