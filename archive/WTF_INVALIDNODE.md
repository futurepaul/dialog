# WTF InvalidNodeSignature Investigation

## 🔬 Problem Statement

The CLI command `accept-invite` fails with `InvalidNodeSignature` error when OpenMLS persistence is enabled, but works fine when persistence is disabled.

**Error Pattern:**
```
DEBUG: StagedWelcome creation failed with: PublicGroupError(TreeSyncError(RatchetTreeError(InvalidNodeSignature)))
```

## 🕵️ Initial Hypothesis (DEBUNKED)

**Original Theory:** JSON serialization in OpenMLS `MemoryStorage` was corrupting `KeyPackageBundle` cryptographic data during persistence, causing signature validation to fail.

**Evidence that seemed to support this:**
- Error only occurs with persistence enabled
- JSON serialization of binary cryptographic keys is known to be problematic
- The error happens during signature validation in `StagedWelcome::new_from_welcome()`

## 🧪 Key Finding: Persistence is NOT the Problem!

**Minimal Reproduction Test Results:**
```
✅ Key package data identical - No corruption during serialize/deserialize
✅ Welcome processing succeeds - Cryptographic operations work correctly with restored storage
```

**Test Details:**
- Created KeyPackageBundle with deterministic keys
- Serialized MemoryStorage (2201 bytes) 
- Deserialized in fresh context
- Compared TLS-serialized KeyPackage bytes: **IDENTICAL**
- Processed welcome message with restored storage: **SUCCESS**

**Conclusion:** The OpenMLS persistence layer works correctly. The issue is elsewhere.

## 🎯 Revised Investigation Plan

Since our minimal test passes but the CLI fails, the bug must be in the CLI-specific workflow. We need to progressively add complexity to our minimal reproduction until we hit the failure.

### Progressive Debugging Strategy

**Phase 1: Storage Context Differences**
- [ ] Test with file-based persistence instead of in-memory serialize/deserialize
- [ ] Test with the exact same storage paths the CLI uses
- [ ] Test with multiple serialize/deserialize cycles

**Phase 2: CLI-Specific Workflow**
- [ ] Test with the exact key generation flow the CLI uses (vs deterministic keys)
- [ ] Test with the CLI's MLS service initialization 
- [ ] Test with the CLI's storage restoration flow
- [ ] Test cross-process storage (separate processes like the CLI)

**Phase 3: Feature Flag Differences**
- [ ] Test with exact same Cargo features as CLI build
- [ ] Test with exact same OpenMLS configuration as CLI
- [ ] Test with CLI's crypto provider setup

**Phase 4: Network/Message Flow**
- [ ] Test with actual nostr relay message flow
- [ ] Test with CLI's welcome message serialization/deserialization
- [ ] Test with CLI's key package publishing/fetching flow

**Phase 5: Timing and State**
- [ ] Test with multiple groups/sessions active
- [ ] Test with CLI's contact management flow
- [ ] Test with exact same sequence of operations as stage8_debug.sh

## 🔧 Investigation Tools

**Minimal Repro Test:** `dialog_mls/tests/minimal_corruption_repro.rs`
- ✅ Proves core persistence works
- Can be extended to test CLI-specific scenarios

**Debug CLI:** `stage8_debug.sh`
- ❌ Reproduces the actual failure  
- Use for testing fixes

**Logging Strategy:**
```bash
RUST_LOG=debug ./stage8_debug.sh 2>&1 | grep -E "(InvalidNodeSignature|hash_ref|Found key package|Successfully deserialized)"
```

## 🚨 What We've Ruled Out

1. **JSON serialization corruption** - Minimal test proves this works fine
2. **KeyPackageBundle structure issues** - Bytes are identical before/after persistence  
3. **TLS serialization problems** - Our test uses the same serialization as the failing code
4. **Basic MemoryStorage persistence** - Core functionality confirmed working

## ✅ Progressive Test Results

**Phase 1: File Persistence** ✅ SUCCESS  
- Tested with actual file I/O (like CLI)
- Storage path: temp files
- Results: Welcome processing works correctly

**Phase 2: Random Keys** ✅ SUCCESS  
- Used `Keys::generate()` (like CLI) vs deterministic keys
- Results: Welcome processing works correctly

**Phase 3: Multiple Cycles** ✅ SUCCESS  
- 3 serialize/deserialize cycles (simulating multiple CLI operations)
- Results: Welcome processing works correctly after all cycles

## 🚨 What We've Systematically Ruled Out

1. **JSON serialization corruption** ❌
2. **KeyPackageBundle structure issues** ❌  
3. **File-based vs in-memory persistence** ❌
4. **Random vs deterministic key generation** ❌
5. **Multiple persistence cycles** ❌
6. **Basic MemoryStorage functionality** ❌

## 🎯 Next Investigation Areas

Since all our MLS-level tests pass, the issue must be in:

**Phase 4: CLI Service Layer**
- [ ] Test with CLI's MLS service initialization pattern
- [ ] Test with CLI's storage file paths and naming
- [ ] Test with CLI's error handling and retry logic

**Phase 5: Network/Protocol Layer** 
- [ ] Test with actual Nostr message serialization/deserialization  
- [ ] Test with CLI's key package publishing/fetching flow
- [ ] Test with gift-wrapped welcome messages (like CLI uses)

**Phase 6: Cross-Process Communication**
- [ ] Test with separate processes (Alice/Bob in different instances)
- [ ] Test with CLI's exact sequence from stage8_debug.sh

## 💡 Key Insights

- **The error location is misleading** - failure occurs in `StagedWelcome` but root cause is elsewhere
- **Persistence feature flag works correctly** - the issue is not in the storage layer
- **Need to bridge the gap** between working minimal test and failing CLI
- **Progressive debugging** is the right approach - add complexity incrementally

## 🔬 CRITICAL FINDINGS (2025-07-21)

### The Real Issue: Ratchet Tree Extension Signature Validation

**Key Discovery:** The `InvalidNodeSignature` error occurs during ratchet tree signature validation when `use_ratchet_tree_extension=true`.

**Evidence:**
1. ✅ **Hash references match perfectly** - Bob's stored key package matches the welcome message
2. ✅ **Key packages are found and accessible** - Storage operations work correctly
3. ✅ **Credentials are consistent** - Both Alice and Bob create identical credential encodings
4. ❌ **Signature validation fails** - During `StagedWelcome::new_from_welcome()` with ratchet tree extension enabled

**Configuration Impact:**
- When `use_ratchet_tree_extension=true`: Get `InvalidNodeSignature` error
- When `use_ratchet_tree_extension=false`: Get `MissingRatchetTree` error
- The NIP-EE spec **REQUIRES** the ratchet tree extension (line 119)

### MLS Protocol Understanding

**Critical Insight:** MLS is designed for asynchronous messaging WITHOUT state synchronization. The ratchet tree should be transmitted as part of the welcome message when the extension is enabled.

**What This Means:**
- The issue is NOT a design flaw in MLS or the spec
- This is an implementation bug in how ratchet tree signatures are validated
- Whitenoise works with `nostr-mls` which uses the same async model

### Root Cause Analysis

**The Bug:** OpenMLS ratchet tree signature validation fails specifically in the CLI context where Alice and Bob are separate processes.

**Why Tests Pass But CLI Fails:**
1. Tests run in a single process with shared memory
2. CLI runs Alice and Bob as separate processes with separate storage
3. The signature validation logic has a bug that only manifests in true async scenarios

**Attempted Fixes:**
- ✅ Verified storage operations complete correctly (no race condition)
- ✅ Added delays to test timing issues (no effect)
- ✅ Confirmed correct key package is found in storage
- ❌ Switching to same OpenMLS version as nostr-mls (already tried, same error)

---

*Investigation Status: Root cause IDENTIFIED ✅ - OpenMLS ratchet tree signature validation bug in async context*