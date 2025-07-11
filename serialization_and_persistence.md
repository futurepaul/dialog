# Dialog MLS Serialization and Persistence Issues

## Current Situation

### What's Working
1. **Group Creation**: Groups can be created successfully and are stored in LMDB
2. **Key Package Publishing**: Users can publish key packages to the relay
3. **Gift Wrap Invites**: The invite system using NIP-59 gift wrap is implemented
4. **Persistent Storage**: LMDB backend is integrated and groups/keys persist across restarts

### What's Not Working
1. **Group Member Addition**: Cannot add members to a group immediately after creation
2. **Cross-Session Group Loading**: The `dialog_mls` library cannot deserialize group states
3. **Contact Persistence**: Contacts are only stored in memory, not persisted to LMDB
4. **Invite Acceptance**: While invites can be fetched, accepting them may fail due to group loading issues

## Root Cause Analysis

The core issue is in `dialog_mls/src/lib.rs`:

```rust
fn deserialize_group_from_storage(&self, _data: &[u8]) -> Result<MlsGroup> {
    Err(Error::UnsupportedMessage(
        "Cross-session group loading not supported with MemoryStorage. Groups must be managed differently.".to_string()
    ))
}
```

This placeholder implementation prevents:
- Loading groups from serialized state
- Adding members to existing groups
- Processing messages for groups created in previous sessions

## Architecture Mismatch

There's a fundamental mismatch between:

1. **dialog_mls expectations**: Stateless operations with serialized group states passed between calls
2. **OpenMLS reality**: Groups are tightly coupled to their storage provider and can't be easily serialized/deserialized

The current flow:
```
create_group() -> MlsGroupState (with serialized_group field)
                     |
                     v
add_members(MlsGroupState) -> tries to deserialize -> FAILS
```

## Proposed Solutions

### Short-term Fix (Minimal Changes)
1. **Keep groups in memory during operations**: Instead of serializing/deserializing, maintain a cache of active groups
2. **Use group IDs for lookups**: Load groups directly from storage by ID rather than deserializing states
3. **Batch operations**: Perform all group operations (create + add members) in a single transaction

### Medium-term Fix (Refactor dialog_mls)
1. **Remove serialized_group from MlsGroupState**: Don't pretend we can serialize/deserialize groups
2. **Add group_id-based operations**: 
   ```rust
   pub fn add_members_by_id(&self, group_id: &[u8], ...) -> Result<...>
   pub fn send_message_by_id(&self, group_id: &[u8], ...) -> Result<...>
   ```
3. **Implement proper state management**: Keep groups loaded in memory with a proper cache

### Long-term Fix (Proper Persistence)
1. **Implement OpenMLS SqliteStorageProvider**: Replace MemoryStorage with a persistent provider
2. **Store full MLS state**: Including ratchet trees, epoch secrets, etc.
3. **Enable true cross-session continuity**: Groups can be loaded and used across restarts

## Implementation Plan

### Phase 1: Enable Basic Functionality (1-2 days)
- [ ] Add `add_members_by_id` method to dialog_mls that loads groups from storage
- [ ] Update MlsService to keep groups in memory after creation
- [ ] Enable member addition in the same session as group creation

### Phase 2: Contact Persistence (1 day)
- [ ] Add contact storage to LMDB backend
- [ ] Load contacts on startup
- [ ] Save contacts when added

### Phase 3: Refactor dialog_mls API (3-5 days)
- [ ] Remove serialization-based methods
- [ ] Implement ID-based operations throughout
- [ ] Add proper group caching layer
- [ ] Update all consumers (CLI, TUI) to use new API

### Phase 4: Implement Persistent Storage Provider (1 week)
- [ ] Create LmdbStorageProvider implementing OpenMLS traits
- [ ] Migrate from MemoryStorage to LmdbStorageProvider
- [ ] Test cross-session group operations
- [ ] Remove all workarounds and limitations

## Current Workarounds

Users must:
1. Create groups without members initially
2. Use the CLI to add members: `dialog_cli add-member <group_id> <member_pubkey>`
3. Ensure all participants are online with fresh key packages

## Success Criteria

The system will be considered fully functional when:
1. Groups can be created with initial members in one operation
2. Groups persist across application restarts
3. Messages can be sent/received in groups created in previous sessions
4. Invites can be accepted and groups joined seamlessly
5. No "cross-session" error messages appear

## Notes

- The current LMDB integration is solid, the issue is purely in the MLS layer
- OpenMLS 0.6 has limitations around state serialization that we need to work around
- The gift wrap implementation for invites is correct and working
- Key package publishing and fetching works correctly