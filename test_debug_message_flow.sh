#!/bin/bash

# Debug message flow with detailed logging
set -e

echo "🔍 Debug: Complete Message Flow Test"

# Set environment
export DIALOG_RELAY="ws://localhost:10547"
export RUST_LOG="dialog_lib=debug"
ALICE_DIR="/tmp/alice_dialog_persistent"
ALICE_SECRET="a1b2c3d4e5f6789012345678901234567890123456789012345678901234abcd"
BOB_DIR="/tmp/bob_dialog_persistent"
BOB_SECRET="1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef"
GROUP_ID="06ee77fe27bb733fef479afbe8642129"

# Send a message
echo "📤 Alice sending message..."
UNIQUE_MSG="Debug test $(date +%s)"
echo "Message: $UNIQUE_MSG"
DIALOG_PATH=$ALICE_DIR DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- send-message --group-id "$GROUP_ID" --message "$UNIQUE_MSG" 2>&1 | grep -E "(DialogLib|MLS service|Connection|Publishing|Event|Tags|Kind|h-tag|Relay output)" || true

# Wait a moment
sleep 2

# Fetch messages
echo -e "\n📥 Bob fetching messages..."
DIALOG_PATH=$BOB_DIR DIALOG_SECRET_KEY="$BOB_SECRET" cargo run --bin dialog_cli -- fetch-messages --group-id "$GROUP_ID" 2>&1 | grep -E "(Building filter|h-tag|Kinds|Found|query|relay|local|event)" || true

echo -e "\nDone!"