# CLI Integration Plan for dialog_mls

## Overview

Port the dialog_cli to use the new dialog_mls stateless architecture with LMDB persistence. This will provide a clean testing ground for the new APIs and demonstrate persistent state across CLI runs.

## Key Benefits

- **Persistent State**: LMDB storage maintains group state, messages, and metadata across CLI sessions
- **Per-User Storage**: Each pubkey gets its own storage directory for multi-user testing
- **Clean API**: Use the new ergonomic MlsService instead of legacy storage traits
- **Easy Testing**: CLI commands provide direct access to all MLS operations

## Storage Architecture

### Directory Structure
```
~/.dialog/
├── <pubkey1_hex>/
│   ├── events.lmdb/      # Main event store
│   ├── groups.lmdb/      # MLS group state
│   └── metadata.json     # User preferences
├── <pubkey2_hex>/
│   ├── events.lmdb/
│   ├── groups.lmdb/
│   └── metadata.json
└── config.json           # Global config
```

### Implementation Details
- Use `home` crate to get user directory: `~/.dialog/<pubkey_hex>/`
- Each CLI instance creates storage based on the provided keys
- LMDB automatically handles concurrent access and persistence

## Phase 1: Core Infrastructure Updates

### 1.1 Update Dependencies
**File**: `dialog_cli/Cargo.toml`
- Remove old `dialog_lib` storage-trait dependencies
- Add `home` crate for user directory management
- Ensure `dialog_mls` and new `dialog_lib` are properly referenced

### 1.2 Create Storage Manager
**File**: `dialog_cli/src/storage.rs`
```rust
use std::path::{Path, PathBuf};
use home::home_dir;
use nostr::PublicKey;
use dialog_lib::{UnifiedEventStore, MlsService};

pub struct CliStorage {
    pub store: Arc<UnifiedEventStore>,
    pub mls_service: Arc<MlsService>,
    storage_path: PathBuf,
}

impl CliStorage {
    pub fn new(keys: &Keys) -> Result<Self> {
        let storage_path = get_user_storage_path(&keys.public_key())?;
        // Create UnifiedEventStore with user-specific path
        // Create MlsService wrapping the store
    }
}

fn get_user_storage_path(pubkey: &PublicKey) -> Result<PathBuf> {
    let home = home_dir().ok_or("Could not find home directory")?;
    let pubkey_hex = pubkey.to_hex();
    Ok(home.join(".dialog").join(pubkey_hex))
}
```

### 1.3 Update Main CLI Structure
**File**: `dialog_cli/src/main.rs`
- Remove old DialogLib initialization
- Create CliStorage and pass to commands
- Update command dispatch to use new MlsService APIs

## Phase 2: Command Updates

### 2.1 Key Management Commands
**Files**: Update existing key commands
- `generate-key`: Generate and optionally save keys
- `import-key`: Import existing keys and initialize storage
- `export-key`: Export keys for backup
- `list-keys`: Show available key storage directories

### 2.2 Group Management Commands
**Files**: Rewrite group commands using MlsService

#### `create-group` Command
```rust
async fn create_group(
    storage: &CliStorage,
    name: String,
    description: String,
    relays: Vec<String>,
) -> Result<()> {
    let config = NostrGroupConfigData {
        name: name.clone(),
        description,
        admins: vec![storage.mls_service.keys.public_key()],
        relays,
        image_url: None,
        image_key: None,
    };
    
    let result = storage.mls_service.create_group(config).await?;
    println!("Created group '{}' with ID: {}", name, hex::encode(&result.group_state.group_id));
    
    // Group state is automatically persisted by MlsService
    Ok(())
}
```

#### `list-groups` Command
```rust
async fn list_groups(storage: &CliStorage) -> Result<()> {
    let groups = storage.mls_service.list_groups().await?;
    
    for group_id in groups {
        let metadata = storage.mls_service.get_group_metadata(&group_id).await?;
        let members = storage.mls_service.get_group_members(&group_id).await?;
        
        println!("Group: {} ({})", metadata.name(), hex::encode(&group_id));
        println!("  Description: {}", metadata.description());
        println!("  Members: {}", members.len());
        for (pubkey, _) in members {
            println!("    - {}", pubkey.to_bech32().unwrap_or_else(|_| pubkey.to_hex()));
        }
        println!();
    }
    Ok(())
}
```

#### `join-group` Command
```rust
async fn join_group(
    storage: &CliStorage,
    welcome_hex: String,
) -> Result<()> {
    let welcome_bytes = hex::decode(welcome_hex)?;
    let result = storage.mls_service.process_welcome(&welcome_bytes).await?;
    
    println!("Joined group: {}", result.group_metadata.name());
    println!("Group ID: {}", hex::encode(&result.group_state.group_id));
    
    Ok(())
}
```

#### `add-member` Command
```rust
async fn add_member(
    storage: &CliStorage,
    group_id_hex: String,
    member_pubkey: String,
    key_package_hex: String,
) -> Result<()> {
    let group_id = hex::decode(group_id_hex)?;
    let pubkey = PublicKey::from_hex(member_pubkey)?;
    let key_package = hex::decode(key_package_hex)?;
    
    let result = storage.mls_service.add_members(
        &group_id,
        vec![(pubkey, key_package)]
    ).await?;
    
    println!("Added member to group");
    println!("Welcome messages generated: {}", result.welcome_messages.len());
    
    // Print welcome messages for manual distribution
    for (recipient, welcome) in result.welcome_messages {
        println!("Welcome for {}: {}", recipient.to_hex(), hex::encode(welcome));
    }
    
    Ok(())
}
```

### 2.3 Messaging Commands

#### `send-message` Command
```rust
async fn send_message(
    storage: &CliStorage,
    group_id_hex: String,
    message: String,
) -> Result<()> {
    let group_id = hex::decode(group_id_hex)?;
    let event_id = storage.mls_service.send_message(&group_id, &message).await?;
    
    println!("Message sent successfully");
    println!("Event ID: {}", event_id);
    
    Ok(())
}
```

#### `list-messages` Command
```rust
async fn list_messages(
    storage: &CliStorage,
    group_id_hex: String,
    limit: Option<usize>,
) -> Result<()> {
    let group_id = hex::decode(group_id_hex)?;
    
    // Query events for this group from UnifiedEventStore
    let filter = Filter::new()
        .kinds([Kind::PrivateDirectMessage])
        .custom_tag(SingleLetterTag::lowercase(Alphabet::H), hex::encode(&group_id))
        .limit(limit.unwrap_or(20));
    
    let events = storage.store.query_events(filter).await?;
    
    for event in events.iter().rev() { // Show newest first
        // Try to decrypt the message
        let content = match decode_event_content(&event.content) {
            Ok(ciphertext) => {
                match storage.mls_service.decrypt_message(&group_id, &ciphertext).await {
                    Ok(result) => String::from_utf8_lossy(&result.plaintext).to_string(),
                    Err(_) => "[Failed to decrypt]".to_string(),
                }
            }
            Err(_) => "[Invalid content]".to_string(),
        };
        
        println!("{}: {} - {}", 
            event.created_at, 
            event.pubkey.to_bech32().unwrap_or_else(|_| event.pubkey.to_hex()),
            content
        );
    }
    
    Ok(())
}
```

### 2.4 Key Package Commands

#### `generate-key-package` Command
```rust
async fn generate_key_package(storage: &CliStorage) -> Result<()> {
    let result = storage.mls_service.generate_key_package().await?;
    println!("Generated key package:");
    println!("{}", hex::encode(&result.serialized_key_package));
    Ok(())
}
```

#### `publish-key-packages` Command
```rust
async fn publish_key_packages(
    storage: &CliStorage,
    client: &Client,
    count: usize,
) -> Result<()> {
    for _ in 0..count {
        let result = storage.mls_service.generate_key_package().await?;
        
        // Create and publish Nostr event
        let event = EventBuilder::new(Kind::MlsKeyPackage, hex::encode(&result.serialized_key_package))
            .sign_with_keys(&storage.mls_service.keys)?;
            
        client.send_event(event).await?;
    }
    
    println!("Published {} key packages", count);
    Ok(())
}
```

## Phase 3: Advanced Features

### 3.1 Multi-User Testing Support
```bash
# Different CLI instances with different keys
dialog-cli --key-file alice.nsec create-group "Alice's Group"
dialog-cli --key-file bob.nsec generate-key-package
dialog-cli --key-file alice.nsec add-member <group_id> <bob_pubkey> <bob_key_package>
dialog-cli --key-file bob.nsec join-group <welcome_message>
```

### 3.2 State Inspection Commands
```rust
// Debug and inspection commands
async fn inspect_group(storage: &CliStorage, group_id_hex: String) -> Result<()> {
    let group_id = hex::decode(group_id_hex)?;
    let state = storage.store.get_mls_group_state(&group_id).await?;
    
    println!("Group State:");
    println!("  ID: {}", hex::encode(&state.group_id));
    println!("  Epoch: {}", state.epoch);
    println!("  Serialized size: {} bytes", state.serialized_group.len());
    println!("  Exporter secrets: {}", state.exporter_secrets.len());
    
    Ok(())
}

async fn inspect_storage(storage: &CliStorage) -> Result<()> {
    println!("Storage path: {:?}", storage.storage_path);
    
    let groups = storage.mls_service.list_groups().await?;
    println!("Total groups: {}", groups.len());
    
    // Show storage stats
    Ok(())
}
```

### 3.3 Import/Export Features
```rust
async fn export_group(
    storage: &CliStorage,
    group_id_hex: String,
    output_file: PathBuf,
) -> Result<()> {
    // Export group state and message history
    // Useful for backup and migration
}

async fn import_welcome_batch(
    storage: &CliStorage,
    welcome_file: PathBuf,
) -> Result<()> {
    // Import multiple welcome messages from file
    // Useful for joining multiple groups at once
}
```

## Phase 4: Testing Strategy

### 4.1 Unit Tests
**File**: `dialog_cli/src/commands/tests.rs`
- Test each command with temporary storage
- Use `UnifiedEventStore::new_temp()` for isolated tests
- Verify persistence across command invocations

### 4.2 Integration Tests
**File**: `dialog_cli/tests/integration.rs`
- Multi-user scenarios with separate storage directories
- Group creation, member addition, messaging workflows
- Key package generation and welcome message processing

### 4.3 Manual Testing Scenarios
```bash
# Scenario 1: Single user group management
./dialog-cli generate-key --save alice.nsec
./dialog-cli create-group "Test Group" --description "Testing CLI"
./dialog-cli list-groups
./dialog-cli generate-key-package

# Scenario 2: Multi-user messaging
./dialog-cli --key alice.nsec create-group "Chat"
./dialog-cli --key bob.nsec generate-key-package > bob.kp
./dialog-cli --key alice.nsec add-member <group_id> <bob_pubkey> $(cat bob.kp)
./dialog-cli --key bob.nsec join-group <welcome_message>
./dialog-cli --key alice.nsec send-message <group_id> "Hello Bob!"
./dialog-cli --key bob.nsec list-messages <group_id>

# Scenario 3: Persistence testing
./dialog-cli --key alice.nsec list-groups  # Should show groups from previous runs
./dialog-cli --key alice.nsec inspect-storage  # Show storage stats
```

## Phase 5: Polish and Documentation

### 5.1 Command-Line Interface
- Consistent argument parsing with `clap`
- Helpful error messages with suggestions
- Progress indicators for long operations
- JSON output option for scripting

### 5.2 Error Handling
- User-friendly error messages
- Recovery suggestions (e.g., "run generate-key-package first")
- Proper exit codes for scripting

### 5.3 Documentation
- Update README with new command examples
- Add usage examples for common workflows
- Document storage location and backup procedures

## Implementation Notes

### Storage Path Generation
- Use `pubkey.to_hex()` for directory names (64 chars, filesystem-safe)
- Create directories with proper permissions (0700)
- Handle migration from old storage locations gracefully

### LMDB Configuration
- Set appropriate map size for expected usage (start with 1GB)
- Use separate databases for different data types
- Enable sync for durability vs performance trade-offs

### Error Recovery
- Handle corrupted storage gracefully
- Provide storage repair/rebuild options
- Clear error messages for common issues (permissions, disk space)

### Performance Considerations
- Lazy-load group state only when needed
- Cache frequently accessed data
- Batch operations where possible

This plan provides a comprehensive path to port the CLI to the new dialog_mls architecture while maintaining the ergonomic benefits of persistent storage and multi-user testing capabilities.