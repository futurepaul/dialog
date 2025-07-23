#!/bin/bash

# Messaging Speedrun Test - Gets to messaging functionality quickly
set -e

echo "🚀 Starting messaging speedrun test..."

# Clean up any existing state
echo "🧹 Cleaning up existing state..."
rm -rf /tmp/alice_dialog /tmp/bob_dialog

# Generate secret keys for Alice and Bob
echo "🔑 Generating secret keys..."
ALICE_SECRET="a1b2c3d4e5f6789012345678901234567890123456789012345678901234abcd"
BOB_SECRET="1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef"

# Set up relay (using local relay)
export DIALOG_RELAY="ws://localhost:10547"

# Start local nostr relay in background
echo "🔌 Starting local nostr relay..."
nak serve --verbose &
NAK_PID=$!
sleep 2  # Give relay time to start

# Cleanup function to kill relay on exit
cleanup() {
    echo "🧹 Cleaning up relay..."
    kill $NAK_PID 2>/dev/null
}
trap cleanup EXIT

# Step 1: Alice publishes key packages
echo "📦 Alice publishing key packages..."
DIALOG_PATH=/tmp/alice_dialog DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- publish-keypackages --count 5

# Step 2: Bob publishes key packages  
echo "📦 Bob publishing key packages..."
DIALOG_PATH=/tmp/bob_dialog DIALOG_SECRET_KEY="$BOB_SECRET" cargo run --bin dialog_cli -- publish-keypackages --count 5

# Step 3: Alice creates a group
echo "👥 Alice creating group..."
DIALOG_PATH=/tmp/alice_dialog DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- create-group \
  --name "Messaging Test Group" \
  --description "Testing messaging functionality"

# Step 4: Get Bob's identity for invitation
echo "🔍 Getting Bob's identity..."
BOB_IDENTITY=$(DIALOG_PATH=/tmp/bob_dialog DIALOG_SECRET_KEY="$BOB_SECRET" cargo run --bin dialog_cli -- get-pubkey | head -1)
echo "Bob's identity: $BOB_IDENTITY"

# Step 5: Get group ID from Alice (for add-members)
echo "🔍 Getting group ID for member addition..."
ADD_GROUP_ID=$(DIALOG_PATH=/tmp/alice_dialog DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- list-groups | head -1)
echo "Add Group ID: $ADD_GROUP_ID"

# Step 6: Alice adds Bob to the group
echo "➕ Alice adding Bob to group..."
DIALOG_PATH=/tmp/alice_dialog DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- add-members \
  --group-id "$ADD_GROUP_ID" \
  --members "$BOB_IDENTITY"

# Step 7: Bob checks for invites (this shows the group ID)
echo "📨 Bob checking for invites..."
DIALOG_PATH=/tmp/bob_dialog DIALOG_SECRET_KEY="$BOB_SECRET" cargo run --bin dialog_cli -- list-invites

# Step 8: Bob accepts the invitation using the group ID from add-members
echo "✅ Bob accepting invitation..."
DIALOG_PATH=/tmp/bob_dialog DIALOG_SECRET_KEY="$BOB_SECRET" cargo run --bin dialog_cli -- accept-invite --group-id "$ADD_GROUP_ID"

# Step 9: Verify both can see the group
echo "📋 Alice's groups:"
DIALOG_PATH=/tmp/alice_dialog DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- list-groups

echo "📋 Bob's groups:"
DIALOG_PATH=/tmp/bob_dialog DIALOG_SECRET_KEY="$BOB_SECRET" cargo run --bin dialog_cli -- list-groups

# Step 10: NOW TEST MESSAGING!
echo "💬 Testing messaging functionality..."

echo "📤 Alice sending message..."
DIALOG_PATH=/tmp/alice_dialog DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- send-message \
  --group-id "$ADD_GROUP_ID" \
  --message "Hello Bob! This is a test message from Alice."

echo "📥 Bob checking for messages..."
DIALOG_PATH=/tmp/bob_dialog DIALOG_SECRET_KEY="$BOB_SECRET" cargo run --bin dialog_cli -- fetch-messages \
  --group-id "$ADD_GROUP_ID"

echo "📤 Bob replying..."
DIALOG_PATH=/tmp/bob_dialog DIALOG_SECRET_KEY="$BOB_SECRET" cargo run --bin dialog_cli -- send-message \
  --group-id "$ADD_GROUP_ID" \
  --message "Hi Alice! Got your message. Bob here!"

echo "📥 Alice checking for Bob's reply..."
DIALOG_PATH=/tmp/alice_dialog DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- fetch-messages \
  --group-id "$ADD_GROUP_ID"

echo "✨ Messaging speedrun test complete!"