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

## Integration Architecture

### 1. UnifiedEventStore Extensions

Add MLS-specific storage operations to UnifiedEventStore:

```rust
impl UnifiedEventStore {
    // MLS Group Management
    pub async fn store_mls_group(&self, group_id: &[u8], epoch: u64) -> Result<()>;
    pub async fn load_mls_group(&self, group_id: &[u8]) -> Result<Option<MlsGroupState>>;
    pub async fn list_mls_groups(&self) -> Result<Vec<GroupId>>;
    
    // Key Package Management
    pub async fn store_key_package(&self, kp: &[u8], expiry: Timestamp) -> Result<()>;
    pub async fn get_valid_key_package(&self) -> Result<Option<Vec<u8>>>;
    pub async fn cleanup_expired_key_packages(&self) -> Result<usize>;
    
    // Welcome Message Queue
    pub async fn store_pending_welcome(&self, welcome: &[u8], from: PublicKey) -> Result<()>;
    pub async fn get_pending_welcomes(&self) -> Result<Vec<(PublicKey, Vec<u8>)>>;
    
    // Epoch Secrets (for NIP-44 encryption)
    pub async fn store_epoch_secret(&self, group_id: &[u8], epoch: u64, secret: &[u8]) -> Result<()>;
    pub async fn get_epoch_secret(&self, group_id: &[u8], epoch: u64) -> Result<Option<Vec<u8>>>;
}
```

### 2. MLS Service Layer

Create a new MLS service that bridges dialog_mls and UnifiedEventStore:

```rust
pub struct MlsService {
    mls: DialogMls,
    store: Arc<UnifiedEventStore>,
}

impl MlsService {
    /// Create a new MLS group
    pub async fn create_group(&self, config: NostrGroupConfigData) -> Result<GroupId> {
        // 1. Generate creator's key package if needed
        let creator_kp = self.ensure_key_package().await?;
        
        // 2. Call dialog_mls to create group
        let result = self.mls.create_group(&creator_identity, &creator_kp, config)?;
        
        // 3. Store in LMDB via custom events
        self.store.store_mls_group(&result.group_state.group_id, result.group_state.epoch).await?;
        self.store.store_event(result.group_info_event).await?;
        
        // 4. Store epoch secrets
        for (epoch, secret) in result.group_state.exporter_secrets {
            self.store.store_epoch_secret(&result.group_state.group_id, epoch, &secret).await?;
        }
        
        Ok(result.group_state.group_id)
    }
    
    /// Send a message to a group
    pub async fn send_message(&self, group_id: &[u8], content: &str) -> Result<EventId> {
        // 1. Load group state from LMDB
        let group_state = self.store.load_mls_group(group_id).await?
            .ok_or(Error::GroupNotFound)?;
        
        // 2. Encrypt message
        let result = self.mls.encrypt_message(
            &group_state.serialized_group,
            &self.get_signing_key().await?,
            content.as_bytes()
        )?;
        
        // 3. Create NIP-17 private message event
        let encrypted_event = self.create_nip17_event(
            &result.mls_ciphertext,
            group_id,
            result.epoch
        ).await?;
        
        // 4. Store locally and publish
        let event_id = self.store.store_and_broadcast_event(encrypted_event).await?;
        
        Ok(event_id)
    }
}
```

### 3. Storage Schema

LMDB databases for MLS data:

```rust
// In UnifiedEventStore initialization
const MLS_GROUPS_DB: &str = "mls_groups";           // group_id -> MlsGroupState
const MLS_KEY_PACKAGES_DB: &str = "mls_key_packages"; // pubkey -> Vec<KeyPackage>
const MLS_WELCOMES_DB: &str = "mls_welcomes";       // welcome_id -> (PublicKey, Welcome)
const MLS_EPOCH_SECRETS_DB: &str = "mls_epoch_secrets"; // (group_id, epoch) -> secret
```

### 4. Message Flow Examples

#### Creating a Group
```
User Request → MlsService
    ↓
dialog_mls.create_group() → GroupCreationResult
    ↓
Store in LMDB:
- KIND_MLS_GROUP_STATE event
- KIND_MLS_GROUP_INFO event  
- Epoch secrets in MLS_EPOCH_SECRETS_DB
    ↓
Publish KIND_MLS_GROUP_INFO to relays
```

#### Processing Incoming Messages
```
Relay Event → UnifiedEventStore
    ↓
Identify as MLS message (KIND_PRIVATE_MESSAGE)
    ↓
Load group state from LMDB
    ↓
dialog_mls.decrypt_message() → DecryptionResult
    ↓
If state changed: update KIND_MLS_GROUP_STATE
    ↓
Store decrypted content for UI
```

## Implementation Steps

### Phase 1: Storage Layer (Week 1)
1. Add MLS databases to LMDB schema
2. Define custom event kinds and structures
3. Implement storage/retrieval methods in UnifiedEventStore
4. Add migration for existing data if needed

### Phase 2: MLS Service (Week 1-2)
1. Create MlsService struct
2. Implement key package lifecycle management
3. Implement group creation flow
4. Implement message encryption/decryption flow

### Phase 3: Integration (Week 2)
1. Wire MlsService into UnifiedService
2. Update message handlers for MLS messages
3. Add MLS group management to contact/conversation flows
4. Handle welcome message processing

### Phase 4: Testing (Week 3)
1. Integration tests with real LMDB
2. Multi-user scenarios
3. Crash recovery tests
4. Performance benchmarks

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

## Future Enhancements

1. **Backup/Restore**: Export/import MLS state for account recovery
2. **Multi-Device**: Sync MLS state between user's devices
3. **Admin Tools**: CLI commands to inspect/repair MLS state
4. **Analytics**: Track MLS operations for debugging without compromising privacy