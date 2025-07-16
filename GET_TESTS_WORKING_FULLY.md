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

### What Still Needs Work:
- ❌ MLS processing error: `NoMatchingKeyPackage` when accepting invites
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
3. ❌ Fix MLS key package matching during welcome processing
4. ❌ Test message exchange between group members
5. ❌ Add group member verification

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
- [ ] MLS processing works correctly (NoMatchingKeyPackage error fixed) ❌
- [ ] Messages can be exchanged between group members
- [ ] All tests pass consistently

## Next Steps

1. ✅ Fixed `publish_keypackages` implementation
2. ✅ `test_key_package_publishing` passing!
3. ✅ Fixed invite/welcome message flow
4. ✅ Fixed invite fetching and acceptance
5. 🔄 Debug NoMatchingKeyPackage error in MLS processing
6. Get full integration test passing

## Current Blocker

The invite flow is now working correctly! Bob can successfully receive and find invites. The current issue is during MLS processing:

**Error**: `NoMatchingKeyPackage` when Bob tries to accept the invite

**What's happening**:
- Alice successfully creates the group
- Alice adds Bob as a member (fetches his key package successfully)
- Welcome message is properly gift-wrapped and sent to relay
- Bob fetches invites and finds them correctly
- But when Bob tries to process the welcome message, MLS can't find the matching key package

**Root cause**: The MLS library can't match the key package used in the welcome message with Bob's stored key packages. This suggests either:
1. Key package storage/retrieval issue in dialog_mls
2. Key package format mismatch between generation and processing
3. Key package not being properly stored when published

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