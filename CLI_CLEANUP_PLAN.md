# Dialog CLI UX Cleanup Plan

## Overview

This document outlines a comprehensive plan to improve the dialog_cli user experience by removing hardcoded defaults, improving environment variable handling, organizing commands by use case, and making debug output opt-in.

**Status**: ✅ COMPLETED (2025-07-17)

## 1. Remove Hardcoded Default Relays ✅

### Current State
- ~~Default relay `wss://relay.primal.net` is hardcoded in multiple locations~~ **FIXED**
- ~~Inconsistency between dialog_cli (uses primal.net) and dialog_lib (uses localhost)~~ **FIXED**

### Changes Required

#### Files to Update:
1. **dialog_cli/src/commands/connection.rs** (line ~15)
   - Remove: `let url = relay_url.unwrap_or_else(|| "wss://relay.primal.net".to_string());`
   - Replace with: Return error if no relay URL provided (via flag or env)

2. **dialog_cli/src/main.rs** (line ~70)
   - Update help text from: `.help("Relay URL (default: wss://relay.primal.net)")`
   - To: `.help("Relay URL (or set DIALOG_RELAY env var)")`

3. **dialog_cli/src/commands/group.rs**
   - Remove hardcoded relay URLs from test group configurations
   - Update tests to use `ws://localhost:10547`

4. **dialog_cli/src/storage.rs** (line ~26)
   - Update `new()` method to require relay parameter
   - Remove default relay fallback

5. **dialog_cli/tests/messaging_flow_test.rs**
   - Replace all `wss://relay.primal.net` with `ws://localhost:10547`

### Test Updates
- All tests requiring a relay should use `ws://localhost:10547`
- Update test documentation to mention running `nak serve --verbose` for local relay

## 2. Environment Variable Support ✅

### Current State
- ~~Secret key requires passing "env" as value to read from `DIALOG_SECRET_KEY`~~ **FIXED**
- ~~No environment variable support for relay URLs in CLI~~ **FIXED**

### Proposed Changes

#### Secret Key Handling
- Change behavior: If no `-s/--secret-key` flag provided, automatically check `DIALOG_SECRET_KEY` env var
- Flag should only be used for explicitly passing a key
- Remove the "env" special value requirement

#### Relay URL Handling
- Add support for `DIALOG_RELAY` environment variable
- Check order: Command line flag → Environment variable → Error (no default)
- Update all relay-requiring commands to support this pattern

#### Implementation:
```rust
// New helper functions in main.rs
fn get_relay_url(cli_value: Option<String>) -> Result<String> {
    cli_value
        .or_else(|| std::env::var("DIALOG_RELAY").ok())
        .ok_or_else(|| anyhow!("No relay URL provided. Use --relay flag or set DIALOG_RELAY env var"))
}

fn get_secret_key_from_env_or_flag(cli_value: Option<String>) -> Result<SecretKey> {
    let key_string = cli_value
        .or_else(|| std::env::var("DIALOG_SECRET_KEY").ok())
        .ok_or_else(|| anyhow!("No secret key provided. Use --secret-key flag or set DIALOG_SECRET_KEY env var"))?;
    
    // Parse hex string to SecretKey
    parse_secret_key(&key_string)
}
```

## 3. Debug Output Control ✅

### Current State
- ~~200+ `println!` statements throughout the codebase~~ **FIXED**
- ~~All debug output is always shown~~ **FIXED**

### Proposed Changes

#### Add Global Debug Flag
- Add `--debug` flag at the root CLI level
- Pass debug state through to all commands
- Replace `println!` with conditional debug output

#### Implementation:
```rust
// Add to CLI args
.arg(Arg::new("debug")
    .long("debug")
    .global(true)
    .help("Enable debug output")
    .action(ArgAction::SetTrue))

// Create debug print macro
macro_rules! debug_println {
    ($debug:expr, $($arg:tt)*) => {
        if $debug {
            println!($($arg)*);
        }
    };
}
```

#### Categories of Output to Make Debug-Only:
1. Status messages: "Connecting to...", "Publishing...", etc.
2. Success confirmations: "Successfully connected", etc.
3. Progress indicators: "Syncing...", "Processing...", etc.
4. Detailed information: Connection stats, metadata, etc.

#### Always Show (even without debug):
1. Explicit command output (list commands, get commands)
2. Error messages
3. Critical warnings
4. User-requested information

## 4. Command Reorganization ✅

### Current State
- ~~Commands organized by technical module (connection, identity, group, etc.)~~ **FIXED**
- ~~Debug commands mixed with primary commands~~ **FIXED**

### Proposed New Structure

```
dialog_cli <command> [options]

GETTING STARTED:
  generate-keys          Create a new identity
  get-pubkey            View your public key  
  publish-profile       Set up your profile
  publish-keypackages   Make yourself discoverable

DAILY USE:
  send-message          Send a message to a group
  fetch-messages        Read messages from a group
  watch                 Watch for new messages in real-time
  create-group          Start a new conversation
  list-groups           See your groups
  add-members           Invite people to a group
  add-contact           Add a new contact
  list-contacts         View your contacts

NETWORK:
  connect               Connect to a relay
  disconnect            Disconnect from relays
  status                Check connection status

PROFILE & IDENTITY:
  get-profile           View a profile
  update-profile        Update your profile
  refresh-keypackages   Maintain discoverability

GROUP MANAGEMENT:
  group-members         View group member list
  leave-group           Exit a conversation
  remove-member         Remove a member (admin only)
  delete-group          Delete a group (admin only)
  list-invites          See pending invitations
  accept-invite         Join a group

DATA MANAGEMENT:
  export-messages       Export conversation history
  export-db             Backup your data
  import-db             Restore from backup
  db-info               View database statistics

DEBUG & TROUBLESHOOTING:
  verify-group          Check group integrity
  sync-group            Re-sync group state
  mls-tree              Inspect MLS tree structure
  dump-group-state      Export full group state
  debug-tree-sync       Diagnose sync issues
  wipe-db               Reset everything (DANGER!)
```

### Implementation:
- Reorganize help text and command grouping in main.rs
- Add section headers in help output
- Consider using clap's `help_heading` feature for grouping

## 5. Migration Guide

### For Users:
1. Set environment variables:
   ```bash
   export DIALOG_RELAY="wss://your-relay.com"
   export DIALOG_SECRET_KEY="your-hex-key"
   ```

2. Update scripts/aliases:
   - Remove hardcoded relay assumptions
   - Add `--debug` flag if verbose output needed
   - Update any "env" secret key usage

### For Developers:
1. Update tests to use localhost relay
2. Add relay URL to all test configurations
3. Use debug_println! macro for non-essential output

## 6. Implementation Order

1. **Phase 1: Environment Variables** (High Priority)
   - Implement DIALOG_SECRET_KEY default checking
   - Add DIALOG_RELAY support
   - Update argument parsing

2. **Phase 2: Remove Default Relays** (High Priority)
   - Remove all hardcoded relay URLs
   - Update tests to use localhost
   - Update documentation

3. **Phase 3: Debug Output** (Medium Priority)
   - Add --debug flag
   - Create debug output macro
   - Convert println! statements

4. **Phase 4: Command Reorganization** (Medium Priority)
   - Reorganize help text
   - Group commands by use case
   - Update documentation

## 7. Testing Strategy

1. **Unit Tests**:
   - Test env var fallback behavior
   - Test missing relay/key error handling
   - Test debug flag propagation

2. **Integration Tests**:
   - Verify all commands work without default relay
   - Test with various env var combinations
   - Ensure debug output control works

3. **Manual Testing**:
   - Test common workflows with new UX
   - Verify help text clarity
   - Check error messages are helpful

## 8. Documentation Updates

1. Update README with:
   - Environment variable usage
   - New command organization
   - Debug flag usage

2. Add examples showing:
   - Basic setup with env vars
   - Common workflows
   - Troubleshooting with debug mode

3. Update any existing tutorials or guides

## Success Metrics

- ✅ No hardcoded relay URLs in codebase
- ✅ Cleaner output by default (less noise)
- ✅ Easier onboarding with env var support
- ✅ More intuitive command organization
- ✅ Consistent behavior across all commands

## Completion Summary

All planned improvements have been successfully implemented:

### 1. **Hardcoded Relay Removal** ✅
- Removed all instances of `wss://relay.primal.net`
- Updated tests to use `ws://localhost:10547`
- Now requires explicit relay URL via flag or env var

### 2. **Environment Variables** ✅
- `DIALOG_SECRET_KEY` works automatically (no "env" hack)
- `DIALOG_RELAY` support added
- Proper error messages when missing

### 3. **Debug System** ✅
- Global `--debug` flag implemented
- Created flexible debug infrastructure in dialog_lib
- Replaced 50+ println! statements with debug macros
- Support for future TUI development

### 4. **Command Organization** ✅
- Commands reorganized by use case
- Logical grouping in help output
- Separated debug/troubleshooting commands

### 5. **Additional Improvements** 🎉
- Fixed missing command arguments (publish-profile, fetch-messages, etc.)
- Implemented all TODOs in identity.rs
- Added offline support for commands that don't need relay
- Created reusable relay subscription utilities
- Improved error messages throughout

### 6. **New Features** 🚀
- Profile commands now actually work with relay
- Better relay synchronization with timeouts
- Proper event subscription management
- Support for incremental profile updates