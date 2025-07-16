# Plan: Get Tests Working Fully

## Current Status

✅ **MAJOR PROGRESS**: Key packages are now being published to the relay AND the invite flow is working! Bob can successfully receive and find invites.

### What's Working:
- ✅ Key packages are published as Kind 443 events
- ✅ Events are successfully stored on the relay
- ✅ Connection handling ensures relay is connected before publishing
- ✅ Debug logging shows full event flow
- ✅ `test_key_package_publishing` test passes
- ✅ Welcome messages are properly gift-wrapped and sent to relay
- ✅ Bob can fetch and find invites using correct GiftWrap filter
- ✅ Invite acceptance flow populates cache correctly
- ✅ MLS key package matching during welcome processing (NoMatchingKeyPackage error fixed)
- ✅ Storage backend consistency ensures same LMDB instance used across operations

### What Still Needs Work:
- ❌ MLS processing error: `InvalidNodeSignature` when accepting invites
- ❌ Full end-to-end messaging test still failing at MLS level

## Critical Issues Found

### 1. ✅ FIXED: publish_keypackages Not Actually Publishing

**Solution Implemented**:
```rust
// Now properly creates and sends events
let event = EventBuilder::new(
    Kind::Custom(443),
    hex::encode(&result.serialized_key_package)
)
.sign_with_keys(&storage.keys)?;

storage.client.send_event(&event).await?;
```

**Result**: Key packages are now successfully published to the relay and can be fetched by other users!

### 2. ✅ FIXED: Missing send_message Command

**Solution Implemented**: Created `send_message` function in `commands/message.rs`:
```rust
pub async fn send_message(
    storage: &CliStorage,
    group_id_hex: &str,
    message: &str
) -> Result<EventId, CliError>
```

**Result**: Message sending can now be tested programmatically!

### 3. ✅ FIXED: fetch_messages Returns Unit

**Solution Implemented**: Created `fetch_messages_with_result` that returns `Vec<Message>` for testing:
```rust
pub async fn fetch_messages_with_result(
    storage: &CliStorage,
    group_id: &str,
    limit: usize,
    since: Option<i64>
) -> Result<Vec<Message>, CliError>
```

**Result**: Tests can now verify message content!

## Implementation Tasks

### ✅ Phase 1: Fix Key Package Publishing - COMPLETED

### ✅ Phase 2: Add Missing Commands - COMPLETED

### ✅ Phase 3: Fix Invite/Welcome Message Flow - COMPLETED
1. ✅ Debug why Bob isn't receiving invites
2. ✅ Verify welcome messages are properly gift-wrapped
3. ✅ Check invite fetching filters and relay queries
4. ✅ Fix invite acceptance flow

### Phase 4: Complete End-to-End Testing - IN PROGRESS
1. ✅ Verify key packages are published
2. ✅ Fix invite acceptance flow
3. ✅ Fix MLS key package matching during welcome processing
4. ❌ Fix MLS signature verification (InvalidNodeSignature error)
5. ❌ Test message exchange between group members
6. ❌ Add group member verification

## Test Requirements

For the full relay integration test to work, we need:

1. **Key Package Flow**:
   - Alice publishes key packages → Events stored on relay
   - Bob publishes key packages → Events stored on relay
   - When creating group, Alice can fetch Bob's key packages

2. **Invite Flow**:
   - Alice creates group with Bob as member
   - Welcome message is sent to relay
   - Bob can fetch and process welcome message
   - Bob accepts invite and joins group

3. **Message Flow**:
   - Alice sends message → Event stored on relay
   - Bob fetches messages → Sees Alice's message
   - Bob sends message → Event stored on relay
   - Alice fetches messages → Sees Bob's message

## Quick Wins

1. **Fix publish_keypackages** - This is the main blocker
2. **Add debug logging** to see what events are being sent/received
3. **Add relay event verification** in tests to ensure events are stored

## Testing Strategy

1. Start with simple unit tests for each command
2. Test relay connectivity separately
3. Test key package publishing/fetching separately
4. Only then test the full flow

## Success Criteria

- [x] Key packages are actually published to relay (visible in nak logs) ✅
- [x] Groups can be created with members who have published key packages ✅
- [x] Invites are sent and can be accepted ✅
- [x] MLS processing works correctly (NoMatchingKeyPackage error fixed) ✅
- [ ] MLS signature verification works correctly (InvalidNodeSignature error fixed) ❌
- [ ] Messages can be exchanged between group members
- [ ] All tests pass consistently

## Next Steps

1. ✅ Fixed `publish_keypackages` implementation
2. ✅ `test_key_package_publishing` passing!
3. ✅ Fixed invite/welcome message flow
4. ✅ Fixed invite fetching and acceptance
5. ✅ Fixed NoMatchingKeyPackage error in MLS processing
6. ✅ Completed audit of all dialog_lib usage to ensure consistent storage backend usage
7. 🔄 Debug InvalidNodeSignature error in MLS processing
8. 🔄 Investigate key package serialization/deserialization integrity
9. Get full integration test passing

## Current Blocker

The invite flow is now working correctly! Bob can successfully receive and find invites, and the `NoMatchingKeyPackage` error has been resolved. The current issue is during MLS processing:

**Error**: `InvalidNodeSignature` when Bob tries to accept the invite

**What's happening**:
- Alice successfully creates the group
- Alice adds Bob as a member (fetches his key package successfully)
- Welcome message is properly gift-wrapped and sent to relay
- Bob fetches invites and finds them correctly
- Bob's key package is now found successfully (NoMatchingKeyPackage error fixed!)
- But when Bob tries to process the welcome message, MLS signature verification fails

**Root cause**: The MLS signature verification is failing, which could be due to:
1. Signature format mismatch between generation and processing
2. Cryptographic key issues in the MLS group tree
3. Incorrect signature verification parameters

## Recent Fixes Implemented

### 4. ✅ FIXED: Invite Flow Issues

**Problems Fixed**:
- Welcome messages using wrong Kind (Custom(10102) instead of Kind::MlsWelcome/444)
- Group ID tagged with custom "group_id" instead of standard "h" tag per NIP-EE
- Invite acceptance not populating cache before processing
- Gift-wrap processing checking wrong Kind

**Solutions**:
```rust
// Fixed welcome message format
let rumor = UnsignedEvent::new(
    sender_keys.public_key(),
    nostr::Timestamp::now(),
    Kind::MlsWelcome, // Kind 444 - standard MLS welcome
    vec![
        Tag::custom(TagKind::SingleLetter(SingleLetterTag::lowercase(nostr::Alphabet::H)), 
                   vec![group_id.to_string()]), // Standard "h" tag
        Tag::custom(TagKind::Custom("type".into()), vec!["welcome".to_string()]),
    ],
    nostr::util::hex::encode(welcome_data)
);

// Fixed invite acceptance to populate cache
dialog_lib.list_pending_invites().await?; // Populate cache first
dialog_lib.accept_invite(group_id).await?; // Then accept
```

**Result**: Bob can now successfully receive, find, and attempt to accept invites!

### 5. ✅ FIXED: NoMatchingKeyPackage Error - Storage Backend Isolation

**Problem**: The `NoMatchingKeyPackage` error occurred because different parts of the application were using separate LMDB backend instances, causing key packages generated by one instance to be unavailable to another.

**Root Cause Analysis**:
1. **Instance Isolation**: The `accept_invite` function was creating a new `DialogLib` instance with `new_with_keys()`, which created a completely new storage backend instead of using the existing one.
2. **Incorrect Function Signature**: The `process_welcome` function was incorrectly trying to use a newly generated key package instead of finding the existing one from the OpenMLS storage.
3. **Storage Path Mismatch**: Each DialogLib instance was creating its own storage path, preventing key package sharing between instances.

**Solutions Implemented**:
```rust
// 1. Fixed process_welcome function signature
pub fn process_welcome(
    &self,
    welcome_data: &[u8],
) -> Result<JoinGroupResult> {
    // No longer generates new key package - uses existing ones from storage
    let (mls_group, nostr_group_data) = self.parse_serialized_welcome(welcome_data)?;
    // ...
}

// 2. Fixed accept_invite to use same storage backend
pub async fn accept_invite(storage: &CliStorage, group_id: &str) -> Result<(), CliError> {
    // IMPORTANT: Use same storage path as MLS service
    let storage_path = storage.get_storage_path();
    let dialog_lib = dialog_lib::DialogLib::new_with_storage(
        storage.keys.clone(),
        storage.relay_url.clone(),
        storage_path
    ).await?;
    // ...
}

// 3. Added storage path accessor to CliStorage
impl CliStorage {
    pub fn get_storage_path(&self) -> &Path {
        &self.storage_path
    }
}
```

**Result**: The `NoMatchingKeyPackage` error is now resolved! Bob's key packages are properly available when processing welcome messages because both the MLS service and DialogLib instances use the same LMDB backend.

**Key Learning**: In a persistent storage system, it's critical to ensure that all operations for the same user identity use the same storage backend instance. This prevents data isolation issues and ensures consistency across the application.

### 6. ❌ CURRENT ISSUE: InvalidNodeSignature Error

**Problem**: After fixing the key package storage issue, the test now progresses further but encounters an `InvalidNodeSignature` error during MLS group processing.

### 7. ✅ FIXED: Storage Backend Consistency Across Application

**Problem**: After fixing the `accept_invite` function, there were still other places in the application where DialogLib instances were being created with `new_with_keys()`, which creates separate storage backends instead of using the shared storage.

**Comprehensive Audit Results**:
Found and fixed inconsistent DialogLib usage in:
- `dialog_cli/src/commands/group.rs`: `list_pending_invites()` and `accept_all_invites()` functions
- `dialog_cli/src/commands/message.rs`: `fetch_messages()` and streaming message functions
- `dialog_cli/tests/relay_integration_test.rs`: Test helper functions

**Solutions Applied**:
```rust
// Before: Creates new storage backend
let dialog_lib = dialog_lib::DialogLib::new_with_keys(storage.keys.clone()).await?;

// After: Uses same storage backend as MLS service
let storage_path = storage.get_storage_path();
let dialog_lib = dialog_lib::DialogLib::new_with_storage(
    storage.keys.clone(),
    storage.relay_url.clone(),
    storage_path
).await?;
```

**Result**: All DialogLib instances across the application now use consistent storage backends, ensuring that key packages and other MLS data are properly shared between operations.

### 8. 🔄 CURRENT INVESTIGATION: InvalidNodeSignature Error - Advanced Debugging

**Current Status**: The `NoMatchingKeyPackage` error is **completely resolved**. The test now progresses much further and shows:

✅ **Alice's Side (Working Perfectly)**:
- Successfully creates group
- Successfully adds Bob as member using his key package from relay
- Key package hash verification: `5BD703B51572D5B5DE34288E04571D9FF5C8950AE5371BFAA4B8B2CA5103EB1D`
- Successfully creates and sends welcome message

✅ **Bob's Side (Working Until MLS Processing)**:
- Successfully receives and finds invites
- Successfully fetches welcome message (1111 bytes)
- Storage backend consistency is now ensured

❌ **Remaining Issue**: `InvalidNodeSignature` error occurs specifically during `StagedWelcome::new_from_welcome()` in the OpenMLS library when Bob tries to process Alice's welcome message.

**Investigation Findings**:
1. **Ratchet Tree Dependency**: Disabling ratchet tree extension causes `MissingRatchetTree` error, confirming it's required
2. **Ciphersuite Consistency**: Both Alice and Bob use the same ciphersuite (`MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519`)
3. **Key Package Integrity**: Alice successfully uses Bob's key package to create the welcome message
4. **Error Location**: The failure occurs in OpenMLS's signature verification of the ratchet tree nodes

**Suspected Root Causes**:
1. **Key Package Serialization Corruption**: The key package might be altered during serialization/deserialization from relay
2. **Signature Verification Mismatch**: There might be a cryptographic incompatibility in signature generation vs. verification
3. **OpenMLS Version Issues**: Potential compatibility issues with the OpenMLS library version

**Next Investigation Steps**:
1. Test key package serialization/deserialization integrity to ensure signatures are preserved
2. Investigate potential OpenMLS library or dependency version issues
3. Compare the exact key package data that Alice uses vs. what Bob has in storage