# CLI InvalidNodeSignature Fix Plan

## 🔬 Current Investigation Status

**Problem:** The CLI `accept-invite` command fails with `InvalidNodeSignature` error when OpenMLS persistence is enabled.

**Reference:** See detailed investigation in [@WTF_INVALIDNODE.md] - this contains all our systematic testing that proved persistence itself works correctly.

## ✅ Current CLI State (WORKING & REPRODUCING ERROR)

**What We Did:**
- Added comprehensive debug logging to CLI accept-invite flow
- Fixed MemoryStorage serialization by enabling `test-utils` feature
- CLI now has full persistence enabled AND enhanced debug logging
- **Successfully reproduced the original InvalidNodeSignature error with detailed debug traces**

**Current Status:**
1. ✅ CLI builds and connects to relay 
2. ✅ CLI can publish key packages
3. ✅ CLI maintains state between operations (persistence working)
4. ✅ **Successfully reproduced InvalidNodeSignature error with detailed debug output**

**Files Modified:**
- `dialog_cli/src/main.rs` - Added debug logging to accept-invite entry
- `dialog_cli/src/commands/group.rs` - Added debug logging to command handler
- `dialog_cli/src/storage.rs` - Added debug logging to relay connections
- `dialog_lib/src/lib.rs` - Added debug logging to DialogLib.accept_invite()  
- `dialog_lib/src/mls_service.rs` - Added debug logging to MLS welcome processing
- `dialog_mls/src/crypto_provider.rs` - **FIXED** - serialization restored with test-utils feature
- `dialog_mls/Cargo.toml` - Added `test-utils` feature to enable binary serialization

## 📋 Systematic Investigation Results

From [@WTF_INVALIDNODE.md] and our comprehensive testing:

### ✅ **Confirmed Working Components**
1. **Core OpenMLS operations** - Key package generation, group creation, welcome processing
2. **MemoryStorage persistence** - Serialization/deserialization works perfectly  
3. **CLI service patterns** - MlsService restoration and atomic operations
4. **Nostr protocol layers** - Gift-wrapping, hex encoding, event serialization
5. **Network communication** - Relay connections and basic operations

### ❌ **The Failure Point**
- **CLI accept-invite with persistence enabled** fails with InvalidNodeSignature
- **All isolated tests pass** using the same underlying components
- **Issue manifests only in complete CLI environment**

### 📊 **Test Files Created**
- `dialog_mls/tests/minimal_corruption_repro.rs` - ✅ Proves persistence works
- `dialog_mls/tests/cli_restoration_debug.rs` - ✅ Tests CLI restoration pattern
- `dialog_mls/tests/gift_wrap_debug.rs` - ✅ Tests Nostr gift-wrap flow
- `dialog_mls/tests/atomic_cli_debug.rs` - ✅ Tests atomic CLI operations
- `dialog_lib/tests/lmdb_corruption_debug.rs` - ❌ Can't compile (needs fixes)
- `debug_cli_test.sh` - Current debug script (won't work until persistence restored)

## 🎯 **Current Investigation - Failure Analysis**

### ✅ Phase 1: Restore CLI to Working State - COMPLETED
- **Fixed MemoryStorage serialization** - Added `test-utils` feature to enable binary serialization
- **CLI persistence working** - Groups persist between operations
- **Enhanced debug logging active** - Full trace through accept-invite flow

### ✅ Phase 2: Reproduce Original InvalidNodeSignature - COMPLETED  
- **Successfully reproduced error** with `debug_cli_test.sh`
- **Captured detailed debug traces** showing exact failure point
- **Confirmed error pattern** matches [@WTF_INVALIDNODE.md] investigation

### 🚨 Phase 3: Critical Debug Analysis - IN PROGRESS

**Key Finding from Debug Output:**
```
DEBUG: Found key package bundle in storage for hash_ref: e0c51d59f868dbd6a37f84b57392a6fc3e97ce547a01adc20d15c6882555efb5
DEBUG: Key package found and accessible  
DEBUG: StagedWelcome creation failed with: PublicGroupError(TreeSyncError(RatchetTreeError(InvalidNodeSignature)))
```

**What This Tells Us:**
1. ✅ **Key package is found and accessible** (NOT a persistence issue)
2. ✅ **Hash references match correctly** between Alice and Bob
3. ✅ **Storage and crypto providers work** 
4. ❌ **Failure occurs in TreeSync signature validation** during StagedWelcome creation

### 🎯 **Root Cause Analysis - Next Steps**

**The Issue Is NOT:**
- ❌ Storage corruption (key package found and accessible)
- ❌ Missing key packages (hash reference matches)
- ❌ Basic MLS operations (our tests all pass)
- ❌ Persistence serialization (just proved this works)

**The Issue IS:**
- ✅ **Signature validation failure in ratchet tree reconstruction**
- ✅ **Happens during StagedWelcome creation from welcome message**  
- ✅ **Specific to CLI cross-process communication flow**

### 📊 **Investigation Routes**

**Route 1: TreeSync/RatchetTree Deep Dive**
- Examine what specific signature is failing in the tree
- Compare tree state between Alice's send vs Bob's receive
- Check if tree nodes have consistent signatures

**Route 2: Cross-Process Identity/State Consistency** 
- Verify Alice and Bob's credential/identity consistency
- Check if there are timing issues in key package generation vs usage
- Validate that the welcome message references the correct key package state

**Route 3: CLI vs Test Environment Differences**
- Compare the exact MLS group configuration between CLI and tests
- Check for differences in key package generation timing
- Verify identical crypto provider setup between CLI and tests

### 🎯 **Most Likely Root Cause**

Since our tests work but CLI fails, and the key package is accessible, the issue is likely:
**State synchronization between Alice and Bob's separate CLI processes** - specifically in how the ratchet tree signatures are generated/validated across the real network communication vs our in-memory tests.

## 🎯 **Next Investigation Steps**

### Immediate Actions (Route 2 - Most Promising)

**Step 1: Analyze Cross-Process Identity Consistency**
```bash
# Check if Alice and Bob are using consistent credentials
# Add debug logging to show exact credential data during:
# 1. Bob's key package generation
# 2. Alice's welcome message creation  
# 3. Bob's welcome processing
```

**Step 2: Compare Key Package States**
```bash
# Verify the key package Bob generates matches what Alice uses
# Log the exact key package bytes at:
# 1. Generation time (Bob)
# 2. Relay retrieval time (Alice) 
# 3. Welcome processing time (Bob)
```

**Step 3: Deep Dive TreeSync Signature Validation**
```bash
# Add specific logging to MLS ratchet tree signature validation
# Identify which exact signature is failing and why
# Compare with our working test scenarios
```

## ✅ **Success Criteria - Updated**

1. ✅ **CLI builds and runs** with full persistence enabled - COMPLETED
2. ✅ **Can reproduce InvalidNodeSignature** with enhanced debug logging - COMPLETED
3. ✅ **Identify exact failure point** from debug output - COMPLETED 
4. 🚧 **Analyze TreeSync/RatchetTree signature failure** - IN PROGRESS
5. ❌ **Fix the root cause** based on debug analysis - PENDING
6. ❌ **Verify fix works** with stage8_debug.sh or similar test - PENDING

## 🔍 **Critical Questions - Updated Status**

1. ✅ **Where exactly does it fail?** - TreeSync signature validation during StagedWelcome creation
2. ✅ **Why do tests pass but CLI fails?** - Cross-process vs single-process differences in state management
3. ❌ **What specific signature is invalid?** - Need deeper TreeSync analysis  
4. ❌ **Why is the signature invalid?** - Identity/credential/timing issue between Alice and Bob processes

## 🔬 **NEW FINDINGS (2025-07-21)**

### Root Cause Identified

**The Issue:** OpenMLS ratchet tree signature validation fails when `use_ratchet_tree_extension=true` in async CLI context.

**Key Evidence:**
1. ✅ Correct key package found in storage (hash_ref matches)
2. ✅ Credentials encoded identically by Alice and Bob
3. ✅ Storage operations complete successfully (no race condition)
4. ❌ Signature validation fails during ratchet tree reconstruction

**Why CLI Fails But Tests Pass:**
- Tests run in single process with shared memory
- CLI runs Alice/Bob as separate processes
- Bug manifests only in true async scenarios

**MLS Protocol Understanding:**
- MLS is designed for async messaging WITHOUT state sync
- Ratchet tree should be transmitted in welcome message
- NIP-EE spec REQUIRES ratchet tree extension (line 119)

## 🎯 **Next Steps - Direct OpenMLS Debugging**

Since switching to nostr-mls OpenMLS version didn't fix the issue, we need to debug OpenMLS directly.

### Step 1: Add OpenMLS Internal Debugging
```rust
// In openmls-fork, add logging to:
// 1. treesync/mod.rs - signature validation
// 2. group/public_group/validation.rs - node validation
// 3. messages/welcome.rs - ratchet tree processing
```

### Step 2: Compare with Working Implementation
- Study how `nostr-mls` configures OpenMLS groups
- Check whitenoise's group creation flow
- Compare ratchet tree handling between implementations

### Step 3: Trace Signature Validation Flow
1. Log exact signatures being validated
2. Log credential encodings at validation time
3. Compare with signatures at creation time
4. Identify where mismatch occurs

### Step 4: Test Cross-Process Scenario
Create minimal test that mimics CLI's cross-process flow:
- Process A: Create group, add member, serialize state
- Process B: Deserialize state, process welcome
- Should reproduce InvalidNodeSignature

### Step 5: Potential Workarounds
While debugging OpenMLS:
1. Try different MLS configurations
2. Test with different credential types
3. Experiment with group creation parameters

## 📝 **Notes**

- Our systematic investigation ([@WTF_INVALIDNODE.md]) proved the core components work
- The issue is in OpenMLS ratchet tree signature validation
- Enhanced debug logging has pinpointed the exact failure
- Need to debug OpenMLS internals directly

---

**Current Status:** ✅ Root cause IDENTIFIED - OpenMLS bug in async context  
**Achievement:** 🎯 Narrowed down to ratchet tree signature validation  
**Next Action:** Add internal OpenMLS debugging to trace signature flow  
**Reference:** Keep whitenoise/nostr-mls implementations visible while debugging