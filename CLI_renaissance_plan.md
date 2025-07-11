# CLI Renaissance Plan

## Overview
This plan outlines a comprehensive upgrade of the dialog CLI to support the full MLS chat flow, making it a robust testing and debugging tool. The CLI will support all functionality available in dialog_lib, enabling systematic testing of the entire MLS messaging system.

## Goals
1. **Full Feature Parity**: CLI must support every function in dialog_lib
2. **Testing Support**: Include database wipe functionality for clean test runs
3. **Complete MLS Flow**: Support the entire lifecycle from key packages to group management
4. **Clean Architecture**: Ensure all storage uses LMDB consistently (no lingering MemoryStorage)
5. **Debugging Tools**: Add commands to inspect database state and debug issues

## Phase 1: Storage Audit & Cleanup ✅
**Status**: COMPLETED

### Findings
- ✅ No MemoryStorage usage found in active code
- ✅ All storage uses LMDB backend consistently
- ✅ dialog_mls uses LmdbDialogMls with proper persistent storage
- ❌ Misleading error messages reference MemoryStorage (needs cleanup)

### Action Items
- [ ] Update error messages to remove MemoryStorage references
- [ ] Document that "ephemeral" mode means temp LMDB database

## Phase 2: Core Infrastructure Commands

### 2.1 Database Management
```bash
# Wipe database (for fresh testing)
dialog_cli --sk env wipe-db [--confirm]

# Database info/stats
dialog_cli --sk env db-info

# Export database (for debugging)
dialog_cli --sk env export-db --output backup.lmdb

# Import database
dialog_cli --sk env import-db --input backup.lmdb
```

### 2.2 Connection Management
```bash
# Connect to relay
dialog_cli --sk env connect [--relay wss://relay.example.com]

# Disconnect from relay
dialog_cli --sk env disconnect

# Connection status
dialog_cli --sk env status
```

## Phase 3: Identity & Profile Management

### 3.1 Key Management
```bash
# Generate new keys (creates new identity)
dialog_cli generate-keys [--output keys.json]

# Get public key
dialog_cli --sk env get-pubkey

# Generate and publish key packages
dialog_cli --sk env publish-keypackages [--count 10]

# List published key packages
dialog_cli --sk env list-keypackages [--mine | --pubkey <hex>]

# Refresh key packages
dialog_cli --sk env refresh-keypackages
```

### 3.2 Profile Management
```bash
# Publish profile
dialog_cli --sk env publish-profile --name "Alice" [--about "..."] [--picture "..."]

# Get profile
dialog_cli --sk env get-profile [--pubkey <hex>]

# Update profile
dialog_cli --sk env update-profile [--name "..."] [--about "..."] [--picture "..."]
```

## Phase 4: Contact Management

```bash
# Add contact
dialog_cli --sk env add-contact --pubkey <hex> [--fetch-profile]

# List contacts
dialog_cli --sk env list-contacts [--with-profiles]

# Remove contact
dialog_cli --sk env remove-contact --pubkey <hex>

# Sync contacts (fetch latest profiles)
dialog_cli --sk env sync-contacts
```

## Phase 5: Group Management

### 5.1 Group Creation
```bash
# Create group (empty)
dialog_cli --sk env create-group --name "Team Chat" [--description "..."]

# Create group with members (one-stage creation)
dialog_cli --sk env create-group --name "Team Chat" --members <pubkey1>,<pubkey2>,...

# Create group from contacts
dialog_cli --sk env create-group --name "Friends" --from-contacts
```

### 5.2 Group Operations
```bash
# List groups
dialog_cli --sk env list-groups [--verbose]

# Get group info
dialog_cli --sk env group-info --group-id <hex>

# Get group members
dialog_cli --sk env group-members --group-id <hex>

# Leave group
dialog_cli --sk env leave-group --group-id <hex>

# Delete group (if admin)
dialog_cli --sk env delete-group --group-id <hex>
```

### 5.3 Member Management
```bash
# Add members to group
dialog_cli --sk env add-members --group-id <hex> --members <pubkey1>,<pubkey2>,...

# Remove member from group
dialog_cli --sk env remove-member --group-id <hex> --member <pubkey>

# Update member role (future: admin support)
dialog_cli --sk env update-member --group-id <hex> --member <pubkey> --role admin
```

## Phase 6: Invite Management

### 6.1 Sending Invites
```bash
# List pending invites (sent but not accepted)
dialog_cli --sk env list-sent-invites

# Resend invite
dialog_cli --sk env resend-invite --group-id <hex> --member <pubkey>

# Cancel invite
dialog_cli --sk env cancel-invite --group-id <hex> --member <pubkey>
```

### 6.2 Receiving Invites
```bash
# List pending invites (received)
dialog_cli --sk env list-invites [--verbose]

# Accept invite
dialog_cli --sk env accept-invite --group-id <hex>

# Reject invite
dialog_cli --sk env reject-invite --group-id <hex>

# Accept all invites
dialog_cli --sk env accept-all-invites
```

## Phase 7: Messaging

### 7.1 Sending Messages
```bash
# Send message to group
dialog_cli --sk env send --group-id <hex> --message "Hello, world!"

# Send message from stdin
echo "Long message" | dialog_cli --sk env send --group-id <hex> --stdin

# Send file (future)
dialog_cli --sk env send-file --group-id <hex> --file document.pdf
```

### 7.2 Receiving Messages
```bash
# Fetch messages for a group
dialog_cli --sk env fetch-messages --group-id <hex> [--since <timestamp>] [--limit 50]

# Watch for new messages (real-time)
dialog_cli --sk env watch --group-id <hex>

# Watch all groups
dialog_cli --sk env watch-all

# Export messages
dialog_cli --sk env export-messages --group-id <hex> --format [json|csv|txt]
```

## Phase 8: Debugging & Diagnostics

```bash
# MLS tree inspection
dialog_cli --sk env mls-tree --group-id <hex>

# Group state dump
dialog_cli --sk env dump-group-state --group-id <hex>

# Verify group consistency
dialog_cli --sk env verify-group --group-id <hex>

# Process pending commits
dialog_cli --sk env process-commits --group-id <hex>

# Re-sync group from relay
dialog_cli --sk env sync-group --group-id <hex>

# Debug TreeSyncError issues
dialog_cli --sk env debug-tree-sync --group-id <hex>
```

## Phase 9: Testing Utilities

### 9.1 Automated Testing
```bash
# Run integration test suite
dialog_cli test integration

# Run specific test scenario
dialog_cli test scenario --name "invite-flow"

# Generate test data
dialog_cli test generate --users 5 --groups 3 --messages 100
```

### 9.2 Multi-User Simulation
```bash
# Start multiple CLI instances with different keys
dialog_cli test multi-user --config test-users.json

# Scripted interactions
dialog_cli test script --file test-scenario.yaml
```

## Phase 10: Implementation Strategy

### 10.1 Refactor CLI Structure
- [ ] Move from flat command structure to organized subcommands
- [ ] Implement proper command contexts to reduce repetition
- [ ] Add --json output format for all commands
- [ ] Implement proper error handling and user feedback

### 10.2 Add Missing dialog_lib Bindings
- [ ] Map all dialog_lib public functions to CLI commands
- [ ] Ensure consistent parameter naming
- [ ] Add appropriate default values
- [ ] Implement batch operations where sensible

### 10.3 Storage Management
- [ ] Implement wipe_db functionality
- [ ] Add database import/export
- [ ] Create temporary database support for testing
- [ ] Add database migration support

### 10.4 Enhanced Testing Support
- [ ] Create test fixture generation
- [ ] Add performance benchmarking commands
- [ ] Implement scenario recording/playback
- [ ] Add chaos testing modes

## Implementation Order

1. **Week 1: Core Infrastructure**
   - Database management commands
   - Connection management
   - Basic refactoring of CLI structure

2. **Week 2: Identity & Contacts**
   - Key package management
   - Profile management
   - Contact management

3. **Week 3: Group Operations**
   - Group creation (including one-stage with members)
   - Group management
   - Member management

4. **Week 4: Invites & Messaging**
   - Complete invite flow (send/receive/accept/reject)
   - Message sending and receiving
   - Real-time watching

5. **Week 5: Debugging & Testing**
   - Debugging commands
   - Testing utilities
   - Documentation

## Success Criteria

1. **Feature Complete**: Every dialog_lib function has a corresponding CLI command
2. **Testable**: Can run complete MLS flow scenarios from the CLI
3. **Debuggable**: Can inspect and diagnose any state issues
4. **Reliable**: Consistent LMDB storage with no memory-only operations
5. **Documented**: Comprehensive help text and examples for all commands

## Testing the TreeSyncError Issue

Once implemented, we can debug the current invite acceptance issue:

```bash
# Alice creates a group
alice_cli create-group --name "Test Group"
# Output: Group ID: abc123...

# Alice publishes key packages for Bob
bob_cli publish-keypackages

# Alice adds Bob to the group
alice_cli add-members --group-id abc123 --members <bob_pubkey>

# Bob lists his invites
bob_cli list-invites
# Should show the invite

# Bob accepts the invite (currently failing)
bob_cli accept-invite --group-id abc123

# Debug the tree sync issue
bob_cli debug-tree-sync --group-id abc123
alice_cli debug-tree-sync --group-id abc123
```

## Notes

- All commands should support --json output for scripting
- All commands should have proper --help documentation
- Consider adding a `dialog_cli shell` mode for interactive use
- Add --verbose flag for debugging output
- Ensure all async operations have proper progress indicators

## Future Enhancements

1. **Web API Mode**: Run CLI as a REST API server
2. **Plugin System**: Allow custom commands via plugins
3. **GUI Wrapper**: Simple GUI for common operations
4. **Performance Profiling**: Built-in performance analysis
5. **Multi-Relay Support**: Connect to multiple relays simultaneously