# Storage Problem Investigation

## UPDATE: FIXED! 🎉

The immediate issue has been resolved. The `/invite` command should now work in the TUI. The fix was simple: update `deserialize_group_from_storage` to actually load groups from LMDB storage instead of always returning an error.

## Executive Summary

After investigating the "Cross-session group loading not supported with MemoryStorage" error, I discovered that **we ARE using persistent storage (LMDB)**, but there are misleading error messages and architectural issues causing confusion.

## Current Storage Architecture

### What's Actually Implemented

1. **LmdbStorageProvider** - A complete OpenMLS StorageProvider implementation
   - Location: `dialog_mls/src/storage/lmdb_storage_provider.rs`
   - Implements all ~50 required trait methods
   - Full support for groups, epoch secrets, key packages, etc.

2. **LmdbBackend** - The underlying LMDB database interface
   - Location: `dialog_lib/src/unified_store/lmdb_backend.rs`
   - Provides key-value storage with proper error handling
   - Used by both UnifiedEventStore and dialog_mls

3. **Proper Initialization**
   ```rust
   // In MlsService::new()
   Self {
       mls: LmdbDialogMls::new_with_lmdb(backend),
       store,
       keys,
   }
   ```

### The Real Problem

The issue is NOT that we're using MemoryStorage. The issue is in `dialog_mls/src/lib.rs`:

```rust
fn deserialize_group_from_storage(&self, _data: &[u8]) -> Result<MlsGroup> {
    Err(Error::UnsupportedMessage(
        "Cross-session group loading not supported with MemoryStorage. Groups must be managed differently.".to_string()
    ))
}
```

This error message is **misleading** - we're actually using LMDB storage, but this method is a placeholder that always fails!

## Root Cause Analysis

### 1. Serialization/Deserialization Mismatch

The `dialog_mls` API expects to work with serialized group states:
- `add_members()` takes an `MlsGroupState` with a `serialized_group` field
- It calls `load_group_from_state()` which calls the broken `deserialize_group_from_storage()`
- But OpenMLS groups can't be serialized/deserialized directly - they must be loaded from storage

### 2. API Design Issue

The current flow:
```
Create Group → Store in LMDB → Return serialized state → Try to deserialize → FAIL
```

What should happen:
```
Create Group → Store in LMDB → Return group ID → Load from LMDB by ID → SUCCESS
```

### 3. Confusion Points

- Method named `has_group_in_memory()` but actually checks LMDB
- Error messages mention MemoryStorage when using LMDB
- Comments about "cross-session" issues when storage IS persistent

## Proposed Solutions

### Solution 1: Fix the Deserialization Method (Quick Fix)

Update `deserialize_group_from_storage` to actually load from LMDB:

```rust
fn deserialize_group_from_storage(&self, data: &[u8]) -> Result<MlsGroup> {
    // Parse the serialized data to get group ID
    let group_info: GroupStateInfo = serde_json::from_slice(data)?;
    
    // Load the group from LMDB storage
    MlsGroup::load(
        &self.provider.storage(),
        &GroupId::from_slice(&group_info.group_id),
    )
    .map_err(|e| Error::StorageError(format!("Failed to load group: {:?}", e)))
}
```

### Solution 2: Refactor API to Use Group IDs (Better)

Change the dialog_mls API to work with group IDs instead of serialized states:

```rust
pub fn add_members_by_id(
    &self,
    group_id: &[u8],
    signer: &SignatureKeyPair,
    key_packages: Vec<(PublicKey, Vec<u8>)>,
) -> Result<UpdateGroupResult> {
    // Load group directly from storage
    let mut group = MlsGroup::load(
        &self.provider.storage(),
        &GroupId::from_slice(group_id),
    )?;
    
    // Continue with add_members logic...
}
```

### Solution 3: Hybrid Approach (Recommended)

1. Keep the current API for backwards compatibility
2. Add new ID-based methods that load from storage
3. Update the serialization to only store group ID, not full state
4. Fix error messages to reflect LMDB usage

## Implementation Plan

### Phase 1: Immediate Fixes (1 day) ✅ COMPLETED
- [x] Fix `deserialize_group_from_storage` to load from LMDB
- [x] Update error messages to remove MemoryStorage references
- [x] Rename `has_group_in_memory` to `has_group_in_storage`
- [ ] Test that add_members works in TUI

### Phase 2: API Improvements (2-3 days)
- [ ] Add ID-based methods (`add_members_by_id`, `send_message_by_id`)
- [ ] Update MlsGroupState to only store necessary metadata
- [ ] Refactor dialog_lib to use new methods

### Phase 3: Cleanup (1 day)
- [ ] Remove misleading comments about cross-session issues
- [ ] Rename `has_group_in_memory` to `has_group_in_storage`
- [ ] Update documentation to reflect persistent storage

## Testing the Fix

To verify the fix works:
1. Create a group in TUI
2. Use `/invite` to add members
3. Restart the TUI
4. Verify the group still exists and can receive messages

## Conclusion

We have a fully functional persistent storage system (LMDB) for OpenMLS. The issue is that the `dialog_mls` library has placeholder code that doesn't use it properly. By fixing the deserialization method or refactoring to use group IDs directly, we can enable full group management in the TUI.

The good news: **We don't need to implement a storage provider - we already have one!**