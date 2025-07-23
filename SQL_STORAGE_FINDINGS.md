# SQL Storage Implementation Findings

## Summary

We attempted to create a `dialog_mls_sql` crate using SQLite storage to test if the InvalidNodeSignature error is related to MemoryStorage serialization issues. However, we encountered significant challenges.

## Implementation Challenges

### 1. Thread Safety Issues

The SQLite `Connection` type is not `Sync`, which means it cannot be shared between threads safely. This conflicts with OpenMLS requirements:

```
error[E0277]: `RefCell<rusqlite::inner_connection::InnerConnection>` cannot be shared between threads safely
```

OpenMLS requires storage providers to be both `Send + Sync` because:
- MLS operations may happen across different threads
- The crypto provider needs to be thread-safe

### 2. Storage Provider Complexity

To work around the thread safety issue, we would need to:
1. Wrap the SQLite connection in `Arc<Mutex<>>`
2. Create a wrapper type that implements `StorageProvider` 
3. Implement all ~40 storage trait methods with proper locking

This adds significant complexity and could introduce its own bugs.

### 3. Architecture Mismatch

The openmls_sqlite_storage expects to borrow the Connection directly:
```rust
SqliteStorageProvider<C: Codec, ConnectionRef: Borrow<Connection>>
```

But thread-safe wrappers make it difficult to provide this borrow safely.

## Alternative Approaches

### 1. Single-Threaded Test
Create a minimal test that runs everything on a single thread to avoid the Sync requirement. This would let us test the core hypothesis without the wrapper complexity.

### 2. Use Existing SQLite MLS Implementation
Instead of reimplementing, use `nostr-mls` which already has SQLite storage working:
- It likely has already solved these thread-safety issues
- It's battle-tested in production (whitenoise)

### 3. Fix MemoryStorage Serialization
Rather than switching storage backends, focus on fixing the serialization issue:
- Add transactional guarantees to MemoryStorage operations
- Ensure atomic state updates during multi-step operations
- Investigate if partial state capture is the real issue

## Key Insight

The fact that SQLite storage is challenging to implement correctly suggests that storage consistency and transactional integrity are indeed important for MLS operations. This supports our hypothesis that the InvalidNodeSignature error could be related to non-atomic storage operations in MemoryStorage with serialization.

## Recommendation

Given the complexity of properly implementing SQLite storage, and since we've already identified that working implementations (nostr-mls/whitenoise) use SQLite, the most practical approach might be to:

1. **Use nostr-mls directly** - It already has the storage issues solved
2. **Or fix MemoryStorage** - Add proper state consistency guarantees

Rather than continue down the SQL implementation path, we should either adopt the proven solution or fix the root cause in our current approach.