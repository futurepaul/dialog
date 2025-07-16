# Plan: Get Tests Working Fully

## Current Status

✅ **MAJOR PROGRESS**: Key packages are now being published to the relay! The `publish_keypackages` command has been fixed and is successfully creating and sending Nostr events.

### What's Working:
- ✅ Key packages are published as Kind 443 events
- ✅ Events are successfully stored on the relay
- ✅ Connection handling ensures relay is connected before publishing
- ✅ Debug logging shows full event flow
- ✅ `test_key_package_publishing` test passes

### What Still Needs Work:
- ❌ Invite flow - Bob is not receiving invites after group creation
- ❌ Welcome messages may not be properly formatted or delivered
- ❌ Full end-to-end messaging test still failing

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

### Phase 3: Fix Invite/Welcome Message Flow - IN PROGRESS
1. ❌ Debug why Bob isn't receiving invites
2. ❌ Verify welcome messages are properly gift-wrapped
3. ❌ Check invite fetching filters and relay queries
4. ❌ Add retry logic for fetching invites

### Phase 4: Complete End-to-End Testing
1. ✅ Verify key packages are published
2. ❌ Fix invite acceptance flow
3. ❌ Test message exchange between group members
4. ❌ Add group member verification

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
- [ ] Invites are sent and can be accepted ❌
- [ ] Messages can be exchanged between group members
- [ ] All tests pass consistently

## Next Steps

1. ✅ Fixed `publish_keypackages` implementation
2. ✅ `test_key_package_publishing` passing!
3. 🔄 Debug invite/welcome message flow
4. Fix invite fetching and acceptance
5. Get full integration test passing

## Current Blocker

The main issue now is that Bob is not receiving invites. The test shows:
- Alice successfully creates the group
- Alice adds Bob as a member (fetches his key package successfully)
- Welcome message is sent
- But when Bob fetches invites, none are found

This suggests the welcome message is either:
1. Not being properly gift-wrapped
2. Not using the correct filter when fetching
3. Not being sent to the relay correctly