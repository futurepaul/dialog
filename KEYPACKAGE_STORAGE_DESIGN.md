# KeyPackage Storage Design & NoMatchingKeyPackage Resolution

**Last Updated**: July 18, 2025

## Problem Statement

The `NoMatchingKeyPackage` error occurs when Bob tries to accept a group invitation. The error happens because:

1. **Process Isolation**: Each CLI command runs in a new process with its own MLS instance
2. **Storage Disconnect**: Key packages are stored in our custom storage but OpenMLS looks for them in its provider storage
3. **Missing Restoration**: The initialization code loads key packages from storage but doesn't properly restore them into OpenMLS

## Root Cause Analysis

### Initial Diagnosis (Partially Correct)
1. Bob publishes key packages → Stored in LMDB via storage provider
2. Alice fetches Bob's key package from relay → Creates welcome message
3. Bob receives welcome in new CLI session → OpenMLS can't find the key package

### Updated Findings (July 2025)
Through comprehensive debugging, we discovered:
- **The system uses `LmdbStorageProvider`** (without namespace prefix) rather than `UnifiedStorageProvider`
- **Key packages ARE being stored correctly** in OpenMLS storage during generation
- **Key packages ARE accessible** after initialization in new sessions
- The original hypothesis about storage disconnect was incorrect - the issue may be elsewhere

## Principled Solution

### 1. **Immediate Fix: Enhanced Debugging** ✅ COMPLETED
Added comprehensive debugging to identify where key packages are missing:

```rust
// In mls_service.rs - During key package generation
debug_log!("MlsService: Starting key package generation for user {}", self.keys.public_key());
match self.mls.provider().storage().key_package::<_, openmls::prelude::KeyPackageBundle>(&hash_ref) {
    Ok(Some(_)) => debug_log!("✓ Key package IS accessible in OpenMLS storage immediately after generation"),
    Ok(None) => debug_log!("✗ Key package NOT found in OpenMLS storage after generation! This is the bug!"),
    Err(e) => debug_log!("✗ Error checking key package in storage: {:?}", e),
}

// In mls_service_init.rs - During restoration
debug_log!("Checking key package accessibility in OpenMLS storage:");
for (i, bundle) in bundles.iter().enumerate() {
    // Parse and verify each key package is accessible
    match mls.provider().storage().key_package::<_, openmls::prelude::KeyPackageBundle>(&hash_ref) {
        Ok(Some(_)) => debug_log!("    ✓ Key package IS accessible in OpenMLS storage"),
        Ok(None) => {
            debug_log!("    ✗ Key package NOT found in OpenMLS storage!");
            // Attempt restoration (not yet implemented)
        },
        Err(e) => debug_log!("    ✗ Error checking key package: {:?}", e),
    }
}
```

**Result**: Our debugging shows key packages ARE being stored and ARE accessible!

### 2. **Storage Architecture Clarification** ✅ COMPLETED

The actual storage architecture discovered:

```
┌─────────────────────┐
│   Nostr Relay       │ ← Public key packages (Kind 443)
└──────────┬──────────┘
           │
┌──────────▼──────────┐
│ UnifiedEventStore   │ ← Local event cache + extended storage
├─────────────────────┤
│ - Regular events    │
│ - Extended KP data  │ ← Private key material (Kind 30001)
└──────────┬──────────┘
           │
┌──────────▼──────────┐
│ LmdbStorageProvider │ ← OpenMLS storage interface (NOT UnifiedStorageProvider!)
├─────────────────────┤
│ No namespace prefix │
│ Backend: LMDB       │
│ Key format:         │
│ label+key+version   │
└─────────────────────┘
```

**Key Discovery**: The system uses `LmdbStorageProvider` directly, not `UnifiedStorageProvider`. This means:
- Storage keys don't have namespace prefixes
- Key format: `KeyPackage` + `serde_json(hash_ref)` + `version_bytes`
- The same LMDB backend is shared between all components

### 3. **Key Package Lifecycle**

#### Generation
```rust
1. mls.generate_key_package() → Creates KP with private keys
2. store.store_key_package() → Stores public KP for relay
3. store_complete_key_package() → Stores private material locally
4. UnifiedStorageProvider automatically stores via OpenMLS
```

#### Restoration (Where the bug occurs)
```rust
1. New CLI process starts
2. initialize_mls_with_restoration() loads KP bundles
3. ❌ Bundles loaded but not verified in OpenMLS storage
4. process_welcome() fails to find key package
```

### 4. **Comprehensive Fix Strategy**

#### Short-term ✅ COMPLETED
- ✅ Enhanced debugging to identify missing key packages
- ✅ Verification step in initialization to check OpenMLS accessibility  
- ✅ Better error messages for NoMatchingKeyPackage errors
- ✅ Debug handler system with `--debug` flag for CLI

#### Medium-term (In Progress)
1. **Explicit Restoration**: ⚠️ Attempted but complex - requires recreating KeyPackageBundle
2. **Storage Verification**: ⚠️ Tests revealed issue with extended storage (only stores 1/5 packages)
3. **Key Package Sync**: 🔄 Pending - may not be needed if storage is working correctly

#### Long-term (Architecture)
1. **Single Storage Layer**: Already achieved - using LmdbStorageProvider everywhere
2. **Stateful CLI**: Still recommended for better performance
3. **Key Package Management Service**: Still recommended for complex operations

## Implementation Details

### Debug Helpers ✅ COMPLETED
The following debug helpers have been added:

1. **Initialization Verification**: ✅ Checks if key packages are accessible during MLS init
2. **Welcome Processing Debug**: ✅ Logs available key packages before processing welcome
3. **Storage Key Format Debug**: ✅ Shows exact hash refs and storage keys
4. **Generation Verification**: ✅ Confirms key packages are stored immediately after generation

### Testing Strategy ✅ COMPLETED

1. **Unit Tests**: ✅ Comprehensive tests in `dialog_lib/src/tests/key_package_storage_tests.rs`
   - `test_key_package_generation_and_storage`
   - `test_key_package_accessibility_in_openmls`
   - `test_key_package_restoration_across_sessions`
   - `test_storage_consistency_verification`
   - `test_multiple_key_packages_storage` (revealed bug)

2. **Integration Test**: 🔄 Pending - Full flow testing
3. **CLI Test**: ✅ Enhanced with `--debug` flag support

## Progress Summary (July 2025)

### What We Discovered
1. **Key packages ARE being stored correctly** in OpenMLS during generation
2. **Key packages ARE accessible** after initialization
3. **The storage architecture is simpler** than originally thought (LmdbStorageProvider, not UnifiedStorageProvider)
4. **New bug found**: Extended storage only stores 1 package when multiple are generated

### What We Implemented
1. ✅ Comprehensive debugging throughout the key package lifecycle
2. ✅ Verification checks during initialization
3. ✅ Test suite for storage operations
4. ✅ Debug handler system with CLI `--debug` flag

## Next Steps

1. **Investigate the original NoMatchingKeyPackage error** - It may not be a storage issue
2. **Fix extended storage bug** - Why does it only store 1/5 key packages?
3. **Test welcome message processing** - With debug logging to see the actual failure
4. **Consider if UnifiedStorageProvider** should be used instead of LmdbStorageProvider

## Related Files

- `dialog_lib/src/mls_service_init.rs` - Initialization and restoration logic
- `dialog_lib/src/mls_service.rs` - MLS operations including process_welcome
- `dialog_mls/src/unified_storage_provider.rs` - OpenMLS storage implementation
- `dialog_lib/src/mls_events_extended.rs` - Key package bundle storage

## Debugging Commands

```bash
# Enable debug logging with the --debug flag (RECOMMENDED)
cargo run --bin dialog_cli -- --debug --secret-key <key> <command>

# Or use environment variable
export RUST_LOG=dialog_lib=debug,dialog_mls=debug

# Run the test script
./test_dialog_flow.sh

# Run specific tests
cargo test key_package_storage_tests --lib -- --nocapture

# Check LMDB contents (Note: No "openmls:" prefix with LmdbStorageProvider)
mdb_dump -p /path/to/lmdb | grep -A5 "KeyPackage"
```

## Example Debug Output

```
[DEBUG] Initializing MLS service with key package restoration for user ec90c9...
[DEBUG] Found 2 stored key package bundles
[DEBUG] Checking key package accessibility in OpenMLS storage:
[DEBUG]   0: hash=22e93b2996025a98b7b45f9109e1966c38531c518a2cceda0bdd1135adc0201d, expiry=1755458763
[DEBUG]     ✓ Key package IS accessible in OpenMLS storage
[DEBUG]   1: hash=47f12a9c33c314a47c306597fc90fc8941f9df7b5cc344c9f3e4772991267c43, expiry=1755458748
[DEBUG]     ✓ Key package IS accessible in OpenMLS storage
```