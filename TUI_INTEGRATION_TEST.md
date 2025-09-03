# 🧪 TUI Integration Test - Human Script

## Overview

This script tests whether the TUI can successfully interact with groups and messages created by the CLI, proving that our storage path and MLS data fixes are working correctly.

## 🧪 TUI Integration Test - Human Script

### Step 1: Clean Slate
```bash
# Clean up any existing test data
rm -rf /tmp/dialog_test_human
mkdir -p /tmp/dialog_test_human
cd /path/to/your/denoise/project
```

### Step 2: Start Relay (Terminal 1)
```bash
# Terminal 1 - Keep this running
nak serve --verbose
# Leave this terminal open and running
```

### Step 3: Alice Creates Group (Terminal 2)
```bash
# Terminal 2 - Alice operations
export DIALOG_PATH=/tmp/dialog_test_human
export DIALOG_SECRET_KEY="a1b2c3d4e5f6789012345678901234567890123456789012345678901234abcd"
export DIALOG_RELAY="ws://localhost:10547"

# 1. Alice publishes key packages
echo "🟢 Alice: Publishing key packages..."
cargo run --bin dialog_cli -- publish-keypackages --count 5

# 2. Alice creates a group  
echo "🟢 Alice: Creating group..."
cargo run --bin dialog_cli -- create-group --name "Human Test Group" --description "Testing TUI integration"

# 3. Alice lists her groups to see the group ID
echo "🟢 Alice: My groups:"
cargo run --bin dialog_cli -- list-groups
```

**📋 Copy the group ID from Alice's output for next steps**

### Step 4: Bob Setup (Terminal 3)
```bash
# Terminal 3 - Bob operations
export DIALOG_PATH=/tmp/dialog_test_human  # SAME path as Alice
export DIALOG_SECRET_KEY="1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef"
export DIALOG_RELAY="ws://localhost:10547"

# 1. Bob publishes key packages
echo "🔵 Bob: Publishing key packages..."
cargo run --bin dialog_cli -- publish-keypackages --count 5

# 2. Bob gets his identity 
echo "🔵 Bob: My identity:"
BOB_PUBKEY=$(cargo run --bin dialog_cli -- get-pubkey | head -1)
echo "Bob's pubkey: $BOB_PUBKEY"
```

### Step 5: Alice Invites Bob (Terminal 2)
```bash
# Back to Terminal 2 (Alice)
# Replace <GROUP_ID> and <BOB_PUBKEY> with actual values from previous steps

echo "🟢 Alice: Adding Bob to group..."
cargo run --bin dialog_cli -- add-members --group-id <GROUP_ID> --members <BOB_PUBKEY>
```

### Step 6: Bob Accepts (Terminal 3)  
```bash
# Back to Terminal 3 (Bob)
# Replace <GROUP_ID> with the actual group ID

echo "🔵 Bob: Checking invites..."
cargo run --bin dialog_cli -- list-invites

echo "🔵 Bob: Accepting invite..."
cargo run --bin dialog_cli -- accept-invite --group-id <GROUP_ID>

echo "🔵 Bob: My groups after accepting:"
cargo run --bin dialog_cli -- list-groups
```

### Step 7: Test Messaging (Both Terminals)
```bash
# Terminal 2 (Alice)
echo "🟢 Alice: Sending message..."
cargo run --bin dialog_cli -- send-message --group-id <GROUP_ID> --message "Hello Bob! Can you see this in TUI?"

# Terminal 3 (Bob)  
echo "🔵 Bob: Fetching messages..."
cargo run --bin dialog_cli -- fetch-messages --group-id <GROUP_ID>

echo "🔵 Bob: Replying..."
cargo run --bin dialog_cli -- send-message --group-id <GROUP_ID> --message "Hi Alice! Testing TUI integration!"

# Terminal 2 (Alice)
echo "🟢 Alice: Checking for Bob's reply..."
cargo run --bin dialog_cli -- fetch-messages --group-id <GROUP_ID>
```

## 🎨 Step 8: Test TUI (Terminal 4)

Now the moment of truth! Run the TUI as Bob:

```bash
# Terminal 4 - TUI test
export DIALOG_PATH=/tmp/dialog_test_human  # SAME path!
export DIALOG_SECRET_KEY="1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef"
export DIALOG_RELAY="ws://localhost:10547"

echo "🎨 Starting TUI as Bob..."
cargo run --bin dialog_tui -- --key bob
```

## 🔍 What to Test in TUI

1. **Groups Visible**: Do you see "Human Test Group" in the conversations list?
2. **Open Group**: Can you switch to/open the group?
3. **Messages Visible**: Do you see Alice's messages?
4. **Send Message**: Can you send a message to Alice?

## 🧪 Expected Results

✅ **SUCCESS**: TUI shows the group and messages from CLI  
✅ **SUCCESS**: You can send messages from TUI that Alice sees in CLI  
❌ **FAILURE**: "No conversations yet" or "group not found" errors

## 🐛 If Something Breaks

**Debug Commands:**
```bash
# Check storage location
ls -la /tmp/dialog_test_human/

# Check if both CLI and TUI created files in same location  
echo "Files created during test:"
find /tmp/dialog_test_human -type f -exec ls -la {} \;

# Test TUI with debug info
DIALOG_TUI_DEBUG=1 cargo run --bin dialog_tui -- --key bob
```

**Tell me:**
1. Which step failed?
2. What error messages did you see?
3. What files were created in `/tmp/dialog_test_human/`?

## 🎯 What This Tests

This script validates our major architectural fixes:

- **Storage Path Fix**: Both CLI and TUI use `/tmp/dialog_test_human` via `DIALOG_PATH`
- **Real MLS Data**: TUI loads conversations from actual MLS groups, not fake data
- **Direct MLS Access**: TUI can read real group metadata and state
- **Cross-Compatibility**: Groups created in CLI are visible and usable in TUI

If this works, it proves the fundamental TUI architecture is now correct! 🚀