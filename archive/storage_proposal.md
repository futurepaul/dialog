# Unified Event Store Storage Proposal for Nostr MLS

## Executive Summary

After extensive research and analysis of the current NostrMlsStorage architecture, I propose replacing the current abstraction with a unified event store approach using nostr-lmdb as the primary storage backend. This would treat MLS operations as pure functions over an immutable event log, eliminating the complex state management and deduplication issues currently plaguing the system.

## Current Architecture Problems

### 1. Abstraction Complexity
The current NostrMlsStorage abstraction tries to hide MLS-specific storage concerns but ends up creating a leaky abstraction that:
- Duplicates state tracking between `Message` and `ProcessedMessage`
- Requires multiple round trips for atomic operations
- Lacks transaction support for multi-step operations
- Forces the storage layer to understand MLS concepts (epochs, exporter secrets, etc.)

### 2. Deduplication Nightmares
As documented in `lessons_learned_mls_storage.md`, the current system suffers from:
- Messages appearing 2-4 times due to processing the same event multiple times
- Complex tracking of "displayed messages" in memory that doesn't persist
- Different code paths for real-time vs fetch that behave inconsistently
- The requirement to process your own messages locally creating duplicates when they return from relays

### 3. State Synchronization Issues
The current architecture maintains separate state in:
- OpenMLS storage (cryptographic state)
- NostrMlsStorage (message/group metadata)
- In-memory caches (displayed messages, last sync times)
- UI state (which messages have been shown)

This creates multiple sources of truth that can drift apart.

## Proposed Architecture: Unified Event Store

### Core Concept
Treat all Nostr events (regular and MLS) as an immutable log. MLS processing becomes a pure function that:
1. Reads events from the unified store
2. Processes them to extract/decrypt messages
3. Caches the results as encrypted events in the same store
4. Never modifies existing events

### Storage Layer: nostr-lmdb

**Why nostr-lmdb:**
- **Built for Nostr**: Native support for Nostr event types and queries
- **Deduplication built-in**: Automatically rejects duplicate events by ID
- **Fast**: LMDB provides memory-mapped performance
- **Mature**: Well-tested in production Nostr applications
- **Flexible**: Supports custom event kinds for MLS-specific data

**Why not ndb:**
- Alpha quality with unstable API
- Missing critical features (no delete/wipe support)
- Wraps C library adding complexity
- Less mature than nostr-lmdb

### Event Types

```rust
// Regular Nostr events stored as-is
Kind::TextNote           // Regular messages
Kind::Metadata          // User profiles
Kind::MlsKeyPackage     // Key packages
Kind::MlsGroupMessage   // Encrypted group messages
Kind::MlsWelcome       // Welcome messages
Kind::GiftWrap         // Gift-wrapped invites

// New custom kinds for cached MLS state
Kind::Custom(29001)    // Decrypted message cache
Kind::Custom(29002)    // Group state cache
Kind::Custom(29003)    // Processing checkpoint
```

### Architecture Diagram

```
┌─────────────────────────────────────────────────────────┐
│                    Application Layer                     │
├─────────────────────────────────────────────────────────┤
│                    MLS Processor                         │
│              (Pure Function, Stateless)                  │
├─────────────────────────────────────────────────────────┤
│                 Unified Event Store                      │
│                   (nostr-lmdb)                          │
│  ┌─────────────┐ ┌─────────────┐ ┌─────────────┐      │
│  │   Regular   │ │     MLS     │ │   Cached    │      │
│  │   Events    │ │   Events    │ │    State    │      │
│  └─────────────┘ └─────────────┘ └─────────────┘      │
└─────────────────────────────────────────────────────────┘
```

### Implementation Details

#### 1. Event Store Interface

```rust
pub struct UnifiedEventStore {
    db: NostrLMDB,
    keys: Keys,  // For encrypting cached state
}

impl UnifiedEventStore {
    // Store any Nostr event (automatic deduplication)
    pub async fn store_event(&self, event: Event) -> Result<()> {
        self.db.save_event(&event).await
    }
    
    // Query events with filters
    pub async fn query_events(&self, filter: Filter) -> Result<Vec<Event>> {
        self.db.query(filter).await
    }
    
    // Store encrypted cache entry
    pub async fn cache_mls_state(&self, 
        group_id: &GroupId, 
        state_type: MlsStateType,
        data: Vec<u8>
    ) -> Result<()> {
        // Encrypt the state data
        let encrypted = self.encrypt_for_self(&data)?;
        
        // Create a custom event for the cache
        let event = EventBuilder::new(
            Kind::Custom(29001 + state_type as u16),
            encrypted
        )
        .tag(Tag::custom("group", hex::encode(group_id)))
        .tag(Tag::custom("cached_at", Timestamp::now().to_string()))
        .sign_with_keys(&self.keys)?;
        
        self.store_event(event).await
    }
}
```

#### 2. MLS Processor as Pure Function

```rust
pub struct MlsProcessor {
    openmls_crypto: OpenMlsCrypto,  // Just crypto, no storage
}

impl MlsProcessor {
    // Process a batch of events and return results
    pub async fn process_events(
        &self,
        events: Vec<Event>,
        cached_state: Option<MlsState>
    ) -> ProcessingResult {
        let mut state = cached_state.unwrap_or_default();
        let mut results = ProcessingResult::new();
        
        for event in events {
            match self.process_single_event(&mut state, event) {
                Ok(output) => results.add_output(output),
                Err(e) => results.add_error(e),
            }
        }
        
        results.new_state = Some(state);
        results
    }
    
    // Pure function: event + state -> (new_state, output)
    fn process_single_event(
        &self,
        state: &mut MlsState,
        event: Event
    ) -> Result<ProcessingOutput> {
        // Process based on event kind
        // Updates state in-place, returns any decrypted messages
    }
}
```

#### 3. Message Deduplication

Deduplication becomes trivial with this approach:

```rust
// When sending a message:
let message_event = create_mls_message(...);
store.store_event(message_event.clone()).await?;  // Store once

// When receiving from relay:
store.store_event(message_event).await?;  // Automatically rejected if duplicate

// When querying messages:
let events = store.query_events(
    Filter::new()
        .kind(Kind::MlsGroupMessage)
        .custom_tag("h", group_id_hex)
).await?;
// Each event appears exactly once
```

#### 4. Caching Strategy

Cache MLS processing results as encrypted events:

```rust
// After processing a batch of messages
let cache_event = EventBuilder::new(
    Kind::Custom(29001),  // Decrypted message cache
    serde_json::to_string(&decrypted_messages)?
)
.tag(Tag::custom("group", group_id_hex))
.tag(Tag::custom("last_event", last_processed_event_id))
.encrypt_to(&self.keys.public_key())  // Encrypt to ourselves
.sign_with_keys(&self.keys)?;

store.store_event(cache_event).await?;
```

Benefits:
- Cache is automatically synced across devices
- Cache entries are immutable and timestamped
- Can query cache by group ID or timestamp
- Old cache entries can be pruned by date

### Migration Path

1. **Phase 1**: Implement UnifiedEventStore wrapper around nostr-lmdb
2. **Phase 2**: Create MlsProcessor for stateless processing
3. **Phase 3**: Migrate existing code to use new interfaces
4. **Phase 4**: Remove old NostrMlsStorage abstraction
5. **Phase 5**: Optimize with better caching strategies

### Advantages

1. **Simplicity**: One storage system for all events
2. **Deduplication**: Automatic at the storage layer
3. **Auditability**: Complete event history preserved
4. **Sync-friendly**: Cache as events enables multi-device sync
5. **Performance**: LMDB's memory-mapped files are fast
6. **Flexibility**: Can add new event types without schema changes

### Disadvantages

1. **Storage size**: Keeping all events forever uses more space
2. **Query complexity**: Some MLS-specific queries need custom indexes
3. **Cache invalidation**: Need strategies for pruning old cache entries
4. **Learning curve**: Different mental model from traditional storage

### Comparison with Current Issues

| Current Problem | Unified Event Store Solution |
|----------------|----------------------------|
| Duplicate messages | Event IDs guarantee uniqueness |
| Complex state tracking | Events are immutable, state is derived |
| No transactions | Event-based model doesn't need them |
| Abstraction leakage | Clean separation of storage and processing |
| Multiple code paths | Single query interface for all events |

### Implementation Considerations

#### Security
- Cached MLS state MUST be encrypted to the user's key
- Consider using separate keys for cache encryption
- Implement cache expiration to limit exposure window

#### Performance
- Initial processing might be slower without direct MLS storage
- Caching strategy crucial for good performance
- Consider bloom filters for quick existence checks

#### Compatibility
- Can run both systems in parallel during migration
- Export/import tools needed for existing data
- Careful testing of edge cases

### Alternative Approaches Considered

#### 1. Fix Current Abstraction
- Add transaction support
- Improve deduplication logic
- Better state synchronization

**Rejected because**: Adds more complexity to an already complex system

#### 2. Use Plain SQLite
- Direct SQL queries
- Full transaction support
- Custom schema

**Rejected because**: Loses Nostr-specific optimizations and deduplication

#### 3. Hybrid Approach
- nostr-lmdb for events
- SQLite for MLS state

**Rejected because**: Still has two storage systems to coordinate

### Conclusion

The unified event store approach using nostr-lmdb offers a cleaner, simpler architecture that aligns with Nostr's event-based model. By treating MLS processing as a pure function over an immutable event log, we eliminate entire classes of bugs related to state synchronization and deduplication.

The key insight is that MLS messages are just another type of Nostr event, and should be stored and queried as such. The complexity should be in the processing logic, not in the storage layer.

This proposal represents a significant architectural shift, but one that will result in a more maintainable, reliable, and performant system in the long run.