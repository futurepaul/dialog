#!/bin/bash

# Persistent Messaging Test - Reuses existing group for faster debugging
set -e

echo "🚀 Starting persistent messaging test..."

# Set up persistent directories
ALICE_DIR="/tmp/alice_dialog_persistent"
BOB_DIR="/tmp/bob_dialog_persistent"

# Generate secret keys for Alice and Bob (consistent)
ALICE_SECRET="a1b2c3d4e5f6789012345678901234567890123456789012345678901234abcd"
BOB_SECRET="1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef"

# Set up relay (using local relay)
export DIALOG_RELAY="ws://localhost:10547"

# Check if relay is already running
if ! pgrep -f "nak serve" > /dev/null; then
    echo "🔌 Starting local nostr relay..."
    nak serve --verbose &
    NAK_PID=$!
    sleep 2
else
    echo "📡 Using existing nostr relay"
    NAK_PID=""
fi

# Cleanup function to kill relay on exit
cleanup() {
    if [ -n "$NAK_PID" ]; then
        echo "🧹 Cleaning up relay..."
        kill $NAK_PID 2>/dev/null
    fi
}
trap cleanup EXIT

# Function to check if group exists
check_group_exists() {
    local dialog_path=$1
    local secret_key=$2
    
    DIALOG_PATH=$dialog_path DIALOG_SECRET_KEY="$secret_key" cargo run --bin dialog_cli -- list-groups 2>/dev/null | grep -E '^[a-f0-9]{32}' | head -1
}

# Check if we have an existing group
echo "🔍 Checking for existing group..."
EXISTING_GROUP=$(check_group_exists "$ALICE_DIR" "$ALICE_SECRET")

if [ -n "$EXISTING_GROUP" ]; then
    echo "✅ Found existing group: $EXISTING_GROUP"
    ADD_GROUP_ID="$EXISTING_GROUP"
else
    echo "📦 No existing group found, creating new setup..."
    
    # Step 1: Alice publishes key packages
    echo "📦 Alice publishing key packages..."
    DIALOG_PATH=$ALICE_DIR DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- publish-keypackages --count 5
    
    # Step 2: Bob publishes key packages  
    echo "📦 Bob publishing key packages..."
    DIALOG_PATH=$BOB_DIR DIALOG_SECRET_KEY="$BOB_SECRET" cargo run --bin dialog_cli -- publish-keypackages --count 5
    
    # Step 3: Alice creates a group
    echo "👥 Alice creating group..."
    DIALOG_PATH=$ALICE_DIR DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- create-group \
      --name "Persistent Test Group" \
      --description "Testing messaging functionality with persistence"
    
    # Step 4: Get Bob's identity for invitation
    echo "🔍 Getting Bob's identity..."
    BOB_IDENTITY=$(DIALOG_PATH=$BOB_DIR DIALOG_SECRET_KEY="$BOB_SECRET" cargo run --bin dialog_cli -- get-pubkey | head -1)
    echo "Bob's identity: $BOB_IDENTITY"
    
    # Step 5: Get group ID from Alice
    ADD_GROUP_ID=$(DIALOG_PATH=$ALICE_DIR DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- list-groups | head -1)
    echo "Group ID: $ADD_GROUP_ID"
    
    # Step 6: Alice adds Bob to the group
    echo "➕ Alice adding Bob to group..."
    DIALOG_PATH=$ALICE_DIR DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- add-members \
      --group-id "$ADD_GROUP_ID" \
      --members "$BOB_IDENTITY"
    
    # Step 7: Bob accepts the invitation
    echo "✅ Bob accepting invitation..."
    DIALOG_PATH=$BOB_DIR DIALOG_SECRET_KEY="$BOB_SECRET" cargo run --bin dialog_cli -- accept-invite --group-id "$ADD_GROUP_ID"
fi

# Verify both can see the group
echo "📋 Verifying group membership..."
echo "Alice's groups:"
DIALOG_PATH=$ALICE_DIR DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- list-groups
echo "Bob's groups:"
DIALOG_PATH=$BOB_DIR DIALOG_SECRET_KEY="$BOB_SECRET" cargo run --bin dialog_cli -- list-groups

# Now test messaging
echo "💬 Testing messaging functionality..."

# Send a test message with timestamp
MESSAGE="Test message at $(date '+%Y-%m-%d %H:%M:%S')"
echo "📤 Alice sending: $MESSAGE"
DIALOG_PATH=$ALICE_DIR DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- send-message \
  --group-id "$ADD_GROUP_ID" \
  --message "$MESSAGE"

# Try to fetch messages
echo "📥 Bob checking for messages..."
DIALOG_PATH=$BOB_DIR DIALOG_SECRET_KEY="$BOB_SECRET" cargo run --bin dialog_cli -- fetch-messages \
  --group-id "$ADD_GROUP_ID"

echo "📥 Alice checking for messages..."
DIALOG_PATH=$ALICE_DIR DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- fetch-messages \
  --group-id "$ADD_GROUP_ID"

# Let's also query the relay directly to see if messages are stored
echo "🔍 Querying relay directly for group messages..."
echo "Group ID: $ADD_GROUP_ID"
echo "Looking for messages with h tag = $ADD_GROUP_ID"

# Use nak to query the relay for messages
if command -v nak &> /dev/null; then
    echo "📡 Fetching events from relay with h tag..."
    nak req -k 4 -k 10553 -k 445 --tag h="$ADD_GROUP_ID" "$DIALOG_RELAY" | head -20
fi

echo "✨ Persistent messaging test complete!"
echo "To run again: ./test_messaging_persistent.sh"
echo "To clean up: rm -rf $ALICE_DIR $BOB_DIR"