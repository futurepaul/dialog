# Dialog CLI Guide

This guide walks you through all the features of the Dialog CLI for secure group messaging using MLS (Message Layer Security) protocol over Nostr.

## Table of Contents

1. [Prerequisites](#prerequisites)
2. [Installation](#installation)
3. [Basic Setup](#basic-setup)
4. [Key Management](#key-management)
5. [Group Management](#group-management)
6. [Messaging](#messaging)
7. [Advanced Features](#advanced-features)
8. [Storage Backends](#storage-backends)
9. [Troubleshooting](#troubleshooting)

## Prerequisites

- Rust installed (for building from source)
- A running Nostr relay (we'll show you how to set up a local one)

## Installation

```bash
# Clone the repository
git clone <repository-url>
cd denoise

# Build the CLI
cargo build --release --bin dialog_cli

# Optional: Install to your PATH
cargo install --path dialog_cli
```

## Basic Setup

### 1. Start a Local Nostr Relay

```bash
# Install nak (Nostr Army Knife) if you haven't already
# Then start a local relay:
nak serve --verbose
```

This starts a relay at `ws://localhost:10547`

### 2. Set Environment Variables

Create a .env file in the folder you're running the CLI from.

```bash
# Set your relay URL (required)
DIALOG_RELAY="ws://localhost:10547"

# Set your secret key (32-byte hex string)
# Generate one with: dialog_cli generate-keys
DIALOG_SECRET_KEY="abc123..."

# Storage is automatically created at ~/.dialog/<your-public-key>/
# No need to set a path - it's handled automatically
```

### 3. Get Your Public Key

```bash
dialog_cli get-pubkey
# Output: abf6b8c3a9539fa03dd29110e9caa5de0a5a91ea82b9cbb11c6000d102f47417
```

## Key Management

### Publish Key Packages

Before you can be invited to groups, you need to publish key packages:

```bash
# Publish 5 key packages (recommended)
dialog_cli publish-keypackages --count 5

# Or just use the default (3 packages)
dialog_cli publish-keypackages
```

Key packages are pre-authenticated bundles that allow others to add you to groups.

## Group Management

### Create a Group

```bash
# Basic group creation
dialog_cli create-group --name "My Awesome Group"

# With description
dialog_cli create-group --name "Dev Team" --description "Internal dev discussions"

# Full example with all options
dialog_cli create-group \
  --name "Project Alpha" \
  --description "Secret project discussions" \
  --admin "npub1..." \
  --admin "npub2..." \
  --relay "wss://relay.example.com" \
  --relay "wss://another.relay.com"
```

The command outputs the group ID (hex string) that you'll need for other operations.

### List Your Groups

```bash
dialog_cli list-groups
# Output: List of group IDs (one per line)

# To see more details about each group:
dialog_cli list-groups | while read group_id; do
  echo "Group: $group_id"
  dialog_cli get-group-info --group-id "$group_id"
  echo "---"
done
```

### Get Group Information

```bash
dialog_cli get-group-info --group-id "f169e514e6baea3b4261a1774bbedf41"
```

This shows:
- Group name and description
- Member count and list
- Admins
- Associated relays

### Add Members to a Group

First, the new member needs to have published key packages. Then:

```bash
# Add a single member
dialog_cli add-members \
  --group-id "f169e514e6baea3b4261a1774bbedf41" \
  --members "bb50e2d89a4ed70663d080659fe0ad4b9bc3e06c17a227433966cb59ceee020d"

# Add multiple members
dialog_cli add-members \
  --group-id "f169e514e6baea3b4261a1774bbedf41" \
  --members "pubkey1" \
  --members "pubkey2" \
  --members "pubkey3"
```

### Accept Group Invitations

```bash
# List pending invitations
dialog_cli list-invites

# Accept an invitation
dialog_cli accept-invite --group-id "f169e514e6baea3b4261a1774bbedf41"

# Reject an invitation
dialog_cli reject-invite --group-id "f169e514e6baea3b4261a1774bbedf41"
```

## Messaging

### Send a Message

```bash
dialog_cli send-message \
  --group-id "f169e514e6baea3b4261a1774bbedf41" \
  --message "Hello everyone! 👋"
```

### Fetch Messages

```bash
# Fetch recent messages
dialog_cli fetch-messages --group-id "f169e514e6baea3b4261a1774bbedf41"

# Fetch with a limit
dialog_cli fetch-messages \
  --group-id "f169e514e6baea3b4261a1774bbedf41" \
  --limit 50
```

### Real-time Messaging Script

Here's a simple script for interactive messaging:

```bash
#!/bin/bash
GROUP_ID="your-group-id-here"

# Function to display messages
show_messages() {
  dialog_cli fetch-messages --group-id "$GROUP_ID" --limit 10
}

# Initial display
clear
echo "=== Group Chat: $GROUP_ID ==="
show_messages

# Message loop
while true; do
  echo -n "> "
  read message
  
  if [ "$message" = "/quit" ]; then
    break
  elif [ "$message" = "/refresh" ]; then
    clear
    echo "=== Group Chat: $GROUP_ID ==="
    show_messages
  elif [ ! -z "$message" ]; then
    dialog_cli send-message --group-id "$GROUP_ID" --message "$message"
    sleep 1
    clear
    echo "=== Group Chat: $GROUP_ID ==="
    show_messages
  fi
done
```

## Advanced Features

### Using SQLite Backend

By default, Dialog uses an in-memory storage backend. For persistence across restarts, use SQLite:

```bash
# All commands support the --sqlite flag
dialog_cli --sqlite publish-keypackages
dialog_cli --sqlite create-group --name "Persistent Group"
dialog_cli --sqlite list-groups
dialog_cli --sqlite send-message --group-id "..." --message "..."
```

### Debug Mode

Enable debug output for troubleshooting:

```bash
dialog_cli --debug <any-command>
```

### Multiple Identities

You can manage multiple identities by using different secret keys and storage paths:

```bash
# Alice's setup
export DIALOG_SECRET_KEY="alice-secret-key-here"
dialog_cli get-pubkey  # Alice's pubkey
# Storage will be at ~/.dialog/<alice-pubkey-hex>/

# Bob's setup (in another terminal)
export DIALOG_SECRET_KEY="bob-secret-key-here"
dialog_cli get-pubkey  # Bob's pubkey
# Storage will be at ~/.dialog/<bob-pubkey-hex>/
```

## Complete Example Workflow

Here's a complete example of Alice creating a group and Bob joining:

```bash
# Terminal 1: Start relay
nak serve --verbose

# Terminal 2: Alice's setup
export DIALOG_RELAY="ws://localhost:10547"
export DIALOG_SECRET_KEY="aaaa5678901234567890123456789012345678901234567890123456789aaaa"

# Alice publishes key packages
dialog_cli publish-keypackages --count 5

# Alice creates a group
GROUP_ID=$(dialog_cli create-group --name "Test Group" | grep "Created group:" | awk '{print $3}')
echo "Group ID: $GROUP_ID"

# Terminal 3: Bob's setup
export DIALOG_RELAY="ws://localhost:10547"
export DIALOG_SECRET_KEY="bbbb5678901234567890123456789012345678901234567890123456789bbbb"

# Bob publishes key packages
dialog_cli publish-keypackages --count 5

# Get Bob's public key
BOB_PUBKEY=$(dialog_cli get-pubkey)

# Back to Terminal 2: Alice adds Bob
dialog_cli add-members --group-id "$GROUP_ID" --members "$BOB_PUBKEY"

# Terminal 3: Bob checks and accepts invitation
dialog_cli list-invites
dialog_cli accept-invite --group-id "$GROUP_ID"

# Now both can send messages
# Alice sends
dialog_cli send-message --group-id "$GROUP_ID" --message "Hey Bob!"

# Bob receives and replies
dialog_cli fetch-messages --group-id "$GROUP_ID"
dialog_cli send-message --group-id "$GROUP_ID" --message "Hi Alice!"
```

## Storage Backends

### Memory Backend (Default)
- Fast and lightweight
- Data lost on restart
- Good for testing and temporary conversations

### SQLite Backend
- Persistent storage
- Survives restarts
- Slightly slower but more reliable
- Enable with `--sqlite` flag

## Troubleshooting

### Common Issues

1. **"No relay URL available"**
   - Set `DIALOG_RELAY` environment variable
   - Example: `export DIALOG_RELAY="ws://localhost:10547"`

2. **"InvalidSecretKey"**
   - Ensure your secret key is exactly 64 hex characters
   - Use lowercase letters for hex values

3. **"NoMatchingKeyPackage"**
   - The recipient needs to publish key packages first
   - Run: `dialog_cli publish-keypackages`

4. **Messages not appearing**
   - Check relay connection
   - Ensure both parties are in the same group
   - Try fetching with a higher limit

### Debug Commands

```bash
# Check relay connectivity
dialog_cli --debug get-pubkey

# Verify group membership
dialog_cli get-group-info --group-id "..."

# Test with SQLite for persistence
dialog_cli --sqlite list-groups
```

## Tips and Best Practices

1. **Always publish key packages** before others can add you to groups
2. **Save your group IDs** - you'll need them for all group operations
3. **Use SQLite backend** for important/persistent conversations
4. **Regular key package refresh** - republish periodically for security
5. **Backup your ~/.dialog/<pubkey>/** directory if using SQLite for important data

## Command Reference

```bash
# Key Management
dialog_cli get-pubkey
dialog_cli publish-keypackages [--count N]

# Group Management  
dialog_cli create-group --name NAME [--description DESC] [--admin PUBKEY]...
dialog_cli list-groups
dialog_cli get-group-info --group-id ID
dialog_cli add-members --group-id ID --members PUBKEY...
dialog_cli list-invites
dialog_cli accept-invite --group-id ID
dialog_cli reject-invite --group-id ID

# Messaging
dialog_cli send-message --group-id ID --message TEXT
dialog_cli fetch-messages --group-id ID [--limit N]

# Global Options
--sqlite              Use SQLite storage backend
--debug               Enable debug output
--secret-key KEY      Override secret key (instead of env var)
```

That's it! You now know how to use all the features of Dialog CLI for secure group messaging.