# Dialog CLI Integration Test Plan

## Overview

This document outlines a comprehensive integration test for the dialog_cli that verifies the complete workflow between two users (Alice and Bob) including identity creation, profile publishing, contact management, group creation, and message exchange.

**Status**: Test implementation completed with 2 major bugs fixed (2025-07-18)

## Prerequisites

- [ ] Local Nostr relay running at `ws://localhost:10547` (via `nak serve --verbose`)
- [ ] dialog_cli built and available in PATH
- [ ] Clean test environment (no existing databases)

## Environment Setup

```bash
export DIALOG_RELAY="ws://localhost:10547"
export TEST_DIR="/tmp/dialog_test_$(date +%s)"
mkdir -p $TEST_DIR
```

## Test Stages

### Stage 1: Identity Generation ✅
- [x] Generate keys for Alice
- [x] Generate keys for Bob
- [x] Verify both users can retrieve their public keys
- [x] Store keys in environment variables for reuse

### Stage 2: Connection Testing ✅
- [x] Alice connects to relay
- [x] Bob connects to relay
- [x] Verify connection status for both users

### Stage 3: Profile Publishing ✅
- [x] Alice publishes profile with name "Alice Test"
- [x] Bob publishes profile with name "Bob Test"
- [x] Verify profiles are published successfully
- [x] Verify Alice can fetch Bob's profile (after fixing bug)
- [x] Verify Bob can fetch Alice's profile (after fixing bug)

### Stage 4: Contact Management ✅
- [x] Alice adds Bob as a contact
- [x] Bob adds Alice as a contact
- [x] Verify both users can list their contacts (after fixing persistence)
- [x] Verify contact information is correct

### Stage 5: KeyPackage Publishing ✅
- [x] Alice publishes keypackages
- [x] Bob publishes keypackages
- [x] Verify keypackages are available for both users

### Stage 6: Group Creation ⚠️
- [x] Alice creates a new group named "Test Conversation"
- [x] Capture group ID from creation output
- [x] Verify Alice can list groups and see the new group
- [ ] ~~Alice invites Bob to the group~~ (blocked by hanging issue)

### Stage 7: Invitation Handling ❌
- [ ] Bob lists pending invitations (blocked by invitation issue)
- [ ] Bob accepts the invitation from Alice (blocked by invitation issue)
- [ ] Verify Bob can now see the group in his group list (blocked)
- [ ] Verify both users see each other as group members (blocked)

### Stage 8: Message Exchange ❌
- [ ] Alice sends "ping" message to the group (blocked)
- [ ] Bob fetches messages and verifies he can read "ping" (blocked)
- [ ] Bob sends "pong" message to the group (blocked)
- [ ] Alice fetches messages and verifies she can read "pong" (blocked)
- [ ] Verify message ordering and timestamps (blocked)

### Stage 9: Advanced Testing
- [ ] Test message fetching with pagination
- [ ] Test group member listing
- [ ] Test profile updates
- [ ] Test keypackage refresh

### Stage 10: Cleanup
- [ ] Both users leave the group
- [ ] Disconnect from relay
- [ ] Clean up test databases

## Error Scenarios to Test

- [ ] Missing relay URL (should fail gracefully)
- [ ] Invalid secret keys
- [ ] Attempting to message non-existent groups
- [ ] Attempting to add non-existent contacts
- [ ] Attempting to accept non-existent invitations

## Success Criteria

1. All commands execute without errors
2. Messages are successfully encrypted and decrypted
3. All state changes are properly synchronized via the relay
4. Error cases are handled gracefully with helpful messages

## Test Script Implementation

The test will be implemented as a shell script `test_dialog_flow.sh` that:
1. Sets up the test environment
2. Executes each stage with verification
3. **When bugs are found during testing:**
   - Use debugging tools (e.g., `nak req`) to investigate
   - Fix the bug in the codebase
   - Re-run the test to verify the fix
4. Reports success/failure for each step
5. Cleans up after completion

## Debugging Tools

- Use `nak req` to query events on the relay:
  ```bash
  # Query profile events (kind 0)
  nak req -k 0 -a <pubkey> ws://localhost:10547
  
  # Query with limit
  nak req -k 0 -l 10 ws://localhost:10547
  ```

## Command Reference

```bash
# Generate keys
dialog_cli generate-keys

# Connect to relay
dialog_cli connect

# Publish profile
dialog_cli publish-profile --name "User Name"

# Add contact
dialog_cli add-contact <pubkey>

# Publish keypackages
dialog_cli publish-keypackages

# Create group
dialog_cli create-group --name "Group Name"

# Add member to group
dialog_cli add-members --group-id <id> --member <pubkey>

# List invitations
dialog_cli list-invites

# Accept invitation
dialog_cli accept-invite --group-id <id>

# Send message
dialog_cli send-message --group-id <id> --message "text"

# Fetch messages
dialog_cli fetch-messages --group-id <id>
```

## Test Results

### Bugs Found

1. **subscribe_and_wait bug** ✅ FIXED
   - The function was querying the local database instead of fetching from relay
   - Fixed by changing to use `client.fetch_events()` instead

2. **Contact persistence issue** ✅ FIXED
   - Contacts were only stored in memory in `DialogLib`
   - Each CLI command runs in a new process, so contacts were lost
   - Fixed by implementing encrypted local storage using custom Kind 29004 events
   - Contacts now persist across CLI command invocations

3. **add-members hanging issue** 🔧 TO FIX
   - The command hangs when trying to fetch keypackages
   - Appears to be an issue with the fetch_events timeout or processing

## Current Test Results Summary

### ✅ Passing Stages (5/8 core stages)
- **Stage 1**: Identity Generation
- **Stage 2**: Connection Testing  
- **Stage 3**: Profile Publishing (after fixing subscribe_and_wait)
- **Stage 4**: Contact Management (after fixing persistence)
- **Stage 5**: KeyPackage Publishing

### ⚠️ Partially Working (1/8 core stages)
- **Stage 6**: Group Creation (creation works, invitation hangs)

### ❌ Blocked Stages (2/8 core stages)
- **Stage 7**: Invitation Handling (blocked by add-members issue)
- **Stage 8**: Message Exchange (blocked by invitation issue)

### Outstanding Issues
1. **add-members command hangs** when fetching keypackages from relay
   - This blocks group invitation functionality
   - Without invitations, group messaging cannot be tested

## Implementation Details

### Contact Persistence Fix
- Added `store_contacts()` and `load_contacts()` methods to `UnifiedEventStore`
- Uses custom Kind 29004 (local-only) for contact storage
- Contact data is encrypted using NIP-04 self-encryption
- Contacts are automatically loaded on DialogLib startup
- Contacts are automatically saved when added/removed

### Test Script Features
- Comprehensive testing from identity generation through messaging
- Automatic cleanup on completion or failure
- Color-coded output for easy status identification
- Uses `nak req` for relay event verification
- Can be re-run to verify fixes

## Notes

- Use `--debug` flag for troubleshooting
- Check relay logs for event propagation issues
- Ensure sufficient delay between operations for relay synchronization
- Consider using `watch` command for real-time message monitoring
- The test script (`test_dialog_flow.sh`) can be re-run to verify fixes
- Run `./test_dialog_flow.sh` to execute the full test suite