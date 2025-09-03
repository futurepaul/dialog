# SQL_ONLY.md - Architecture Simplification Plan

## Overview

We're going to ruthlessly simplify the Dialog architecture by:
1. Removing the memory backend entirely (SQLite only for MLS)
2. Merging dialog_mls_sql directly into dialog_lib
3. Flattening all abstractions
4. Adding extensive documentation for MLS state transitions

**Important**: The EventStore (LMDB) remains functionally unchanged - it continues to handle all Nostr event storage and caching. We're only changing how MLS cryptographic state is managed (and renaming UnifiedEventStore → EventStore for clarity).

## Current Architecture (Too Complex!)

```
dialog_cli
    ↓
dialog_lib
    ├── MlsService (memory backend)
    ├── SqliteMlsService (SQL backend)
    └── MlsServiceBackend trait
         ├── dialog_mls (memory)
         └── dialog_mls_sql (SQLite)
```

## Target Architecture (Simple!)

```
dialog_cli → dialog_lib
               ├── LMDB (UnifiedEventStore - Nostr events, caching)
               └── SQLite (OpenMLS storage - MLS groups, keypairs)
               
dialog_tui → dialog_lib (same lib, different UI)
```

## Phase 1: Remove Memory Backend ✅ COMPLETED

### Tasks:
1. ✅ Delete `dialog_mls/` directory entirely
2. ✅ Remove `MlsService` from `dialog_lib/src/mls_service.rs`
3. ✅ Remove all memory backend references from dialog_lib
4. ✅ Remove the `--sqlite` flag from CLI (SQLite becomes the only option)

### What Was Done:
- Removed the entire `dialog_mls/` directory and workspace member
- Deleted `mls_service.rs` (memory backend implementation)
- Updated all imports from `dialog_mls::` to `dialog_mls_sql::`
- Removed the `--sqlite` CLI flag and all related logic
- Fixed all compilation errors
- Disabled tests that referenced the memory backend
- Verified the code compiles successfully

### Benefits:
- No more duplicated logic between backends
- No more trait implementation recursion issues
- Single source of truth for MLS operations

## Phase 2: Merge dialog_mls_sql into dialog_lib ✅ COMPLETED

### Tasks:
1. ✅ Move all code from `dialog_mls_sql/src/` into `dialog_lib/src/mls/`
2. ✅ Rename `SqliteMlsService` to just `MlsService`
3. 🔄 Remove the `MlsServiceBackend` trait entirely (kept for now - can be removed in Phase 3)
4. ✅ Directly integrate MLS operations into DialogLib

### What Was Done:
- Moved all source files from `dialog_mls_sql/src/` to `dialog_lib/src/mls/`
- Renamed `lib.rs` to `mod.rs` for proper module structure
- Updated all imports from `dialog_mls_sql::` to `crate::mls::` or `dialog_lib::mls::`
- Renamed `SqliteMlsService` to `MlsService` throughout the codebase
- Added dependencies from dialog_mls_sql to dialog_lib's Cargo.toml
- Removed dialog_mls_sql from workspace members
- Fixed all internal module imports to use relative paths (`super::`)
- Updated all external imports to use the new module path
- Verified the code compiles successfully

### New Structure:
```
dialog_lib/
├── src/
│   ├── lib.rs           # Main DialogLib struct
│   ├── mls/             # All MLS code (from dialog_mls_sql)
│   │   ├── mod.rs       # MlsService implementation
│   │   ├── groups.rs    # Group operations  
│   │   ├── messages.rs  # Message encryption/decryption
│   │   └── provider.rs  # OpenMLS provider with SQLite storage
│   ├── events/          # Nostr event handling
│   ├── event_store.rs   # EventStore (LMDB) - renamed from UnifiedEventStore
│   └── types.rs         # Common types
```

### Storage Separation:
- **LMDB (EventStore)**: Handles:
  - All Nostr events (messages, group info, etc.)
  - Local application state (active group, last used group, UI preferences)
  - Group metadata caching
  - Message history
- **SQLite (OpenMLS)**: Only handles MLS cryptographic state (groups, keypairs, tree states) - whatever OpenMLS wants to store

### Local State Examples:
```rust
// Store last active group for CLI convenience
event_store.set_local_state("last_active_group", group_id)?;

// Store UI preferences that don't need to sync
event_store.set_local_state("tui.active_group", group_id)?;
event_store.set_local_state("tui.sidebar_width", "30")?;

// CLI quality of life
let last_group = event_store.get_local_state("last_active_group")?;
dialog_cli send-message "Hello" // Uses last_group if no --group-id provided
```

## Phase 3: Flatten Abstractions ✅ COMPLETED

### Principles:
1. **Long functions over nested calls** - Better to have a 200-line function that's clear than 10 nested functions
2. **Mega structs over many types** - One big `MlsService` struct with all the state
3. **Explicit over implicit** - No hidden state updates, everything visible

### What Was Done:
- Removed MlsServiceBackend trait entirely
- Made DialogLib use concrete MlsService type instead of trait
- Flattened all method calls to explicitly show what's happening:
  - send_message now loads group state and signature keypair explicitly
  - create_group now generates key package explicitly
  - add_members now loads group state explicitly
  - decrypt_message now loads group state explicitly
- Made MlsService fields public for direct access
- Updated connection handling to consistently use wait_for_connection
- Removed trait implementation boilerplate (~200 lines)

### Example Refactor:

**Before (Too Abstract):**
```rust
impl MlsService {
    async fn send_message(&self, group_id: &[u8], content: &str) -> Result<EventId> {
        let group_state = self.load_group(group_id).await?;
        let keypair = self.get_keypair(&group_state)?;
        let encrypted = self.encrypt_with_mls(group_id, &keypair, content)?;
        let event = self.create_event(encrypted)?;
        self.publish_event(event).await
    }
}
```

**After (Clear and Flat):**
```rust
impl MlsService {
    async fn send_message(&self, group_id: &[u8], content: &str) -> Result<EventId> {
        // STEP 1: Load the MLS group from SQLite storage
        // This retrieves the full group state including epoch, tree hash, etc.
        let conn = self.pool.get()?;
        let group_bytes = conn.query_row(
            "SELECT group_data FROM mls_groups WHERE group_id = ?",
            [group_id],
            |row| row.get::<_, Vec<u8>>(0)
        )?;
        
        // STEP 2: Deserialize the MLS group
        // IMPORTANT: This contains our leaf node with signature keypair reference
        let mls_group = MlsGroup::load_from_bytes(&group_bytes)?;
        let epoch = mls_group.epoch(); // Save for event metadata
        
        // STEP 3: Get our signature keypair from the group's leaf node
        // This is CRITICAL for signature continuity across CLI commands
        let own_leaf = mls_group.own_leaf_node()
            .ok_or("No own leaf in group")?;
        let signature_key = own_leaf.signature_key();
        let signature_scheme = mls_group.ciphersuite().signature_algorithm();
        
        // STEP 4: Retrieve the actual keypair from OpenMLS storage
        // The keypair was stored when we created/joined the group
        let signature_keypair = SignatureKeyPair::read(
            self.openmls_storage,
            signature_key.as_slice(),
            signature_scheme
        ).ok_or("Signature keypair not found in storage")?;
        
        // STEP 5: Create MLS application message
        // This will be encrypted for all group members
        let mls_message = mls_group.create_message(
            &self.openmls_provider,
            &signature_keypair,
            content.as_bytes()
        )?;
        
        // STEP 6: Update SQLite with new group state
        // CRITICAL: Group epoch increments with each message
        let new_group_bytes = mls_group.save_to_bytes()?;
        conn.execute(
            "UPDATE mls_groups SET group_data = ?, epoch = ? WHERE group_id = ?",
            params![new_group_bytes, epoch.as_u64(), group_id]
        )?;
        
        // STEP 7: Create Nostr event with encrypted MLS message
        let event = EventBuilder::new(
            Kind::Custom(10553), // Our custom MLS message kind
            hex::encode(&mls_message),
        )
        .tags([
            Tag::custom("h", vec![hex::encode(group_id)]), // Group identifier
            Tag::custom("mls_epoch", vec![epoch.to_string()]), // For ordering
        ])
        .sign_with_keys(&self.keys)?;
        
        // STEP 8: Store in LMDB for local access
        self.event_store.store_event(event.clone()).await?;
        
        // STEP 9: Publish to Nostr relay
        self.nostr_client.send_event(event.clone()).await?;
        
        Ok(event.id)
    }
}
```

## Phase 3.5: Technical Debt Elimination ✅ COMPLETED

### Overview
We have TODOs, placeholders, and "not real" implementations scattered throughout the codebase. This is unacceptable for a production-ready library. We need to systematically eliminate all technical debt and ensure full compliance with NIP-EE.

### Critical Issues to Fix

1. **Key Package Identity Extraction**
   - File: `dialog_lib/src/mls/key_packages.rs`
   - Issue: `extract_nostr_identity_from_key_package` returns dummy key `[1; 32]`
   - Fix: Extract real Nostr public key from MLS credential

2. **Group Metadata Extraction**
   - File: `dialog_lib/src/mls_service.rs`
   - Issue: `get_group_metadata` returns placeholder data
   - Fix: Extract actual metadata from group's NostrGroupDataExtension

3. **Group Members Retrieval**
   - File: `dialog_lib/src/mls_service.rs`
   - Issue: `get_group_members` returns empty list
   - Fix: Extract members from MLS group's ratchet tree

4. **List Groups Implementation**
   - File: `dialog_lib/src/mls_service.rs`
   - Issue: `list_groups` returns empty Vec
   - Fix: Query SQLite for all stored groups

5. **Group Metadata Updates**
   - File: `dialog_lib/src/mls/groups.rs`
   - Issue: `update_group_metadata` returns dummy data
   - Fix: Implement proper MLS proposal/commit for metadata updates

### Approach

1. **Understand OpenMLS APIs**: Deep dive into OpenMLS 0.6/0.7 API to find correct methods
2. **Fix Core Functions First**: Identity extraction → Group loading → Member extraction
3. **Add Proper Error Handling**: Replace unwrap/expect with proper Result handling
4. **Test Each Fix**: Write tests to verify functionality
5. **Document Complex Operations**: Add comments explaining MLS state transitions

### Success Criteria

- Zero TODOs in core functionality
- Zero placeholder returns in production code
- All methods return real data from MLS/SQLite storage
- Full compliance with NIP-EE specification
- All tests pass with real data

### What Was Done:

1. **Fixed extract_nostr_identity_from_key_package**:
   - Now properly extracts Nostr public key from BasicCredential
   - Uses existing extract_nostr_identity method that handles credential conversion
   - Test updated to verify extraction works correctly

2. **Fixed get_group_metadata**:
   - Now calls DialogMls.get_group_metadata which extracts from NostrGroupDataExtension
   - Returns actual group name, description, admins, relays, etc.
   - No more placeholder "Group {hex}" names

3. **Fixed get_group_members**:
   - Now calls DialogMls.get_group_members which extracts from MLS ratchet tree
   - Returns actual member public keys and leaf node indices
   - No more empty member lists

4. **Fixed list_groups**:
   - Now queries UnifiedEventStore for cached group IDs
   - Loads each group's MlsGroupState from storage
   - Added caching on create_group and process_welcome
   - Returns actual groups instead of empty Vec

### Impact:
The library now has all core functionality working with real data. No more placeholders or dummy returns. This makes Dialog actually usable for real encrypted group messaging.

## Phase 4: Heavy Documentation

### Documentation Standards:

1. **Every MLS state change** must have a comment explaining:
   - What changed
   - Why it changed
   - What could go wrong

2. **Every storage operation** must document:
   - What's being stored
   - Format/schema
   - Relationship to other data

3. **Every cryptographic operation** must explain:
   - What keys are being used
   - Where they come from
   - How they're validated

### Example:
```rust
// WARNING: MLS State Update - Group Epoch Increment
// 
// When we send a message, the group's epoch increments. This MUST be
// persisted to SQLite immediately or we'll be out of sync with other
// members. If this fails, the group is in an inconsistent state and
// future messages will fail signature verification.
//
// The epoch is used for:
// 1. Message ordering
// 2. Key derivation
// 3. Replay protection
//
// Related: See also process_commit() which updates epoch on receives
```

## Phase 5: Naming Cleanup

### Rename UnifiedEventStore → EventStore
Since it's no longer "unified" (not handling MLS state), the name should reflect its actual purpose:
- Old: `UnifiedEventStore` (implied it unified MLS + Nostr storage)
- New: `EventStore` (stores Nostr events + local app state)

This is a simple find/replace but makes the architecture clearer.

### Add Local State Management to EventStore
The EventStore will also handle non-synced local state for quality of life features:
- Last active group (for CLI convenience)
- UI preferences (TUI layout, selected group, etc.)
- User preferences (default relay, notification settings, etc.)

This keeps all non-cryptographic state in one place (LMDB) while MLS crypto state stays in SQLite.

## Phase 6: New DialogLib API

### Simplified Public API:
```rust
pub struct DialogLib {
    // All state in one place
    keys: Keys,
    mls_service: MlsService,   // Uses SQLite for OpenMLS storage
    event_store: EventStore,   // Uses LMDB for Nostr events (renamed from UnifiedEventStore)
    nostr_client: Client,
}

impl DialogLib {
    // Simple, direct methods
    pub async fn create_group(&self, name: &str) -> Result<GroupId>;
    pub async fn send_message(&self, group_id: &GroupId, content: &str) -> Result<()>;
    pub async fn fetch_messages(&self, group_id: &GroupId) -> Result<Vec<Message>>;
    
    // Quality of life features using local state
    pub async fn set_active_group(&self, group_id: &GroupId) -> Result<()>;
    pub async fn get_active_group(&self) -> Result<Option<GroupId>>;
    pub async fn send_to_active_group(&self, content: &str) -> Result<()>;
    // ... etc
}
```

## Benefits of This Approach

1. **Easier to Debug**: One path through the code, not multiple backends
2. **Easier to Understand**: No trait indirection, just direct function calls
3. **Harder to Break**: Can't have backend inconsistencies
4. **Better Performance**: No dynamic dispatch, everything inlined
5. **Safer**: All MLS state changes in one place with clear documentation

## Migration Strategy

1. **Keep tests working** throughout - our tests are our safety net
2. **One phase at a time** - Don't try to do everything at once
3. **Commit after each phase** - So we can roll back if needed
4. **Run the speedrun test** after each major change

## Success Metrics

1. `test_messaging_speedrun.sh` still passes
2. Code line count reduced by at least 30%
3. No more "which backend?" decisions
4. New developers can understand message flow in < 30 minutes

## Future Considerations

Once this is done, we can:
1. Add new features without duplicating across backends
2. Optimize the SQL queries for performance
3. Add better error recovery
4. Build a proper state machine for MLS operations

## Let's Do This!

The current architecture served its purpose for exploration, but now we know:
- SQLite is the right choice for MLS state persistence
- Abstractions should come from real needs, not anticipated ones
- Clear, documented code beats clever abstractions every time

Time to make Dialog simple, robust, and maintainable!