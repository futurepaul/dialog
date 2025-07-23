#!/bin/bash

# Debug message storage and retrieval
set -e

echo "🔍 Debug: Message Storage and Retrieval Test"

# Use persistent directories
ALICE_DIR="/tmp/alice_dialog_persistent"
ALICE_SECRET="a1b2c3d4e5f6789012345678901234567890123456789012345678901234abcd"
export DIALOG_RELAY="ws://localhost:10547"

# Get existing group
GROUP_ID="06ee77fe27bb733fef479afbe8642129"
echo "Using group: $GROUP_ID"

# Send a unique test message
UNIQUE_MSG="Debug message $(date +%s)"
echo "📤 Sending message: $UNIQUE_MSG"
EVENT_OUTPUT=$(DIALOG_PATH=$ALICE_DIR DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- send-message --group-id "$GROUP_ID" --message "$UNIQUE_MSG" 2>&1)
EVENT_ID=$(echo "$EVENT_OUTPUT" | grep -o 'event ID: [a-f0-9]\{64\}' | cut -d' ' -f3)
echo "Event ID: $EVENT_ID"

# Check local LMDB for the event
echo "🔍 Checking LMDB for stored event..."
if [ -n "$EVENT_ID" ]; then
    # Query the LMDB directly using a debug tool
    echo "Looking for event $EVENT_ID in LMDB..."
fi

# Try to fetch messages immediately
echo "📥 Fetching messages..."
DIALOG_PATH=$ALICE_DIR DIALOG_SECRET_KEY="$ALICE_SECRET" RUST_LOG=debug cargo run --bin dialog_cli -- fetch-messages --group-id "$GROUP_ID" 2>&1 | grep -E "(Fetching|Found|message|event|query|filter)" | head -50

# Also check relay
echo "🔍 Checking relay for events..."
if command -v nak &> /dev/null; then
    echo "Querying all events with h tag = $GROUP_ID..."
    nak req --tag h="$GROUP_ID" "$DIALOG_RELAY" --limit 10 | jq -r '.id + " | kind: " + (.kind|tostring) + " | created: " + (.created_at|tostring)' || true
    
    echo ""
    echo "Querying specific kinds (4, 10553, 445)..."
    nak req -k 4 -k 10553 -k 445 "$DIALOG_RELAY" --limit 10 | jq -r 'select(.tags[]? | select(.[0] == "h" and .[1] == "'$GROUP_ID'")) | .id + " | kind: " + (.kind|tostring)' || true
fi