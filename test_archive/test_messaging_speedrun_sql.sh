#!/bin/bash

# Messaging Speedrun Test with SQLite Backend
set -e

echo "🚀 Starting messaging speedrun test with SQLite backend..."

# Clean up any existing state
echo "🧹 Cleaning up existing state..."
rm -rf /tmp/alice_dialog_sql /tmp/bob_dialog_sql

# Set up relay (using local relay) - MUST be before other commands
export DIALOG_RELAY="ws://localhost:10547"

# Generate secret keys for Alice and Bob
echo "🔑 Generating secret keys..."
ALICE_SECRET="a1b2c3d4e5f6789012345678901234567890123456789012345678901234abcd"
BOB_SECRET="1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef"

# Start local nostr relay in background
echo "🔌 Starting local nostr relay..."
nak serve --verbose &
NAK_PID=$!
sleep 2  # Give relay time to start

# Cleanup function to kill relay on exit
cleanup() {
    echo "🧹 Cleaning up relay..."
    kill $NAK_PID 2>/dev/null || true
}
trap cleanup EXIT

# Step 1: Alice publishes key packages (with SQLite)
echo "📦 Alice publishing key packages (SQLite)..."
DIALOG_PATH=/tmp/alice_dialog_sql DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- --sqlite publish-keypackages --count 5

# Step 2: Bob publishes key packages (with SQLite) 
echo "📦 Bob publishing key packages (SQLite)..."
DIALOG_PATH=/tmp/bob_dialog_sql DIALOG_SECRET_KEY="$BOB_SECRET" cargo run --bin dialog_cli -- --sqlite publish-keypackages --count 5

# Step 3: Alice creates a group (with SQLite)
echo "👥 Alice creating group (SQLite)..."
GROUP_OUTPUT=$(DIALOG_PATH=/tmp/alice_dialog_sql DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- --sqlite create-group \
  --name "SQLite Messaging Test Group" \
  --description "Testing messaging functionality with SQLite backend" 2>&1)
echo "$GROUP_OUTPUT"
GROUP_ID=$(echo "$GROUP_OUTPUT" | grep "Created group:" | awk '{print $3}')
echo "Created Group ID: $GROUP_ID"

# Step 4: Get Bob's identity for invitation
echo "🔍 Getting Bob's identity..."
BOB_IDENTITY=$(DIALOG_PATH=/tmp/bob_dialog_sql DIALOG_SECRET_KEY="$BOB_SECRET" cargo run --bin dialog_cli -- --sqlite get-pubkey | head -1)
echo "Bob's identity: $BOB_IDENTITY"

# Step 5: Alice adds Bob to the newly created group
echo "➕ Alice adding Bob to group (SQLite)..."
DIALOG_PATH=/tmp/alice_dialog_sql DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- --sqlite add-members \
  --group-id "$GROUP_ID" \
  --members "$BOB_IDENTITY"

# Step 6: Bob checks for invites (this shows the group ID)
echo "📨 Bob checking for invites (SQLite)..."
DIALOG_PATH=/tmp/bob_dialog_sql DIALOG_SECRET_KEY="$BOB_SECRET" cargo run --bin dialog_cli -- --sqlite list-invites

# Step 7: Bob accepts the invitation using the correct group ID
echo "✅ Bob accepting invitation (SQLite)..."
DIALOG_PATH=/tmp/bob_dialog_sql DIALOG_SECRET_KEY="$BOB_SECRET" cargo run --bin dialog_cli -- --sqlite accept-invite --group-id "$GROUP_ID"

# Step 8: Verify both can see the group
echo "📋 Alice's groups (SQLite):"
DIALOG_PATH=/tmp/alice_dialog_sql DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- --sqlite list-groups

echo "📋 Bob's groups (SQLite):"
DIALOG_PATH=/tmp/bob_dialog_sql DIALOG_SECRET_KEY="$BOB_SECRET" cargo run --bin dialog_cli -- --sqlite list-groups

# Step 9: Test messaging!
echo "💬 Testing messaging functionality with SQLite..."

echo "📤 Alice sending message (SQLite)..."
DIALOG_PATH=/tmp/alice_dialog_sql DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- --sqlite send-message \
  --group-id "$GROUP_ID" \
  --message "Hello Bob! This is a test message from Alice using SQLite backend."

# Wait a bit for message propagation
sleep 2

echo "📥 Bob checking for messages (SQLite)..."
BOB_MESSAGES=$(DIALOG_PATH=/tmp/bob_dialog_sql DIALOG_SECRET_KEY="$BOB_SECRET" cargo run --bin dialog_cli -- --sqlite fetch-messages \
  --group-id "$GROUP_ID" 2>&1)
echo "$BOB_MESSAGES"

# Check if Bob received Alice's message
if echo "$BOB_MESSAGES" | grep -q "Hello Bob! This is a test message from Alice using SQLite backend"; then
    echo "✅ SUCCESS: Bob received Alice's message!"
else
    echo "❌ FAILED: Bob did not receive Alice's message"
    echo "Full output:"
    echo "$BOB_MESSAGES"
fi

echo "📤 Bob replying (SQLite)..."
DIALOG_PATH=/tmp/bob_dialog_sql DIALOG_SECRET_KEY="$BOB_SECRET" cargo run --bin dialog_cli -- --sqlite send-message \
  --group-id "$GROUP_ID" \
  --message "Hi Alice! Got your message. SQLite backend working great!"

# Wait a bit for message propagation
sleep 2

echo "📥 Alice checking for Bob's reply (SQLite)..."
ALICE_MESSAGES=$(DIALOG_PATH=/tmp/alice_dialog_sql DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- --sqlite fetch-messages \
  --group-id "$GROUP_ID" 2>&1)
echo "$ALICE_MESSAGES"

# Check if Alice received Bob's reply
if echo "$ALICE_MESSAGES" | grep -q "Hi Alice! Got your message. SQLite backend working great"; then
    echo "✅ SUCCESS: Alice received Bob's reply!"
else
    echo "❌ FAILED: Alice did not receive Bob's reply"
fi

# Final status
echo ""
echo "📊 SQLite Backend Test Summary:"
echo "--------------------------------"
if echo "$BOB_MESSAGES" | grep -q "Hello Bob" && echo "$ALICE_MESSAGES" | grep -q "Hi Alice"; then
    echo "✅ FULL SUCCESS: Bidirectional messaging working with SQLite backend!"
else
    echo "❌ PARTIAL/FAILED: Some messages were not received"
fi

echo ""
echo "✨ SQLite messaging speedrun test complete!"