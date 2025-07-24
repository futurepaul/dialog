# Storage Backend Analysis: SQLite vs MemoryStorage

## Key Finding: Storage Key Generation Differs

### MemoryStorage Approach

In `memory_storage/src/lib.rs`:

```rust
fn write_key_package(...) {
    let key = serde_json::to_vec(&hash_ref).unwrap();  // JSON serialize the hash_ref
    let value = serde_json::to_vec(&key_package).unwrap();
    
    self.write::<CURRENT_VERSION>(KEY_PACKAGE_LABEL, &key, value)
}

fn write(...) {
    let storage_key = build_key_from_vec::<VERSION>(label, key.to_vec());
    // storage_key = label + key + version_bytes
}
```

Example:
- Hash ref: `[0x88, 0x8f, 0xc1, 0x5e]`
- JSON serialized: `"[136,143,193,94]"` (a JSON array string)
- Final key: `KeyPackage` + `[136,143,193,94]` + `\x00\x01`

### SQLite Storage Approach

In `sqlite_storage/src/key_packages.rs`:

```rust
fn store(...) {
    connection.execute(
        "INSERT INTO openmls_key_packages (key_package_ref, key_package, provider_version) 
        VALUES (?1, ?2, ?3)",
        params![
            KeyRefWrapper::<C, _>(key_package_ref, PhantomData),  // Uses Codec directly
            EntityRefWrapper::<C, _>(self.0, PhantomData),
            STORAGE_PROVIDER_VERSION
        ],
    )
}
```

The key difference:
- SQLite: Stores the hash_ref using the Codec directly (could be any serialization)
- MemoryStorage: Always uses JSON serialization PLUS adds label and version

## Why This Might NOT Be The Issue

However, this difference might not be the root cause because:

1. **Both Alice and Bob use the same storage type** - If both use MemoryStorage, they should generate the same keys
2. **The error occurs during signature verification** - Not during key package retrieval
3. **Our debug showed the key package IS found** - So the storage key generation works

## The Real Difference: Transactional Integrity

The more significant difference might be:

### SQLite Storage
- **Atomic operations** - All writes in a transaction succeed or fail together
- **ACID guarantees** - Data consistency is maintained
- **No partial writes** - Can't have half-updated state

### MemoryStorage with Serialization
- **No transactions** - Operations could be partially applied
- **Race conditions** - Possible between serialization/deserialization
- **State inconsistency** - Could serialize mid-operation

## Hypothesis: State Consistency Issue

The InvalidNodeSignature might occur because:
1. During group operations, OpenMLS makes multiple storage writes
2. With SQLite, these are atomic
3. With MemoryStorage + serialization, we might capture inconsistent state
4. When Bob deserializes, he gets a partially updated state
5. This causes signature verification to fail

## Next Investigation Steps

1. Check if OpenMLS uses transactions or expects atomic storage operations
2. Look for any storage writes that happen during commit/welcome generation
3. Test if wrapping MemoryStorage operations in a lock helps
4. Consider implementing a transactional wrapper for MemoryStorage