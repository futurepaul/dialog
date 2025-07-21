# SQL Storage Implementation Plan

## Goal
Create parallel implementations of dialog_mls and dialog_lib using SQLite storage to test if the InvalidNodeSignature error is related to MemoryStorage serialization issues.

## Approach
1. Create duplicate crates with SQL suffix
2. Minimal changes - only swap storage backend
3. Keep same API surface to minimize CLI changes
4. Compare behavior between MemoryStorage and SQLite versions

## Implementation Steps

### Phase 1: Create dialog_mls_sql

1. **Copy dialog_mls to dialog_mls_sql**
   ```bash
   cp -r dialog_mls dialog_mls_sql
   ```

2. **Update Cargo.toml**
   - Change package name to `dialog_mls_sql`
   - Replace openmls_memory_storage with openmls_sqlite_storage
   - Add rusqlite dependency

3. **Update crypto_provider.rs**
   - Replace MemoryStorage with SqliteStorageProvider
   - Add database initialization
   - Handle connection management

4. **Key Changes Needed**:
   ```rust
   // Old
   pub type DialogMlsProvider<S> = Provider<S, RustCrypto, RustRand>;
   
   // New
   pub type DialogMlsSqlProvider = Provider<SqliteStorageProvider<JsonCodec, Connection>, RustCrypto, RustRand>;
   ```

### Phase 2: Create dialog_lib_sql (if needed)

1. **Assess if needed**
   - Check if dialog_lib's interface can work with different MLS backends
   - May only need to change the dependency

2. **If needed, copy dialog_lib to dialog_lib_sql**
   - Update to use dialog_mls_sql
   - Minimal other changes

### Phase 3: Update CLI to support both

1. **Add feature flags or runtime flag**
   ```bash
   dialog_cli --storage=sqlite  # Use SQL backend
   dialog_cli --storage=memory  # Use memory backend (default)
   ```

2. **Conditional compilation or runtime selection**
   - Keep changes minimal
   - Focus on storage backend selection

## Testing Strategy

### Test 1: Basic Functionality
1. Run all existing dialog_mls tests with SQL backend
2. Ensure basic operations work

### Test 2: CLI Cross-Process Test
1. Run debug_cli_test.sh with SQL backend
2. Compare results with MemoryStorage version
3. Check if InvalidNodeSignature error persists

### Test 3: Storage State Analysis
1. Examine SQLite database after each operation
2. Compare state consistency with MemoryStorage serialization
3. Look for any differences in stored data

## Success Criteria

1. **If SQL version works**: Confirms storage/serialization is the issue
2. **If SQL version fails same way**: Issue is deeper in OpenMLS or our usage
3. **Either way**: Learn more about the root cause

## Implementation Notes

### SQLite Storage Setup
```rust
use openmls_sqlite_storage::{SqliteStorageProvider, JsonCodec};
use rusqlite::Connection;

fn create_sql_provider() -> Result<DialogMlsSqlProvider> {
    let conn = Connection::open("dialog_mls.db")?;
    let mut storage = SqliteStorageProvider::<JsonCodec, _>::new(conn);
    storage.run_migrations()?;
    
    let provider = Provider::new(storage, RustCrypto::default(), RustRand::default());
    Ok(provider)
}
```

### Challenges to Watch For
1. **Connection Management**: SQLite needs connection lifecycle management
2. **Concurrent Access**: SQLite has limitations on concurrent writes
3. **File Paths**: Need to handle database file location properly
4. **Migrations**: SQLite storage needs schema migrations

## Timeline Estimate
- Phase 1 (dialog_mls_sql): 2-3 hours
- Phase 2 (dialog_lib_sql): 1-2 hours (if needed)
- Phase 3 (CLI integration): 1-2 hours
- Testing: 2-3 hours

Total: ~8 hours of focused work

## Alternative Approach
If full duplication is too complex, could:
1. Add SQL storage as a feature to existing dialog_mls
2. Use compile-time features to switch backends
3. But this risks breaking existing code

## Next Steps
1. Start with dialog_mls_sql implementation
2. Get basic tests passing
3. Move to CLI integration
4. Run comparative tests