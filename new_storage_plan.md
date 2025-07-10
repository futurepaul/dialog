# New Storage Implementation Status

## Overview

We've implemented a new unified event store architecture that replaces the complex NostrMlsStorage abstraction with a simpler event-based approach. This document outlines what's been completed and what remains to be done.

## Architecture Summary

The new architecture consists of three main components:

1. **UnifiedEventStore** - Immutable event storage with built-in deduplication
2. **MlsProcessor** - Stateless MLS operations as pure functions
3. **UnifiedMlsService** - Service layer that combines storage and processing

## What's Been Implemented

### 1. UnifiedEventStore (`dialog_lib/src/unified_store.rs`)

**Status: ✅ Basic implementation complete**

- Currently uses in-memory storage (Vec<Event> behind RwLock)
- Automatic event deduplication by ID
- Event querying with filters
- MLS state caching as encrypted custom events
- Custom event kinds for caching:
  - `KIND_DECRYPTED_MESSAGE_CACHE` (29001)
  - `KIND_GROUP_STATE_CACHE` (29002)
  - `KIND_PROCESSING_CHECKPOINT` (29003)

**Key Methods:**
- `store_event()` - Store with automatic deduplication
- `query_events()` - Query with nostr filters
- `cache_mls_state()` - Cache encrypted MLS state
- `get_cached_mls_state()` - Retrieve cached state
- `get_mls_events_for_group()` - Get all MLS events for a group

**TODO:**
- Add actual LMDB support (currently stubbed out)
- Implement proper event filtering (currently uses basic filter matching)
- Add bloom filters for existence checks
- Implement cache pruning/expiration

### 2. MlsProcessor (`dialog_lib/src/mls_processor.rs`)

**Status: ⚠️ Skeleton implementation with placeholders**

**Implemented Structure:**
- `MlsProcessor` - Main processor struct
- `MlsGroupManager` - Manages processor and groups
- `ProcessingResult` - Batch processing results
- Event sorting by dependency (KeyPackage → Welcome → GiftWrap → GroupMessage)

**Key Methods with Placeholders:**
- `process_events()` - Main batch processing method
- `process_welcome()` - TODO: Actual MLS welcome processing
- `process_group_message()` - TODO: Actual MLS decryption
- `create_group()` - TODO: Actual group creation
- `send_message()` - TODO: Actual MLS encryption

**TODO:**
- Integrate with actual nostr_mls crate for cryptographic operations
- Implement proper welcome message processing
- Implement message encryption/decryption
- Add key package management
- Handle gift wrap processing

### 3. UnifiedMlsService (`dialog_lib/src/unified_service.rs`)

**Status: ✅ Service layer implemented**

Implements the `MlsService` trait with:
- Connection management
- Contact/conversation management
- Message sending/receiving
- Group creation and invites
- Real-time subscriptions

**Key Features:**
- Uses UnifiedEventStore for persistence
- Delegates MLS operations to MlsProcessor
- Maintains compatibility with existing MlsService interface
- Handles UI updates via channels

**TODO:**
- Implement `refresh_subscriptions()` method (currently missing)
- Fix type mismatches with nostr_sdk imports
- Add proper error handling for MLS operations

### 4. Integration with dialog_lib (`dialog_lib/src/lib.rs`)

**Status: ✅ Updated to use new system**

- `DialogLib::new()` now creates UnifiedMlsService
- Storage backend selection works (Memory/SQLite)
- All factory methods updated

## What's Left To Do

### 1. Fix Compilation Issues

**Current Errors:**
- Import issues with nostr_sdk types
- Missing trait implementations
- Type mismatches between nostr and nostr_sdk crates

**Files to fix:**
- `unified_store.rs` - Fix Tag construction, event field access
- `mls_processor.rs` - Fix GroupId imports
- `unified_service.rs` - Fix missing imports

### 2. Complete MLS Integration

**Required Integration Points:**

```rust
// In MlsProcessor, integrate with:
use nostr_mls::{NostrMls, GroupId};
use nostr_mls_storage::NostrMlsStorageProvider;

// Key operations to implement:
- NostrMls::new() - Initialize MLS
- NostrMls::create_group() - Create MLS groups
- NostrMls::process_welcome() - Process welcomes
- NostrMls::process_message() - Decrypt messages
- NostrMls::create_message() - Encrypt messages
```

### 3. Update Binaries

**dialog_cli** (`dialog_cli/src/main.rs`):
- Remove NostrMlsStorage usage
- Update to use UnifiedMlsService
- Update storage initialization

**dialog_tui** (`dialog_tui/src/app.rs`):
- Update to use new service interface
- Remove direct storage access
- Update message handling

### 4. Remove Old Code

**Files to remove:**
- `dialog_lib/src/storage.rs` - Old storage abstraction
- `dialog_lib/src/mls_service.rs` - Old service implementation
- References to `NostrMlsStorage` enum
- References to `RealMlsService`

### 5. Testing

**Manual Testing** (per `integration/README.md`):
1. Start local relay: `nak serve --verbose`
2. Test dialog_tui with Alice
3. Test dialog_cli with Bob
4. Verify group creation, invites, and messaging

**Key Test Scenarios:**
- Message deduplication
- Group creation and invites
- Bidirectional messaging
- State persistence (SQLite backend)
- Recovery after restart

## Migration Path

1. **Phase 1** ✅: Create new storage and processor structure
2. **Phase 2** (Current): Fix compilation issues and imports
3. **Phase 3**: Integrate real MLS operations
4. **Phase 4**: Update CLI and TUI binaries
5. **Phase 5**: Remove old abstractions
6. **Phase 6**: Test and optimize

## Key Design Decisions

1. **Event-based storage**: All data stored as Nostr events
2. **Stateless processing**: MLS operations as pure functions
3. **Encrypted caching**: Processing results cached as encrypted events
4. **Automatic deduplication**: Event IDs ensure uniqueness
5. **Backwards compatibility**: Maintains MlsService trait interface

## Resources and References

### Nostr MLS Crate
- Location: `https://github.com/rust-nostr/nostr` (rev c4d16c691f5bc03448cf95bb8b2f59f7d5d0ca79)
- Key modules: `nostr_mls`, `nostr_mls_storage`, `nostr_mls_memory_storage`, `nostr_mls_sqlite_storage`

### Current Storage Implementations
- Memory: `nostr_mls_memory_storage::NostrMlsMemoryStorage`
- SQLite: `nostr_mls_sqlite_storage::NostrMlsSqliteStorage`

### Key Traits
- `MlsService` - Main service interface (`dialog_lib/src/service.rs`)
- `NostrMlsStorageProvider` - Storage trait from nostr_mls

### Event Kinds
- `Kind::MlsKeyPackage` - Key packages for group creation
- `Kind::MlsGroupMessage` - Encrypted group messages
- `Kind::MlsWelcome` - Group invitations
- `Kind::GiftWrap` - NIP-59 wrapped messages
- Custom kinds 29001-29003 - Cached state

## Next Steps

1. Fix the compilation errors in the three new files
2. Add proper MLS cryptographic operations to MlsProcessor
3. Test basic event storage and retrieval
4. Update dialog_cli to use new system
5. Run integration tests
6. Remove old code once everything works

The foundation is in place - we just need to connect the pieces and add the actual MLS operations.