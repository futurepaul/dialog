#!/bin/bash

# Simple test to debug single message flow
set -e

echo "🔍 Testing single message flow..."

# Set environment
export DIALOG_RELAY="ws://localhost:10547"
export RUST_LOG="dialog_lib=debug"
ALICE_DIR="/tmp/alice_dialog_persistent"
ALICE_SECRET="a1b2c3d4e5f6789012345678901234567890123456789012345678901234abcd"
GROUP_ID="06ee77fe27bb733fef479afbe8642129"

# Send a message
echo "📤 Sending message..."
DIALOG_PATH=$ALICE_DIR DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- send-message --group-id "$GROUP_ID" --message "Debug message $(date +%s)"

# Wait a moment
sleep 2

# Query relay directly
echo "🔍 Querying relay for all events..."
nak req "$DIALOG_RELAY" --limit 10 | jq -r '.id + " | kind: " + (.kind|tostring) + " | pubkey: " + .pubkey[:8] + "..."' || echo "No events found"

echo "🔍 Querying relay for kind 4 events..."
nak req -k 4 "$DIALOG_RELAY" --limit 10 | jq -r '.id + " | tags: " + (.tags|tostring)' || echo "No kind 4 events"