# Dialog Architecture

## Overview

Dialog is a Nostr-based secure messaging application using MLS (Message Layer Security) for end-to-end encryption. The codebase is organized into several crates that should have clear separation of concerns.

## Current Architecture (As-Is)

Currently, the architecture has some overlapping responsibilities:

```
┌─────────────┐     ┌─────────────┐
│  dialog_cli │     │ dialog_tui  │
├─────────────┤     ├─────────────┤
│ - CliStorage│     │   (thin UI) │
│ - Commands  │     └──────┬──────┘
│ - Has Client│            │
└──────┬──────┘            │
       │                   │
       └───────┬───────────┘
               │
        ┌──────▼──────┐
        │ dialog_lib  │
        ├─────────────┤
        │ - DialogLib │
        │ - MlsService│
        │ - Has Client│
        └─────────────┘
               │
        ┌──────▼──────┐
        │ dialog_mls  │
        ├─────────────┤
        │ - Pure MLS  │
        │ - No Nostr  │
        └─────────────┘
```

### Problems with Current Architecture

1. **Duplicate Nostr Clients**: Both `CliStorage` and `DialogLib` maintain their own Nostr client instances
2. **Split Responsibilities**: Relay management and event publishing happens in multiple places
3. **Inconsistent Behavior**: Some operations use CliStorage's client (key packages) while others use DialogLib's client (gift wraps)
4. **Complexity**: Having to coordinate between two clients leads to bugs and confusion

## Target Architecture (To-Be)

The ideal architecture has clear separation of concerns with no duplication:

```
┌─────────────┐     ┌─────────────┐     ┌──────────────┐
│  dialog_cli │     │ dialog_tui  │     │ dialog_web   │
├─────────────┤     ├─────────────┤     ├──────────────┤
│ - Thin CLI  │     │ - Thin TUI  │     │ - Thin Web   │
│ - No logic  │     │ - No logic  │     │ - No logic   │
└──────┬──────┘     └──────┬──────┘     └──────┬───────┘
       │                   │                    │
       └───────────────────┴────────────────────┘
                           │
                    ┌──────▼──────┐
                    │ dialog_lib  │
                    ├─────────────┤
                    │ THE Library │
                    │ - All Logic │
                    │ - One Client│
                    │ - All State │
                    └──────┬──────┘
                           │
                    ┌──────▼──────┐
                    │ dialog_mls  │
                    ├─────────────┤
                    │ - Pure MLS  │
                    │ - No Nostr  │
                    └─────────────┘
```

### Design Principles

1. **Single Source of Truth**: `DialogLib` owns all business logic, state, and external connections
2. **Thin UI Layers**: CLI, TUI, and future web interfaces should only handle presentation and user input
3. **Clear Boundaries**: 
   - `dialog_mls`: Pure MLS cryptography, no knowledge of Nostr
   - `dialog_lib`: Combines MLS with Nostr, manages all application logic
   - UI crates: Only presentation logic

## Refactoring Plan

### Phase 1: Consolidate Client Management (Quick Fix - DONE)
- [x] Remove `client` from `CliStorage`
- [x] Update all commands to use `dialog_lib.client()`
- [x] Ensure single client instance per user session

### Phase 2: Move Business Logic to DialogLib
- [ ] Move all command implementations from `dialog_cli/src/commands/` to `DialogLib` methods
- [ ] CLI commands should just call DialogLib methods and format output
- [ ] Remove `mls_service` from `CliStorage` (use `dialog_lib.mls_service`)

### Phase 3: Simplify CliStorage
- [ ] Rename `CliStorage` to `CliContext` or similar
- [ ] Should only contain:
  - Reference to DialogLib instance
  - CLI-specific state (current command, output format preferences)
  - No business logic

### Phase 4: Standardize Error Handling
- [ ] DialogLib should have comprehensive error types
- [ ] CLI should only transform DialogLib errors to user-friendly messages
- [ ] No business logic validation in CLI layer

### Phase 5: State Management
- [ ] All application state lives in DialogLib
- [ ] Connection status, active conversations, etc. managed by DialogLib
- [ ] CLI is stateless between commands (except for DialogLib reference)

## API Design Guidelines

### DialogLib Public API

```rust
impl DialogLib {
    // Connection Management
    pub async fn connect(&mut self, relay_url: &str) -> Result<()>
    pub async fn disconnect(&mut self) -> Result<()>
    pub async fn connection_status(&self) -> ConnectionStatus
    
    // Identity Management  
    pub async fn publish_key_packages(&self, count: u32) -> Result<Vec<EventId>>
    pub async fn publish_profile(&self, profile: Profile) -> Result<EventId>
    
    // Contact Management
    pub async fn add_contact(&self, pubkey: PublicKey, petname: Option<String>) -> Result<()>
    pub async fn list_contacts(&self) -> Result<Vec<Contact>>
    
    // Group Management
    pub async fn create_group(&self, name: &str, members: Vec<PublicKey>) -> Result<GroupId>
    pub async fn list_groups(&self) -> Result<Vec<Group>>
    pub async fn accept_invite(&self, invite_id: &str) -> Result<()>
    
    // Messaging
    pub async fn send_message(&self, group_id: &GroupId, content: &str) -> Result<EventId>
    pub async fn fetch_messages(&self, group_id: &GroupId, limit: usize) -> Result<Vec<Message>>
}
```

### CLI Command Structure

```rust
// Thin wrapper that just calls DialogLib
pub async fn connect(ctx: &mut CliContext, relay_url: Option<String>) -> Result<()> {
    let url = relay_url.unwrap_or_else(|| ctx.default_relay());
    ctx.dialog_lib.connect(&url).await?;
    println!("Connected to {}", url);
    Ok(())
}
```

## Benefits of This Architecture

1. **Single Source of Truth**: No more coordination between multiple clients
2. **Reusability**: DialogLib can be used by CLI, TUI, web UI, or any other interface
3. **Testability**: Business logic in one place makes testing easier
4. **Maintainability**: Clear boundaries make it obvious where code belongs
5. **Consistency**: All operations go through the same code paths

## Migration Strategy

1. Start with the quick fix (DONE) to get tests passing
2. Gradually move command logic to DialogLib methods
3. Keep CLI commands working throughout the migration
4. Add deprecation notices for any breaking changes
5. Update documentation as we go

## Future Considerations

1. **Plugin Architecture**: DialogLib could support plugins for additional protocols
2. **Multiple Accounts**: DialogLib could manage multiple identities
3. **Offline Support**: DialogLib could handle offline queuing and sync
4. **Performance**: Single client instance makes connection pooling easier