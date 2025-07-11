# Dialog MLS Integration Plan

## Architecture Overview

dialog_mls is a **stateless utility library** that provides MLS cryptographic operations. It performs MLS functions but doesn't manage state - that's dialog_lib's responsibility.

dialog_lib is the **stateful application layer** that:
- Stores all state in LMDB (single source of truth)
- Uses custom Nostr events for internal metadata storage
- Avoids in-memory caches or hidden state
- Orchestrates MLS operations through dialog_mls

## Core Principles

1. **LMDB as Single Source of Truth**
   - All group state, keys, messages stored in LMDB
   - No in-memory caches that could get out of sync
   - Crash-resistant and consistent

2. **Event-Sourced MLS State**
   - Use custom Nostr event kinds for MLS metadata
   - Store but don't publish these internal events
   - Enables replay, debugging, and audit trails

3. **Stateless MLS Operations**
   - dialog_mls performs operations given inputs
   - Returns results and state updates
   - dialog_lib persists the results

## Custom Event Kinds for MLS

### Internal Event Kinds (10000+ range, never published)

```rust
// MLS Group State Events
const KIND_MLS_GROUP_STATE: Kind = Kind::Custom(10100);      // Stores serialized group ID
const KIND_MLS_KEY_PACKAGE: Kind = Kind::Custom(10101);      // Stores user's key packages
const KIND_MLS_WELCOME: Kind = Kind::Custom(10102);          // Stores welcome messages
const KIND_MLS_GROUP_INFO: Kind = Kind::Custom(10103);       // Stores group metadata
const KIND_MLS_EPOCH_SECRETS: Kind = Kind::Custom(10104);    // Stores exporter secrets by epoch

// MLS Message Events  
const KIND_MLS_APPLICATION_MSG: Kind = Kind::Custom(10200);  // Encrypted messages
const KIND_MLS_COMMIT: Kind = Kind::Custom(10201);           // Group commits
const KIND_MLS_PROPOSAL: Kind = Kind::Custom(10202);         // Group proposals
```

### Event Storage Patterns

```rust
// Example: Storing MLS Group State
{
  "kind": 10100,
  "pubkey": "<user_pubkey>",
  "created_at": 1234567890,
  "tags": [
    ["d", "<group_id>"],                    // d-tag for replaceable events
    ["mls_epoch", "42"],                    // Current epoch
    ["mls_group_type", "dialog"]            // Group type identifier
  ],
  "content": "<base64_serialized_group_id>", // Just the group ID, not full state
  "id": "...",
  "sig": "..."
}

// Example: Storing Key Package
{
  "kind": 10101,
  "pubkey": "<user_pubkey>",
  "created_at": 1234567890,
  "tags": [
    ["d", "<key_package_hash>"],            // Unique identifier
    ["expiry", "1234567890"],               // When it expires
    ["credential_type", "basic"]
  ],
  "content": "<base64_key_package>",
  "id": "...",
  "sig": "..."
}
```

## Implementation Status

### ✅ Phase 1: Storage Layer (Complete)
1. ✅ Add MLS databases to LMDB schema
2. ✅ Define custom event kinds and structures
3. ✅ Implement storage/retrieval methods in UnifiedEventStore

### ✅ Phase 2: MLS Service (Complete)
1. ✅ Create MlsService struct
2. ✅ Implement key package lifecycle management
3. ✅ Implement group creation flow
4. ✅ Implement message encryption/decryption flow

### 🚧 Phase 3: Integration (In Progress)
1. ✅ Wire MlsService into UnifiedService
2. ✅ Update message handlers for MLS messages
3. ✅ Add MLS group management to contact/conversation flows
4. 🚧 Handle welcome message processing (needs API fixes)
5. 🚧 Fix compilation errors and type mismatches

### ⏳ Phase 4: Testing (Pending)
1. ⏳ Integration tests with real LMDB
2. ⏳ Multi-user scenarios
3. ⏳ Crash recovery tests
4. ⏳ Performance benchmarks

## Architecture Changes from Original Plan

### Storage Approach
- **Original**: Store serialized MlsGroupState structs
- **Current**: Store raw serialized group data from dialog_mls
- **Reason**: dialog_mls::MlsGroupState doesn't implement Serialize/Deserialize

### API Differences
- **Original**: Expected dialog_mls to mirror nostr-mls API
- **Current**: dialog_mls has different method signatures requiring SignatureKeyPair
- **Impact**: MlsService acts as adapter layer between the APIs

### State Management
- **Original**: Pass group_id to operations
- **Current**: Pass serialized group state to operations
- **Benefit**: More explicit state management, no hidden lookups

## Key Implementation Files

### Core Integration
- `dialog_lib/src/mls_service.rs` - Bridges dialog_mls and UnifiedEventStore
- `dialog_lib/src/mls_events.rs` - Custom Nostr event definitions
- `dialog_lib/src/mls_processor/operations.rs` - MLS operations wrapper

### Storage Layer
- `dialog_lib/src/unified_store.rs` - Extended with MLS storage methods
- `dialog_lib/src/unified_store/lmdb_backend.rs` - Added MLS-specific databases

### Service Layer
- `dialog_lib/src/unified_service.rs` - Integrated MlsService
- `dialog_lib/src/mls_processor/pipeline.rs` - Updated for new MLS operations

## Benefits of This Architecture

1. **Single Source of Truth**: LMDB stores everything, no state synchronization issues
2. **Crash Resistant**: Can resume from any point by reading LMDB
3. **Debuggable**: All MLS operations create events that can be inspected
4. **Replayable**: Can rebuild state by replaying events
5. **Extensible**: Easy to add new MLS metadata without schema changes
6. **Offline-First**: Everything works locally, sync when online

## Security Considerations

1. **Key Storage**: Key packages and secrets only in LMDB, never in memory longer than needed
2. **Event Privacy**: Internal MLS events (10000+ kinds) never published to relays
3. **Epoch Secret Rotation**: Old epoch secrets cleaned up after reasonable delay
4. **Access Control**: LMDB permissions restrict access to MLS databases

## Next Steps

1. Fix remaining compilation errors
2. Update tests to use dialog_mls
3. Implement proper error handling for new APIs
4. Add integration tests
5. Performance optimization