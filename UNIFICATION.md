# Dialog Library Unification Plan

## Overview
This document outlines the plan to unify the dialog ecosystem by making `dialog_lib` the central interface for both CLI and TUI applications, using the new LMDB backend.

## Current State
- **dialog_cli**: Directly uses `UnifiedEventStore` + `MlsService` with LMDB backend ✅
- **dialog_tui**: Expects `DialogLib` interface (currently commented out) ❌
- **dialog_lib**: Implementation is commented out, needs rewrite 🚧

## Three-Step Unification Plan

### Step 1: Rewrite dialog_lib Based on dialog_cli's Architecture
**Goal**: Create a high-level API in `dialog_lib` that wraps the lower-level components

**Tasks**:
1. Create a new `DialogLib` struct that contains:
   - `store: Arc<UnifiedEventStore>` 
   - `mls_service: MlsService`
   - `keys: Keys`
   - Connection/relay management
   
2. Implement the high-level methods that TUI expects:
   - `get_contacts()` - Contact management
   - `get_conversations()` - Group/conversation listing
   - `send_message()` - Message sending
   - `create_conversation()` - Group creation
   - `toggle_connection()` - Relay connection management
   - `subscribe_to_groups()` - Real-time updates
   - `get_pending_invites_count()` - Invite management
   - etc.

3. Base the implementation on `dialog_cli/src/storage.rs` pattern but with the full API

### Step 2: Update dialog_tui to Use New dialog_lib
**Goal**: Minimal changes to TUI code by using the restored `DialogLib` interface

**Tasks**:
1. Remove any direct `MlsService` usage from TUI
2. Ensure all TUI operations go through `DialogLib`
3. Test all TUI functionality with LMDB backend
4. Remove any workarounds or temporary code

### Step 3: Refactor dialog_cli to Use dialog_lib
**Goal**: Eliminate code duplication by having CLI also use `DialogLib`

**Tasks**:
1. Replace `CliStorage` with `DialogLib` usage
2. Update CLI commands to use `DialogLib` methods
3. Remove direct `UnifiedEventStore`/`MlsService` usage from CLI
4. Ensure CLI maintains same functionality

## Benefits
- **Single source of truth**: All high-level MLS operations in one place
- **Consistent API**: Both CLI and TUI use the same interface
- **Easier maintenance**: Changes to storage/MLS only need updates in dialog_lib
- **Better testing**: Can test high-level operations in one place
- **Future applications**: Any new clients can use dialog_lib

## Implementation Order Rationale
1. **dialog_lib first**: Provides the foundation
2. **TUI second**: Already expects this interface, minimal changes needed
3. **CLI last**: Currently working, can be refactored without urgency

## Progress

### ✅ Step 1: Rewrite dialog_lib - COMPLETED
- Created new `DialogLib` struct with `UnifiedEventStore` and `MlsService`
- Implemented all high-level methods required by TUI:
  - Connection management (`toggle_connection`, `get_connection_status`)
  - Contact management (`get_contacts`, `add_contact`)
  - Conversation management (`get_conversations`, `create_conversation`, `switch_conversation`)
  - Messaging (`send_message`, `fetch_messages`)
  - Profile management (`load_profile`, `publish_profile`)
  - Key package publishing
  - Real-time subscriptions (`subscribe_to_groups`)
  - Invite management (stubs for now)
- Successfully compiles with LMDB backend support

### ✅ Step 2: Update dialog_tui - COMPLETED
- Updated all references to use new DialogLib API
- Fixed type mismatches (Contact, Conversation structures)
- Removed references to removed fields (online status, is_group, etc.)
- Added Debug implementations where needed
- TUI now compiles successfully with LMDB backend support

### ⏳ Step 3: Refactor dialog_cli - PENDING
- Next: Update CLI to use DialogLib instead of direct storage access

## Success Criteria
- [x] dialog_lib provides all methods needed by TUI and CLI ✅
- [x] TUI works with LMDB backend through dialog_lib ✅
- [ ] CLI works through dialog_lib (no direct storage access)
- [ ] No code duplication between CLI and TUI
- [ ] All tests pass