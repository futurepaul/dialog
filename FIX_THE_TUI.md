# FIX THE TUI - Comprehensive Plan

## Analysis Summary

After examining the recent refactor commits and comparing dialog_cli vs dialog_tui, here's what needs to be fixed:

## Major Refactor Changes (From Commit History)

### Phase 1: Remove Memory Backend (09c1139)
- **DONE**: Merged dialog_mls_sql into dialog_lib
- **RESULT**: MlsService is now directly in dialog_lib/src/mls/

### Phase 2: Flatten Abstractions (eaca166) 
- **DONE**: Removed MlsServiceBackend trait entirely
- **RESULT**: DialogLib now uses concrete MlsService instead of trait
- **CRITICAL**: Made MlsService fields public for direct access
- **RESULT**: All methods now explicitly load group state and keypairs

### Phase 3: Eliminate Placeholders (84fd5f5)
- **DONE**: Fixed all placeholder implementations to return real data
- **RESULT**: All core functions now work with real data instead of dummy responses

## Current Architecture (Post-Refactor)

### CLI Architecture ✅ WORKING
```
CLI Commands
    ↓
CliStorage { 
    mls_service: Arc<MlsService>,     // Direct MLS access
    dialog_lib: Option<DialogLib>,    // For relay operations only
}
    ↓
Uses mls_service.* for local operations (list_groups, etc.)
Uses dialog_lib().* for relay operations (send_message, etc.)
```

### TUI Architecture ❌ BROKEN 
```
TUI App
    ↓ 
App { dialog_lib: DialogLib }
    ↓
dialog_lib.get_conversations() -> calls mls_service.list_groups()
    ↓
❌ PROBLEM: TUI assumes DialogLib has all the methods
❌ PROBLEM: TUI doesn't have direct access to mls_service
❌ PROBLEM: TUI uses fake/stub implementations
```

## Root Problems

### 1. **TUI Missing Direct MLS Access**
The CLI has `storage.mls_service` for direct access to groups/storage, but the TUI only has `dialog_lib` which is meant for relay operations.

### 2. **TUI Uses Fake Methods**
The TUI calls methods like:
- `dialog_lib.get_conversations()` (fake wrapper)
- `dialog_lib.get_active_conversation()` (fake stub)
- `dialog_lib.switch_conversation()` (fake stub)

But the CLI uses real methods:
- `storage.mls_service.list_groups()` (real data)
- Direct group ID management
- Real storage operations

### 3. **Storage Path Issues**
- CLI uses `get_user_storage_path()` with DIALOG_PATH support
- TUI uses custom logic that doesn't match CLI behavior
- Results in different database locations

## Detailed Issues Found

### A. Missing Real Implementations in TUI

| TUI Method (Fake) | CLI Equivalent (Real) | Status |
|-------------------|----------------------|---------|
| `dialog_lib.get_conversations()` | `mls_service.list_groups()` | ❌ Fake wrapper |
| `dialog_lib.get_active_conversation()` | Direct storage/state management | ❌ Returns None stub |
| `dialog_lib.switch_conversation()` | Direct group ID management | ❌ No-op stub |
| `dialog_lib.create_conversation()` | `create_group_with_members()` + `mls_service.create_group()` | ❌ Incomplete |

### B. TUI App Structure Issues

| Component | Issue | Fix Needed |
|-----------|-------|------------|
| `App.conversations` | Uses fake `Conversation` structs | Use real `MlsGroupState` data |
| `App.active_conversation` | String ID with no backend | Track real group state |
| `App.contacts` | Works (real data) | ✅ OK |
| `App.pending_invites_list` | Works (real data) | ✅ OK |

### C. Storage Architecture Mismatch

**CLI Storage Structure (Working):**
```
~/.dialog/<pubkey_hex>/
├── unified_events.db      # Event store
└── mls_<pubkey_hex>.db    # MLS groups/keys
```

**TUI Storage Structure (Broken):**
```
~/.local/share/dialog/
└── <key_arg>.db           # Wrong location/structure
```

## Fix Plan

### Phase 1: Fix Storage Architecture ⚡ CRITICAL ✅ COMPLETED

#### 1.1 Update TUI Storage Path Logic ✅ COMPLETED
- [x] Make TUI use same `get_user_storage_path()` logic as CLI
- [x] Support DIALOG_PATH environment variable  
- [x] Use proper per-pubkey directory structure
- [x] Moved storage path logic to shared `dialog_lib::get_user_storage_path()`

#### 1.2 Give TUI Direct MLS Access ✅ COMPLETED
- [x] Add `mls_service: Arc<MlsService>` field to TUI App
- [x] Initialize TUI with both DialogLib AND MlsService  
- [x] Added `dialog_lib.mls_service()` public accessor method
- [x] TUI now has same architecture as CLI: DialogLib for relay ops, MlsService for local ops

### Phase 2: Replace Fake Methods with Real Ones

#### 2.1 Conversations Management ✅ COMPLETED
- [x] **REMOVE**: `dialog_lib.get_conversations()` calls in TUI
- [x] **ADD**: Direct `mls_service.list_groups()` calls via `load_conversations_from_mls()`
- [x] **UPDATE**: `App.conversations` to use real `MlsGroupState` data
- [x] **ADD**: Real group metadata using `mls_service.get_group_metadata()` 
- [x] **FIX**: Conversation display to show real group names (Nostr group IDs as conversation IDs)

#### 2.2 Active Conversation Management  
- [ ] **REMOVE**: `dialog_lib.get_active_conversation()` stub
- [ ] **REMOVE**: `dialog_lib.switch_conversation()` stub  
- [ ] **ADD**: Real active conversation tracking in App state
- [ ] **ADD**: Real conversation switching logic

#### 2.3 Group Creation
- [ ] **REMOVE**: `dialog_lib.create_conversation()` 
- [ ] **ADD**: Use CLI's `create_group_with_members()` logic
- [ ] **ADD**: Direct `mls_service.create_group()` calls

### Phase 3: Fix Data Flow

#### 3.1 Group Listing
```rust
// OLD (fake):
let conversations = dialog_lib.get_conversations().await?;

// NEW (real):
let group_states = mls_service.list_groups().await?;
let conversations = group_states.into_iter().map(|gs| {
    // Get real metadata using mls_service.get_group_metadata()
    // Create real Conversation with actual data
}).collect();
```

#### 3.2 Message Operations
- [ ] **KEEP**: `dialog_lib.send_message()` (works - relay operation)
- [ ] **KEEP**: `dialog_lib.fetch_messages()` (works - relay operation)
- [ ] **UPDATE**: Message display to use real message data

#### 3.3 Invite Management
- [ ] **KEEP**: `dialog_lib.list_pending_invites()` (works)
- [ ] **KEEP**: `dialog_lib.accept_invite()` (works)

### Phase 4: Update TUI Initialization

#### 4.1 Constructor Changes
```rust
// OLD:
impl App {
    pub async fn new_with_service(dialog_lib: DialogLib) -> Result<Self>
}

// NEW:
impl App {
    pub async fn new_with_services(
        dialog_lib: DialogLib, 
        mls_service: Arc<MlsService>
    ) -> Result<Self>
}
```

#### 4.2 Main.rs Changes
```rust
// OLD:
let dialog_lib = DialogLib::new_with_storage(keys, relay_url, db_path).await?;
let mut app = App::new_with_service(dialog_lib).await?;

// NEW:
let dialog_lib = DialogLib::new_with_storage(keys, relay_url, db_path).await?;
let mls_service = // Extract from DialogLib or create separately
let mut app = App::new_with_services(dialog_lib, mls_service).await?;
```

### Phase 5: Testing & Validation

#### 5.1 Integration Testing
- [ ] Run `test_messaging_speedrun.sh` 
- [ ] Verify TUI can see groups created by CLI
- [ ] Verify TUI can send/receive messages in CLI-created groups
- [ ] Test TUI restart persistence

#### 5.2 Feature Parity Testing  
- [ ] All TUI features work the same as CLI equivalents
- [ ] No more "group not found" errors
- [ ] Real data displayed throughout UI

## Implementation Order

1. **🔥 CRITICAL**: Fix storage paths (Phase 1.1) - Without this, nothing will work
2. **🔥 CRITICAL**: Add MLS service access (Phase 1.2) - Core architecture fix
3. **⚡ HIGH**: Replace get_conversations() with real implementation (Phase 2.1)
4. **⚡ HIGH**: Fix active conversation management (Phase 2.2)  
5. **📋 MEDIUM**: Update group creation (Phase 2.3)
6. **📋 MEDIUM**: Update initialization (Phase 4)
7. **✅ LOW**: Testing & validation (Phase 5)

## Key Files to Modify

### Primary Changes
- `dialog_tui/src/main.rs` - Storage path + initialization
- `dialog_tui/src/app.rs` - Add mls_service field + replace fake methods
- `dialog_lib/src/lib.rs` - Remove/deprecate fake TUI methods

### Secondary Changes
- `dialog_tui/Cargo.toml` - Dependencies if needed
- `dialog_tui/src/ui.rs` - Display real data

## Success Criteria

✅ **Working**: TUI can be run after CLI speedrun and see all groups
✅ **Persistent**: TUI works across restarts using same data as CLI  
✅ **Real**: No fake/stub implementations - all data is real
✅ **Compatible**: TUI uses same storage/logic as CLI
✅ **Maintainable**: Clear separation between local (MLS) and remote (relay) operations

## Notes

- **Don't guess**: Every change should be based on how CLI currently works
- **No shortcuts**: Fix the architecture properly, don't patch around issues
- **Test frequently**: After each phase, verify TUI still builds/runs
- **Document changes**: Update any relevant docs as we go

This plan will methodically transform the TUI from a collection of fake methods into a proper interface to the same working DialogLib/MlsService architecture that the CLI uses.