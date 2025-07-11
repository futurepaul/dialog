# Dialog MLS Integration Analysis & Migration Plan

## Current Architecture Overview

### dialog_lib MLS Components

The current MLS implementation in dialog_lib consists of several key components:

1. **mls_processor/** - Core MLS processing logic
   - `mod.rs` - Main processor entry point with `MlsProcessor` and `MlsGroupManager`
   - `operations.rs` - Stateless MLS operations (process_welcome, decrypt_message, create_group, etc.)
   - `pipeline.rs` - Event processing pipeline with dependency resolution
   - `dependency_resolver.rs` - Sorts events by processing order and identifies missing dependencies

2. **unified_store.rs** - Event storage with MLS state caching
   - Stores Nostr events and MLS-specific state
   - Caches group states, decrypted messages, and processing checkpoints
   - Uses LMDB backend for persistence

3. **unified_service.rs** - High-level service implementation
   - Implements the `MlsService` trait
   - Manages connections, groups, and message processing
   - Handles real-time event subscriptions

### Key Observations

1. **Event-Sourced Architecture**: The system processes Nostr events containing MLS data rather than using MLS directly. This is evident in:
   - Events of types: `Kind::MlsKeyPackage`, `Kind::MlsWelcome`, `Kind::MlsGroupMessage`, `Kind::GiftWrap`
   - State is derived from processing these events in order

2. **Simulated MLS Operations**: The current `operations.rs` contains placeholder implementations:
   - `process_welcome()` extracts data from Nostr event tags rather than actual MLS Welcome messages
   - `decrypt_message()` simulates double encryption (NIP-44 + MLS) but doesn't perform actual MLS decryption
   - `create_group()` generates placeholder welcome messages

3. **State Management**: 
   - MLS group state is stored as `MlsGroupState` with fields like group_id, epoch, members, exporter_secrets
   - State is cached in the unified store and retrieved when processing events

4. **Missing Vendored nostr-mls**: Comments throughout indicate the intention to use vendored nostr-mls for actual cryptographic operations

## dialog_mls Architecture

The new dialog_mls crate provides:

1. **Stateless Design**: No storage trait constraints, explicit state management
2. **Proper MLS Operations**: Uses OpenMLS 0.6 for actual cryptographic operations
3. **Key Components**:
   - `DialogMls` - Main struct without storage parameters
   - `MlsGroupState` - Explicit state that callers manage
   - `DialogMlsProvider` - Custom crypto provider with memory storage
   - Result types that include both operation results and state updates

## Migration Strategy

### Phase 1: Replace Simulated Operations with Real MLS

**Goal**: Replace placeholder implementations in `operations.rs` with actual MLS operations using dialog_mls.

**Steps**:

1. **Add dialog_mls dependency** to dialog_lib
   ```toml
   [dependencies]
   dialog_mls = { path = "../dialog_mls" }
   ```

2. **Update `operations.rs`** to use dialog_mls:
   - Replace `process_welcome()` to actually deserialize and process MLS Welcome messages
   - Update `decrypt_message()` to perform real MLS decryption
   - Fix `create_group()` to generate proper MLS Welcome messages
   - Update `encrypt_message()` to use real MLS encryption

3. **Key Changes**:
   ```rust
   // In operations.rs
   use dialog_mls::{DialogMls, MlsGroupState as DmGroupState, JoinGroupResult};

   pub struct MlsOperations {
       mls: DialogMls,
   }

   impl MlsOperations {
       pub fn new() -> Self {
           Self {
               mls: DialogMls::new(),
           }
       }

       pub fn process_welcome(
           welcome_event: &Event,
           recipient_keys: &Keys,
       ) -> Result<ProcessedWelcome, String> {
           // Extract serialized welcome from event content
           let welcome_bytes = hex::decode(&welcome_event.content)?;
           
           // Use dialog_mls to process the welcome
           let key_package = // ... load recipient's key package
           let join_result = self.mls.join_group_from_welcome(
               &welcome_bytes,
               key_package,
           )?;
           
           // Convert dialog_mls result to ProcessedWelcome
           ProcessedWelcome {
               group_id: join_result.group_state.group_id,
               epoch: join_result.group_state.epoch,
               members: // ... extract from group metadata
               // ...
           }
       }
   }
   ```

### Phase 2: Update State Management

**Goal**: Align state management between dialog_lib and dialog_mls.

**Steps**:

1. **Create State Conversion Layer**:
   - Map between `dialog_lib::MlsGroupState` and `dialog_mls::MlsGroupState`
   - Handle serialization/deserialization of MLS groups

2. **Update `unified_store.rs`**:
   - Store serialized MLS group data from dialog_mls
   - Add methods to load/save dialog_mls group states

3. **Update `pipeline.rs`**:
   - Maintain dialog_mls instance for cryptographic operations
   - Convert between state representations when loading/saving

### Phase 3: Integrate Key Package Management

**Goal**: Use dialog_mls for key package generation and management.

**Steps**:

1. **Update `MlsGroupManager::publish_key_packages()`**:
   - Use `dialog_mls::generate_key_package()` instead of placeholder
   - Properly serialize key packages for Nostr events

2. **Add Key Package Storage**:
   - Store generated key packages in unified_store
   - Track which key packages have been used

### Phase 4: Complete Integration

**Goal**: Full integration with proper error handling and testing.

**Steps**:

1. **Error Handling**:
   - Map dialog_mls errors to dialog_lib errors
   - Add proper error context for debugging

2. **Testing**:
   - Update existing tests to work with real MLS operations
   - Add integration tests for full message flow

3. **Performance Optimization**:
   - Consider caching loaded MLS groups
   - Optimize state serialization/deserialization

## Implementation Considerations

### Storage Challenge

dialog_mls uses `MemoryStorage` which doesn't persist across restarts. Solutions:

1. **Serialize Full State**: Store complete serialized MLS group state in unified_store
2. **Custom Storage Provider**: Implement a storage provider that uses unified_store
3. **Hybrid Approach**: Use memory storage but persist critical state elements

### Backwards Compatibility

- Existing placeholder events won't be compatible with real MLS
- Need migration path or version detection
- Consider supporting both old and new formats temporarily

### Security Considerations

- Proper key management for stored MLS state
- Secure deletion of old key packages
- Protection of exporter secrets

## Next Steps

1. **Proof of Concept**: Start with Phase 1, replacing one operation (e.g., `generate_key_package`)
2. **Incremental Migration**: Move operation by operation to reduce risk
3. **Testing Infrastructure**: Set up integration tests early
4. **Documentation**: Update inline documentation as we migrate

## Technical Debt to Address

1. **Remove Placeholders**: All simulated operations in operations.rs
2. **Proper Event Serialization**: Define clear formats for MLS data in Nostr events
3. **State Persistence**: Solve the MemoryStorage limitation
4. **Error Types**: Unify error handling across crates

## Benefits After Migration

1. **Real Security**: Actual MLS cryptography instead of placeholders
2. **Interoperability**: Compatible with other MLS implementations
3. **Maintainability**: Clear separation between MLS operations and application logic
4. **Testability**: Can test against MLS test vectors

## Risks and Mitigation

1. **Risk**: Breaking existing functionality
   - **Mitigation**: Comprehensive test suite before migration

2. **Risk**: Performance degradation
   - **Mitigation**: Benchmark before and after, optimize hot paths

3. **Risk**: State corruption during migration
   - **Mitigation**: Versioned state format, migration tools

## Timeline Estimate

- Phase 1: 2-3 days
- Phase 2: 2-3 days
- Phase 3: 1-2 days
- Phase 4: 2-3 days
- Testing & Documentation: 2-3 days

**Total: 2-3 weeks for complete migration**

## Conclusion

The migration from simulated MLS operations to real dialog_mls implementation is necessary for security and functionality. The phased approach allows for incremental progress while maintaining system stability. The key challenge is managing state persistence with the MemoryStorage limitation, but this can be addressed through careful state serialization.