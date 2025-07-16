# Plan: Get Tests Working Fully

## Current Status

We have created comprehensive tests for the dialog_cli, but the relay integration tests are failing due to implementation issues in the CLI commands. This document outlines what needs to be fixed to get full end-to-end testing working.

## Critical Issues Found

### 1. ❌ publish_keypackages Not Actually Publishing

**Issue**: The `publish_keypackages` function in `dialog_cli/src/commands/identity.rs` only generates key packages but doesn't publish them to the relay.

**Current Code**:
```rust
pub async fn publish_keypackages(storage: &CliStorage, count: Option<u32>) -> Result<(), CliError> {
    let count = count.unwrap_or(10);
    
    println!("Publishing {} key packages...", count);
    
    for i in 0..count {
        let result = storage.mls_service.generate_key_package().await?;
        println!("Generated key package {}/{}: {} bytes", 
            i + 1, 
            count, 
            result.serialized_key_package.len()
        );
        // ❌ MISSING: Create and send Nostr event!
    }
    
    println!("Successfully published {} key packages", count);
    Ok(())
}
```

**What's Missing**:
- Need to create a Nostr event with Kind::Custom(443) containing the key package
- Need to send the event to the relay using `storage.client.send_event()`

**Evidence**: 
- Nak server logs show requests for key packages but "events stored: 0"
- The test fails with "No key package found for [pubkey]"

### 2. ❌ Missing send_message Command

**Issue**: There's no `send_message` function in the commands module. It's handled directly in main.rs.

**Impact**: Makes it harder to test message sending programmatically.

**Solution**: Extract the send_message logic from main.rs into a proper command function.

### 3. ❌ fetch_messages Returns Unit

**Issue**: The `fetch_messages` command only prints to stdout and returns `()`, making it impossible to verify messages in tests.

**Solution**: Create a variant that returns the actual messages for testing purposes.

## Implementation Tasks

### Phase 1: Fix Key Package Publishing
1. Update `publish_keypackages` to actually send events:
   ```rust
   for i in 0..count {
       let result = storage.mls_service.generate_key_package().await?;
       
       // Create the event
       let event = EventBuilder::new(
           Kind::Custom(443),
           serde_json::to_string(&result.serialized_key_package)?,
           []
       )
       .sign(&storage.keys)
       .await?;
       
       // Send to relay
       storage.client.send_event(event).await?;
       
       println!("Published key package {}/{}", i + 1, count);
   }
   ```

### Phase 2: Add Missing Commands
1. Create `send_message` command function
2. Create `fetch_messages_with_result` that returns messages instead of just printing

### Phase 3: Fix Group Creation Flow
1. Ensure welcome messages are properly sent to relay after group creation
2. Add proper error handling for missing key packages
3. Add retry logic for fetching key packages

### Phase 4: Update Tests
1. Add verification that key packages are actually published
2. Add message content verification  
3. Add group member verification after invite acceptance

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

- [ ] Key packages are actually published to relay (visible in nak logs)
- [ ] Groups can be created with members who have published key packages
- [ ] Invites are sent and can be accepted
- [ ] Messages can be exchanged between group members
- [ ] All tests pass consistently

## Next Steps

1. Fix `publish_keypackages` implementation
2. Run `test_key_package_publishing` to verify fix
3. Add event verification to tests
4. Fix remaining issues one by one
5. Get full integration test passing