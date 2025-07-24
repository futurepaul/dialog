# Whitenoise vs Denoise MLS Implementation Comparison

## Executive Summary

After analyzing the whitenoise implementation and comparing it to our denoise implementation, I've identified several key differences that may explain the `InvalidNodeSignature` errors we're experiencing with SQLite storage.

## Key Findings

### 1. Architecture Differences

**Whitenoise:**
- Uses `nostr-mls` from the rust-nostr repository (commit 8b6a68a92b9e56728d6135169feb1bbec678e507)
- Uses `nostr-mls-sqlite-storage` for persistence
- NostrMls is wrapped in `Arc<Mutex<NostrMls<NostrMlsSqliteStorage>>>`
- Storage is initialized per account with path: `data_dir/mls/{pubkey_hex}/`

**Denoise:**
- Custom implementation with `dialog_mls_sql`
- Direct SQLite storage implementation via `SqliteDialogMlsProvider`
- Storage is centralized for all accounts in a single database

### 2. Credential Handling

Both implementations use similar credential patterns:
```rust
// Both use BasicCredential with hex-encoded Nostr public key
let credential = BasicCredential::new(public_key_hex.into());
```

However, the storage and retrieval mechanisms differ significantly.

### 3. Key Package Management

**Whitenoise:**
- Uses `NostrMls::new(storage)` which likely handles key package storage internally
- Key packages are fetched from relays before operations
- Storage is abstracted through the nostr-mls library

**Denoise:**
- Explicitly stores key packages in SQLite after generation
- Manual verification of storage after write operations
- Direct control over storage provider

### 4. Storage Provider Differences

**Whitenoise:**
- Uses `NostrMlsSqliteStorage` from the nostr-mls library
- Each account has its own SQLite database
- Storage operations are handled by the nostr-mls abstraction

**Denoise:**
- Custom `SqliteDialogMlsProvider` implementation
- Single shared database for all accounts
- Direct implementation of OpenMLS storage traits

### 5. Critical Difference: Storage Isolation

The most significant difference is that **whitenoise uses separate SQLite databases per account**, while **denoise uses a single shared database**. This could lead to:

1. **Signature key conflicts**: Multiple accounts' signature keys stored in the same database might interfere
2. **Ratchet tree contamination**: Group states from different accounts could overlap
3. **Key package retrieval issues**: The storage provider might return wrong key packages

## Root Cause Analysis

The `InvalidNodeSignature` error likely occurs because:

1. **Shared storage contamination**: When multiple accounts use the same SQLite database, their signature keys and ratchet tree nodes can interfere with each other

2. **Storage key collisions**: OpenMLS storage traits use simple key-value patterns. Without proper namespacing, different accounts' data can overwrite each other

3. **Timing issues**: The error occurs specifically during welcome message processing, suggesting that the wrong signature key or node data is being retrieved from storage

## Recommendations

### Immediate Fix: Implement Per-Account Storage Isolation

1. **Modify SqliteDialogMlsProvider** to use separate databases per account:
```rust
// Instead of:
let db_path = data_dir.join("mls.db");

// Use:
let db_path = data_dir.join(format!("mls_{}.db", account_pubkey.to_hex()));
```

2. **Alternative: Add account namespacing** to storage keys:
```rust
// Prefix all storage keys with account identifier
let storage_key = format!("{}:{}", account_pubkey.to_hex(), original_key);
```

### Long-term Improvements

1. **Consider using nostr-mls directly** like whitenoise does, rather than reimplementing
2. **Add storage isolation tests** to verify accounts don't interfere
3. **Implement proper storage migrations** when switching approaches

## Testing Approach

To verify this hypothesis:

1. Create a test with two accounts using separate SQLite databases
2. Run the same failing scenario (create group, add member, process welcome)
3. If it succeeds, the shared storage is confirmed as the root cause

## Conclusion

The InvalidNodeSignature error is most likely caused by storage contamination between accounts in our single-database approach. Whitenoise avoids this by using separate SQLite databases per account, ensuring complete isolation of MLS state between different users.