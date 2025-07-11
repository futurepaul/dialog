# Current Limitations

## MLS Group Member Management

Due to the current architecture of `dialog_mls` using MemoryStorage instead of persistent storage, there's a limitation when adding members to groups in the TUI:

### The Issue
- Groups are created successfully and stored in LMDB
- However, when trying to add members, `dialog_mls` attempts to deserialize the group state
- The deserialization fails with: "Cross-session group loading not supported with MemoryStorage"

### Root Cause
The `dialog_mls` library expects to be able to serialize and deserialize MLS groups between operations, but OpenMLS with MemoryStorage doesn't support this pattern. Each operation would need the actual MlsGroup object in memory, which is lost after group creation.

### Current Workaround
Members must be added using the CLI instead of the TUI:
```bash
dialog_cli add-member <group_id> <member_pubkey>
```

### Long-term Solution
As documented in `serialization_and_persistence.md`, the proper fix is to implement a persistent storage provider for OpenMLS (Phase 4 of the plan) that would:
1. Store the full MLS state including ratchet trees, epoch secrets, etc.
2. Enable true cross-session continuity
3. Allow groups to be loaded and used across restarts

### User Experience
- Groups can be created with `/create <name>`
- The `/invite` command will show an error with instructions to use the CLI
- Once members are added via CLI, messaging works normally in the TUI