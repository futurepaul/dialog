# Unified Event Store - Product Requirements Document

## Executive Summary

This PRD outlines the implementation plan for a unified event store architecture that replaces the existing NostrMlsStorage abstraction. The new system uses an event-sourcing approach where all data is stored as Nostr events, with MLS operations performed as stateless functions.

## Core Principles

1. **Small, Testable Components**: Each piece should work independently with comprehensive unit tests
2. **Incremental Development**: Build and test each layer before moving to the next
3. **Local Testing First**: Use `nak serve --verbose` for rapid iteration without external dependencies
4. **Event-Driven Architecture**: All state changes are events that can be replayed and verified

## Development Environment Setup

### Local Nostr Relay

```bash
# Start local relay for testing
nak serve --verbose
# Relay available at ws://localhost:10547
```

### Vendor Reference Code

```bash
# Add to .gitignore
echo "vendor/" >> .gitignore

# Clone nostr crate for reference
git clone https://github.com/rust-nostr/nostr vendor/nostr
cd vendor/nostr
git checkout c4d16c691f5bc03448cf95bb8b2f59f7d5d0ca79
```

## Phase 1: Event Store Foundation (Week 1)

### 1.1 Basic Event Storage

**File**: `dialog_lib/src/unified_store.rs`

```rust
#[cfg(test)]
mod tests {
    use super::*;
    
    #[tokio::test]
    async fn test_event_deduplication() {
        let store = UnifiedEventStore::new_memory();
        let event = create_test_event("test_id", Kind::TextNote);
        
        // Store same event twice
        store.store_event(event.clone()).await.unwrap();
        store.store_event(event.clone()).await.unwrap();
        
        // Should only have one copy
        let events = store.query_events(vec![]).await.unwrap();
        assert_eq!(events.len(), 1);
    }
    
    #[tokio::test]
    async fn test_event_filtering() {
        let store = UnifiedEventStore::new_memory();
        
        // Store different kinds of events
        store.store_event(create_test_event("1", Kind::TextNote)).await.unwrap();
        store.store_event(create_test_event("2", Kind::MlsKeyPackage)).await.unwrap();
        store.store_event(create_test_event("3", Kind::MlsGroupMessage)).await.unwrap();
        
        // Query by kind
        let filter = Filter::new().kind(Kind::MlsKeyPackage);
        let events = store.query_events(vec![filter]).await.unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind(), Kind::MlsKeyPackage);
    }
    
    #[tokio::test]
    async fn test_mls_state_caching() {
        let store = UnifiedEventStore::new_memory();
        let group_id = "test_group".as_bytes();
        let state_data = b"encrypted_state_data";
        
        // Cache state
        store.cache_mls_state(
            group_id,
            MlsStateType::GroupState,
            state_data
        ).await.unwrap();
        
        // Retrieve state
        let cached = store.get_cached_mls_state(
            group_id,
            MlsStateType::GroupState
        ).await.unwrap();
        
        assert_eq!(cached, Some(state_data.to_vec()));
    }
}
```

**Testing Strategy**:
1. Run unit tests: `cargo test unified_store`
2. Test with local relay:
   ```rust
   #[tokio::test]
   async fn test_with_local_relay() {
       let client = Client::new(&Keys::generate());
       client.add_relay("ws://localhost:10547").await.unwrap();
       client.connect().await;
       
       let store = UnifiedEventStore::new_memory();
       let event = EventBuilder::text_note("test", &[]).to_event(&keys).unwrap();
       
       // Store locally
       store.store_event(event.clone()).await.unwrap();
       
       // Publish to relay
       client.send_event(event).await.unwrap();
   }
   ```

### 1.2 LMDB Backend Implementation

**File**: `dialog_lib/src/unified_store/lmdb_backend.rs`

```rust
use heed::{Database, Env, EnvOpenOptions};
use heed::types::{Str, SerdeJson};

pub struct LmdbBackend {
    env: Env,
    events: Database<Str, SerdeJson<Event>>,
    index_by_kind: Database<SerdeJson<(Kind, Timestamp)>, Str>,
    index_by_author: Database<SerdeJson<(PublicKey, Timestamp)>, Str>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;
    
    #[test]
    fn test_lmdb_persistence() {
        let temp_dir = TempDir::new().unwrap();
        let backend = LmdbBackend::new(temp_dir.path()).unwrap();
        
        // Write event
        let event = create_test_event("test", Kind::TextNote);
        backend.store_event(&event).unwrap();
        
        // Read back
        let retrieved = backend.get_event("test").unwrap();
        assert_eq!(retrieved, Some(event));
    }
    
    #[test]
    fn test_lmdb_indexing() {
        let temp_dir = TempDir::new().unwrap();
        let backend = LmdbBackend::new(temp_dir.path()).unwrap();
        
        // Store multiple events
        for i in 0..100 {
            let event = create_test_event(&format!("event_{}", i), Kind::TextNote);
            backend.store_event(&event).unwrap();
        }
        
        // Query by index
        let events = backend.query_by_kind(Kind::TextNote, 50).unwrap();
        assert_eq!(events.len(), 50);
    }
}
```

## Phase 2: MLS Processor Core (Week 2)

### 2.1 Event Dependency Resolution

**File**: `dialog_lib/src/mls_processor/dependency_resolver.rs`

```rust
pub struct DependencyResolver;

impl DependencyResolver {
    /// Sort events by processing order based on dependencies
    pub fn sort_events(events: Vec<Event>) -> Vec<Event> {
        // KeyPackage -> Welcome -> GiftWrap -> GroupMessage
        events.into_iter()
            .sorted_by_key(|e| match e.kind() {
                Kind::MlsKeyPackage => 0,
                Kind::MlsWelcome => 1,
                Kind::GiftWrap => 2,
                Kind::MlsGroupMessage => 3,
                _ => 4,
            })
            .collect()
    }
    
    /// Find missing dependencies for an event
    pub fn find_missing_dependencies(
        event: &Event,
        store: &UnifiedEventStore,
    ) -> Vec<EventId> {
        match event.kind() {
            Kind::MlsGroupMessage => {
                // Check if we have the group state
                let group_id = extract_group_id(event);
                if store.get_cached_mls_state(&group_id, MlsStateType::GroupState).is_none() {
                    // Need welcome message first
                    vec![/* find welcome event id */]
                } else {
                    vec![]
                }
            }
            _ => vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_event_sorting() {
        let events = vec![
            create_test_event("1", Kind::MlsGroupMessage),
            create_test_event("2", Kind::MlsKeyPackage),
            create_test_event("3", Kind::MlsWelcome),
            create_test_event("4", Kind::GiftWrap),
        ];
        
        let sorted = DependencyResolver::sort_events(events);
        
        assert_eq!(sorted[0].kind(), Kind::MlsKeyPackage);
        assert_eq!(sorted[1].kind(), Kind::MlsWelcome);
        assert_eq!(sorted[2].kind(), Kind::GiftWrap);
        assert_eq!(sorted[3].kind(), Kind::MlsGroupMessage);
    }
}
```

### 2.2 Stateless MLS Operations

**File**: `dialog_lib/src/mls_processor/operations.rs`

Reference the vendored nostr crate:
```rust
// Reference: vendor/nostr/crates/nostr-mls/src/lib.rs
// Key operations we need to implement:
// - process_welcome_message()
// - decrypt_group_message()
// - create_encrypted_message()
```

```rust
use nostr_mls::{GroupId, MlsCredential};

pub struct MlsOperations;

impl MlsOperations {
    /// Process a welcome message and return the group state
    pub fn process_welcome(
        welcome_bytes: &[u8],
        key_package: &[u8],
        identity_key: &SecretKey,
    ) -> Result<GroupState> {
        // Implementation referencing vendor/nostr/crates/nostr-mls/src/welcome.rs
        todo!()
    }
    
    /// Decrypt a group message using cached state
    pub fn decrypt_message(
        message_bytes: &[u8],
        group_state: &GroupState,
    ) -> Result<PlaintextMessage> {
        // Implementation referencing vendor/nostr/crates/nostr-mls/src/group.rs
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[tokio::test]
    async fn test_welcome_processing() {
        // Create test welcome message
        let welcome = create_test_welcome();
        let key_package = create_test_key_package();
        let identity = Keys::generate();
        
        let group_state = MlsOperations::process_welcome(
            &welcome,
            &key_package,
            &identity.secret_key()
        ).unwrap();
        
        assert!(!group_state.group_id.is_empty());
    }
}
```

## Phase 3: Integration Layer (Week 3)

### 3.1 Batch Processing Pipeline

**File**: `dialog_lib/src/mls_processor/pipeline.rs`

```rust
pub struct ProcessingPipeline {
    resolver: DependencyResolver,
    operations: MlsOperations,
}

impl ProcessingPipeline {
    pub async fn process_batch(
        &self,
        events: Vec<Event>,
        store: &UnifiedEventStore,
    ) -> ProcessingResult {
        let sorted = self.resolver.sort_events(events);
        let mut results = ProcessingResult::default();
        
        for event in sorted {
            match self.process_single_event(event, store).await {
                Ok(output) => results.successful.push(output),
                Err(e) => results.failed.push((event.id, e)),
            }
        }
        
        results
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[tokio::test]
    async fn test_batch_processing() {
        let pipeline = ProcessingPipeline::new();
        let store = UnifiedEventStore::new_memory();
        
        // Create a complete message flow
        let key_package = create_key_package_event();
        let welcome = create_welcome_event();
        let message = create_group_message_event();
        
        let events = vec![message, welcome, key_package]; // Wrong order
        let results = pipeline.process_batch(events, &store).await;
        
        // Should process in correct order
        assert_eq!(results.successful.len(), 3);
        assert_eq!(results.failed.len(), 0);
    }
}
```

### 3.2 Local Relay Integration Tests

**File**: `dialog_lib/tests/local_relay_integration.rs`

```rust
use dialog_lib::{UnifiedEventStore, MlsProcessor};
use nostr_sdk::{Client, Keys};

#[tokio::test]
async fn test_full_message_flow_with_relay() {
    // Start with: nak serve --verbose
    let relay_url = "ws://localhost:10547";
    
    // Create Alice and Bob
    let alice_keys = Keys::generate();
    let bob_keys = Keys::generate();
    
    let alice_client = Client::new(&alice_keys);
    let bob_client = Client::new(&bob_keys);
    
    alice_client.add_relay(relay_url).await.unwrap();
    bob_client.add_relay(relay_url).await.unwrap();
    
    alice_client.connect().await;
    bob_client.connect().await;
    
    // Alice creates group
    let alice_store = UnifiedEventStore::new_memory();
    let alice_processor = MlsProcessor::new(&alice_keys);
    
    let group_id = alice_processor.create_group(
        "Test Group",
        vec![bob_keys.public_key()],
        &alice_store
    ).await.unwrap();
    
    // Publish events to relay
    let events = alice_store.get_unpublished_events().await.unwrap();
    for event in events {
        alice_client.send_event(event).await.unwrap();
    }
    
    // Bob receives and processes
    let bob_store = UnifiedEventStore::new_memory();
    let bob_processor = MlsProcessor::new(&bob_keys);
    
    // Subscribe to events
    let subscription = Filter::new()
        .kinds(vec![Kind::MlsKeyPackage, Kind::MlsWelcome, Kind::GiftWrap])
        .author(alice_keys.public_key());
    
    let events = bob_client.get_events_of(vec![subscription], None).await.unwrap();
    
    // Process received events
    let results = bob_processor.process_events(events, &bob_store).await;
    assert!(results.failed.is_empty());
    
    // Bob should now be in the group
    let groups = bob_store.get_groups().await.unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].id, group_id);
}
```

## Phase 4: Service Layer (Week 4)

### 4.1 Unified Service Implementation

**File**: `dialog_lib/src/unified_service/implementation.rs`

```rust
#[cfg(test)]
mod tests {
    use super::*;
    
    #[tokio::test]
    async fn test_service_message_flow() {
        let service = UnifiedMlsService::new_memory();
        
        // Create conversation
        let alice_keys = Keys::generate();
        let bob_keys = Keys::generate();
        
        let conversation_id = service.create_conversation(
            "Test Chat",
            vec![bob_keys.public_key()],
            &alice_keys
        ).await.unwrap();
        
        // Send message
        let message_id = service.send_message(
            &conversation_id,
            "Hello Bob!",
            &alice_keys
        ).await.unwrap();
        
        // Verify message stored
        let messages = service.get_messages(&conversation_id).await.unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].content, "Hello Bob!");
    }
    
    #[tokio::test]
    async fn test_service_with_persistence() {
        let temp_dir = TempDir::new().unwrap();
        let service = UnifiedMlsService::new_sqlite(temp_dir.path()).await.unwrap();
        
        // Create and send message
        let keys = Keys::generate();
        let conv_id = service.create_conversation("Test", vec![], &keys).await.unwrap();
        service.send_message(&conv_id, "Test message", &keys).await.unwrap();
        
        // Create new service instance
        drop(service);
        let service2 = UnifiedMlsService::new_sqlite(temp_dir.path()).await.unwrap();
        
        // Verify persistence
        let messages = service2.get_messages(&conv_id).await.unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].content, "Test message");
    }
}
```

## Phase 5: Performance Optimization (Week 5)

### 5.1 Bloom Filters for Deduplication

**File**: `dialog_lib/src/unified_store/bloom_filter.rs`

```rust
use bloom::{BloomFilter, ASMS};

pub struct EventBloomFilter {
    filter: BloomFilter,
    false_positive_rate: f64,
}

impl EventBloomFilter {
    pub fn new(expected_items: usize) -> Self {
        let false_positive_rate = 0.01;
        let filter = BloomFilter::with_rate(false_positive_rate, expected_items);
        
        Self {
            filter,
            false_positive_rate,
        }
    }
    
    pub fn might_contain(&self, event_id: &EventId) -> bool {
        self.filter.contains(&event_id.as_bytes())
    }
    
    pub fn insert(&mut self, event_id: &EventId) {
        self.filter.insert(&event_id.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_bloom_filter_accuracy() {
        let mut filter = EventBloomFilter::new(10000);
        let mut false_positives = 0;
        let test_count = 1000;
        
        // Insert known IDs
        for i in 0..test_count {
            let id = EventId::new(&format!("known_{}", i));
            filter.insert(&id);
        }
        
        // Test for false positives
        for i in 0..test_count {
            let id = EventId::new(&format!("unknown_{}", i));
            if filter.might_contain(&id) {
                false_positives += 1;
            }
        }
        
        let actual_rate = false_positives as f64 / test_count as f64;
        assert!(actual_rate < 0.02); // Should be close to 1% false positive rate
    }
}
```

### 5.2 Batch Processing Optimization

```rust
pub struct BatchProcessor {
    batch_size: usize,
    parallel_workers: usize,
}

impl BatchProcessor {
    pub async fn process_events_parallel(
        &self,
        events: Vec<Event>,
        processor: &MlsProcessor,
        store: &UnifiedEventStore,
    ) -> Vec<ProcessingResult> {
        use futures::stream::{self, StreamExt};
        
        stream::iter(events.chunks(self.batch_size))
            .map(|batch| async move {
                processor.process_events(batch.to_vec(), store).await
            })
            .buffer_unordered(self.parallel_workers)
            .collect()
            .await
    }
}
```

## Testing Strategy Summary

### Unit Test Coverage Goals

1. **Event Store**: 90% coverage
   - Deduplication logic
   - Filter matching
   - Cache operations
   - LMDB persistence

2. **MLS Processor**: 85% coverage
   - Event sorting
   - Dependency resolution
   - State transitions
   - Error handling

3. **Service Layer**: 80% coverage
   - API contract compliance
   - Channel communication
   - Subscription management

### Integration Test Scenarios

1. **Local Relay Tests**
   ```bash
   # Terminal 1
   nak serve --verbose
   
   # Terminal 2
   cargo test --test local_relay_integration
   ```

2. **End-to-End Flow**
   - Alice creates group
   - Bob receives invite
   - Bidirectional messaging
   - Message ordering
   - Deduplication

3. **Failure Scenarios**
   - Network interruption
   - Invalid cryptographic data
   - Missing dependencies
   - Relay unavailability

### Performance Benchmarks

```rust
#[bench]
fn bench_event_deduplication(b: &mut Bencher) {
    let store = UnifiedEventStore::new_memory();
    let events: Vec<Event> = (0..1000).map(|i| 
        create_test_event(&format!("event_{}", i), Kind::TextNote)
    ).collect();
    
    b.iter(|| {
        for event in &events {
            store.store_event(event.clone());
        }
    });
}
```

## Milestones and Deliverables

### Week 1: Foundation
- [x] Event store with deduplication
- [ ] LMDB backend
- [ ] 20+ unit tests passing
- [ ] Basic local relay integration

### Week 2: MLS Core
- [ ] Dependency resolver
- [ ] Stateless MLS operations
- [ ] 15+ unit tests for processor
- [ ] Integration with vendored nostr crate

### Week 3: Integration
- [ ] Batch processing pipeline
- [ ] Full message flow working
- [ ] 10+ integration tests
- [ ] Performance baseline established

### Week 4: Service Layer
- [ ] Unified service implementation
- [ ] Binary updates (CLI/TUI)
- [ ] End-to-end testing
- [ ] Old code removal

### Week 5: Optimization
- [ ] Bloom filters implemented
- [ ] Parallel processing
- [ ] Performance improvements verified
- [ ] Production readiness review

## Success Criteria

1. **Functionality**
   - All existing features work with new architecture
   - Message deduplication working correctly
   - State persistence across restarts

2. **Performance**
   - Event storage: <10ms per event
   - Message decryption: <50ms per message
   - Batch processing: 1000 events/second

3. **Reliability**
   - 95% test coverage on critical paths
   - Zero data loss scenarios
   - Graceful degradation on errors

4. **Developer Experience**
   - Clear separation of concerns
   - Easy to test individual components
   - Well-documented interfaces

## Appendix: Quick Commands

```bash
# Run all tests
cargo test

# Run specific test suite
cargo test unified_store

# Run with local relay
nak serve --verbose &
cargo test --test integration

# Run benchmarks
cargo bench

# Check test coverage
cargo tarpaulin --out Html

# Format and lint
cargo fmt && cargo clippy
```