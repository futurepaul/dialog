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
# Start the local Nostr relay first
nak serve --verbose

# In a new terminal, set up the environment
export DIALOG_RELAY="ws://localhost:10547"
export TEST_DIR="/tmp/dialog_test_$(date +%s)"
mkdir -p $TEST_DIR

# Build the CLI
cargo build --bin dialog_cli
```

### Important Setup Notes

1. **Each CLI command creates a new process** - This means that each command runs with its own DialogLib instance and connection. The connection is established when the command starts and dropped when it ends.

2. **Connection lifecycle issues** - The CLI storage's connection status check is not reliable since connections can be dropped. This was causing the "Not connected to any relays" error even when a relay URL was configured.

3. **Secret key usage** - The CLI uses the `DIALOG_SECRET_KEY` environment variable or the `--secret-key` flag to identify users. Each user needs their own secret key.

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

### Stage 6: Group Creation ✅
- [x] Alice creates a new group named "Test Conversation"
- [x] Capture group ID from creation output
- [x] Verify Alice can list groups and see the new group
- [x] Alice invites Bob to the group (fixed connection issue)

### Stage 7: Invitation Handling ⚠️
- [x] Bob lists pending invitations (works after connection fix)
- [ ] Bob accepts the invitation from Alice (blocked by TreeSync error)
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

3. **add-members connection issue** ✅ FIXED
   - The command was getting "Not connected to any relays" error
   - Fixed by improving connection handling to check actual relay connection status
   - Now properly establishes connection before fetching key packages
   
4. **Key package errors on accept-invite** 🔧 NEW ISSUE FOUND
   - Getting `NoMatchingKeyPackage` error when Bob tries to accept invitation
   - The welcome message references a key package hash that Bob has locally
   - But the MLS service can't find it when creating the staged welcome
   - This appears to be a key package storage/retrieval issue in the MLS service

## Current Test Results Summary

### ✅ Passing Stages (5/8 core stages)
- **Stage 1**: Identity Generation
- **Stage 2**: Connection Testing  
- **Stage 3**: Profile Publishing (after fixing subscribe_and_wait)
- **Stage 4**: Contact Management (after fixing persistence)
- **Stage 5**: KeyPackage Publishing

### ⚠️ Partially Working (2/8 core stages)
- **Stage 6**: Group Creation (creation works, invitation sending works after fix)
- **Stage 7**: Invitation Handling (Bob can see invites but accept fails with TreeSync error)

### ❌ Blocked Stages (1/8 core stages)
- **Stage 8**: Message Exchange (blocked by TreeSync error in accept-invite)

### Outstanding Issues
1. **TreeSync InvalidNodeSignature error** when accepting invitations
   - Bob gets error when trying to join group via accept-invite
   - Likely due to key package mismatch between local storage and relay
   - This blocks group messaging functionality

## Implementation Details

### Contact Persistence Fix
- Added `store_contacts()` and `load_contacts()` methods to `UnifiedEventStore`
- Uses custom Kind 29004 (local-only) for contact storage
- Contact data is encrypted using NIP-04 self-encryption
- Contacts are automatically loaded on DialogLib startup
- Contacts are automatically saved when added/removed

### Connection Handling Fix for CLI Commands
- Problem: Each CLI command creates a new process with its own DialogLib instance
- The `storage.connection_status` check was unreliable as connections could be dropped
- Solution: Check actual relay connection status using `client.relays()` and `RelayStatus::Connected`
- If no active connections, establish connection before proceeding with operations
- Applied fix to: `add_members_to_group`, `list_pending_invites`, `accept_invite`, and `accept_all_invites`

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