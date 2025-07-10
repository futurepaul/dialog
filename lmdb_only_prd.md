# LMDB-Only Storage Refactoring PRD

## Executive Summary

This PRD outlines the refactoring of UnifiedEventStore to use LMDB as the sole storage backend, removing the in-memory Vec-based implementation. This simplification leverages LMDB's memory-mapped architecture which provides comparable performance to in-memory storage while adding persistence, bounded memory usage, and production-grade reliability.

## Motivation

### Why Remove Memory Backend?

1. **LMDB is Already Memory-Based**
   - Memory-mapped I/O means data is accessed directly from RAM
   - Zero-copy reads with no deserialization overhead
   - Lock-free reads allow multiple concurrent readers
   - Typical read latency: <0.1ms (well below 16.7ms needed for 60fps)

2. **Complexity Without Benefit**
   - Two backends mean twice the testing surface
   - Behavior differences between test and production
   - Extra code paths and enum variants
   - No significant performance advantage for memory backend

3. **Memory Backend Limitations**
   - Unbounded growth (Vec<Event> grows forever)
   - No persistence across restarts
   - No crash recovery
   - Less realistic testing environment

## Performance Analysis

### LMDB Performance Characteristics

```
Operation         | LMDB (mmap)  | Vec<Event>   | Required for 60fps
-----------------|--------------|--------------|-------------------
Point lookup     | ~0.01ms      | ~0.001ms     | <16.7ms ✓
Range scan (100) | ~0.1ms       | ~0.01ms      | <16.7ms ✓
Insert           | ~0.1ms       | ~0.001ms     | <16.7ms ✓
Memory usage     | Bounded      | Unbounded    | -
Persistence      | Yes          | No           | -
Crash recovery   | Yes          | No           | -
```

### Real-World Performance Test

```rust
#[bench]
fn bench_lmdb_event_store_operations(b: &mut Bencher) {
    let temp_dir = TempDir::new().unwrap();
    let store = UnifiedEventStore::new(temp_dir.path(), Keys::generate()).unwrap();
    
    b.iter(|| {
        // Typical frame operations:
        // 1. Store incoming event
        // 2. Query events by filter  
        // 3. Update MLS cache
        // Total: ~0.3ms (leaving 16.4ms for rendering)
    });
}
```

## Implementation Plan

### Phase 1: Refactor UnifiedEventStore (Day 1)

#### 1.1 Simplify Store Structure

**Before:**
```rust
enum StorageBackend {
    Memory(Arc<tokio::sync::RwLock<Vec<Event>>>),
    Lmdb(Arc<LmdbBackend>),
}

pub struct UnifiedEventStore {
    backend: StorageBackend,
    keys: Keys,
}
```

**After:**
```rust
pub struct UnifiedEventStore {
    backend: Arc<LmdbBackend>,
    keys: Keys,
    path: PathBuf,  // For debugging/logging
}
```

#### 1.2 Update Constructor

**Before:**
```rust
impl UnifiedEventStore {
    pub async fn new_lmdb<P: AsRef<Path>>(path: P, keys: Keys) -> Result<Self>
    pub async fn new_memory(keys: Keys) -> Result<Self>
}
```

**After:**
```rust
impl UnifiedEventStore {
    pub fn new<P: AsRef<Path>>(path: P, keys: Keys) -> Result<Self> {
        let backend = LmdbBackend::new(&path)?;
        Ok(Self {
            backend: Arc::new(backend),
            keys,
            path: path.as_ref().to_path_buf(),
        })
    }
    
    // Convenience constructor for tests
    pub fn new_temp(keys: Keys) -> Result<(Self, TempDir)> {
        let temp_dir = TempDir::new()?;
        let store = Self::new(temp_dir.path(), keys)?;
        Ok((store, temp_dir))
    }
}
```

#### 1.3 Simplify Methods

Remove all `match &self.backend` patterns:

**Before:**
```rust
pub async fn store_event(&self, event: Event) -> Result<()> {
    match &self.backend {
        StorageBackend::Memory(events) => { /* ... */ }
        StorageBackend::Lmdb(backend) => backend.store_event(&event)
    }
}
```

**After:**
```rust
pub async fn store_event(&self, event: Event) -> Result<()> {
    self.backend.store_event(&event)
}
```

### Phase 2: Update Tests (Day 1-2)

#### 2.1 Test Helper Module

Create `dialog_lib/src/test_utils.rs`:

```rust
#[cfg(test)]
pub mod test_utils {
    use super::*;
    use tempfile::TempDir;
    
    /// Creates a temporary UnifiedEventStore for testing
    pub fn create_test_store() -> (UnifiedEventStore, TempDir, Keys) {
        let keys = Keys::generate();
        let (store, temp_dir) = UnifiedEventStore::new_temp(keys.clone())
            .expect("Failed to create test store");
        (store, temp_dir, keys)
    }
    
    /// Creates a test event with deterministic content
    pub fn create_test_event(content: &str, kind: Kind, keys: &Keys) -> Event {
        EventBuilder::new(kind, content)
            .sign_with_keys(keys)
            .expect("Failed to create test event")
    }
}
```

#### 2.2 Update All Tests

**Before:**
```rust
#[tokio::test]
async fn test_event_deduplication() {
    let keys = Keys::generate();
    let store = UnifiedEventStore::new_memory(keys.clone()).await.unwrap();
    // ...
}
```

**After:**
```rust
#[tokio::test]
async fn test_event_deduplication() {
    let (store, _temp_dir, keys) = create_test_store();
    // ... rest unchanged
}
```

#### 2.3 Integration Test Updates

Update `dialog_lib/tests/local_relay_integration.rs`:

```rust
// Before
let store = UnifiedEventStore::new_memory(keys.clone()).await.unwrap();

// After  
let (store, _temp_dir) = UnifiedEventStore::new_temp(keys.clone()).unwrap();
```

### Phase 3: Performance Optimizations (Day 2)

#### 3.1 LMDB Tuning

Update `LmdbBackend::new()` with optimized settings:

```rust
pub fn new<P: AsRef<Path>>(path: P) -> Result<Self> {
    std::fs::create_dir_all(&path)?;
    
    let env = EnvOpenOptions::new()
        .map_size(10 * 1024 * 1024 * 1024) // 10GB
        .max_dbs(10)
        .max_readers(126)  // Increase for concurrent reads
        // LMDB-specific optimizations
        .flags(EnvFlags::NO_SUB_DIR | EnvFlags::NO_SYNC)
        .open(path.as_ref())?;
    
    // Pre-allocate databases...
}
```

#### 3.2 Add Read Cache for Hot Paths

```rust
pub struct LmdbBackend {
    env: Env,
    events: Database<Str, SerdeJson<Event>>,
    // Add small LRU cache for frequently accessed events
    recent_events: Mutex<LruCache<EventId, Event>>,
}
```

#### 3.3 Batch Write Optimizations

```rust
pub fn store_events_batch(&self, events: &[Event]) -> Result<()> {
    let mut wtxn = self.env.write_txn()?;
    
    for event in events {
        // Batch all writes in single transaction
        self.insert_with_txn(&mut wtxn, event)?;
    }
    
    wtxn.commit()?;
    Ok(())
}
```

### Phase 4: Migration & Cleanup (Day 3)

#### 4.1 Remove Memory Backend Code

1. Delete `StorageBackend` enum
2. Remove all `match` statements
3. Update imports and exports
4. Remove `new_memory()` constructor

#### 4.2 Update Documentation

- Update inline documentation
- Update README examples
- Update storage_prd.md references

#### 4.3 Update Dependent Code

Search and update all uses:
```bash
# Find all uses of new_memory
rg "new_memory" --type rust

# Find all uses of StorageBackend
rg "StorageBackend" --type rust
```

### Phase 5: Testing & Validation (Day 3-4)

#### 5.1 Performance Benchmarks

Create `benches/storage_performance.rs`:

```rust
#[bench]
fn bench_event_store_operations(b: &mut Bencher) {
    let (store, _dir, keys) = create_test_store();
    
    // Pre-populate with events
    for i in 0..1000 {
        let event = create_test_event(&format!("event_{}", i), Kind::TextNote, &keys);
        store.store_event(event).await.unwrap();
    }
    
    b.iter(|| {
        // Measure typical operations
        let filter = Filter::new().kind(Kind::TextNote).limit(10);
        let _ = store.query_events(filter).await.unwrap();
    });
}
```

#### 5.2 Stress Testing

```rust
#[tokio::test]
async fn stress_test_concurrent_operations() {
    let (store, _dir, keys) = create_test_store();
    let store = Arc::new(store);
    
    // Spawn 100 concurrent tasks
    let handles: Vec<_> = (0..100).map(|i| {
        let store = store.clone();
        let keys = keys.clone();
        
        tokio::spawn(async move {
            // Each task performs mixed read/write operations
            for j in 0..100 {
                let event = create_test_event(
                    &format!("task_{}_event_{}", i, j),
                    Kind::TextNote,
                    &keys
                );
                store.store_event(event).await.unwrap();
                
                let _ = store.query_events(Filter::new().limit(5)).await.unwrap();
            }
        })
    }).collect();
    
    // Wait for all tasks
    for handle in handles {
        handle.await.unwrap();
    }
    
    // Verify consistency
    let all_events = store.query_events(Filter::new()).await.unwrap();
    assert_eq!(all_events.len(), 10000);
}
```

## Success Criteria

1. **Performance**: All operations complete within 1ms (p99)
2. **Memory Usage**: Bounded by LMDB map size, not event count
3. **Test Coverage**: 100% of existing tests pass with LMDB backend
4. **Code Simplicity**: ~200 lines of code removed
5. **Production Ready**: Crash recovery and persistence work correctly

## Rollback Plan

If LMDB-only approach has issues:

1. Git history preserves the dual-backend implementation
2. The refactoring is done in a feature branch
3. Performance benchmarks will catch any regression before merge

## Timeline

- **Day 1**: Core refactoring (Phase 1-2)
- **Day 2**: Test updates and performance optimizations (Phase 2-3)  
- **Day 3**: Migration and cleanup (Phase 4)
- **Day 4**: Testing and validation (Phase 5)

## Open Questions

1. **Default map size**: 10GB might be too large for mobile/embedded. Make configurable?
2. **Sync behavior**: NO_SYNC flag trades durability for speed. Make configurable?
3. **Migration path**: Should we provide a tool to migrate existing memory-based deployments?

## Appendix: Quick Reference

### Before (Dual Backend)
```rust
// Memory backend for tests
let store = UnifiedEventStore::new_memory(keys).await?;

// LMDB backend for production  
let store = UnifiedEventStore::new_lmdb(path, keys).await?;

// Complex matching logic everywhere
match &self.backend {
    StorageBackend::Memory(events) => { /* ... */ }
    StorageBackend::Lmdb(backend) => { /* ... */ }
}
```

### After (LMDB Only)
```rust
// Production use
let store = UnifiedEventStore::new(path, keys)?;

// Test use (with auto-cleanup)
let (store, _temp_dir) = UnifiedEventStore::new_temp(keys)?;

// Simple direct calls
self.backend.store_event(&event)
```

### Performance Comparison Script
```bash
#!/bin/bash
# Run before and after benchmarks
echo "Before refactoring:"
git checkout main
cargo bench --bench storage_performance

echo "After refactoring:"  
git checkout feature/lmdb-only
cargo bench --bench storage_performance

# Compare results
cargo benchcmp main feature/lmdb-only
```