#!/bin/bash

# Test if Bob has the group state loaded
set -e

echo "🔍 Testing group state for Bob..."

BOB_DIR="/tmp/bob_dialog_persistent"
BOB_SECRET="1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef"
export DIALOG_RELAY="ws://localhost:10547"
GROUP_ID="06ee77fe27bb733fef479afbe8642129"

echo "📋 Bob's groups:"
DIALOG_PATH=$BOB_DIR DIALOG_SECRET_KEY="$BOB_SECRET" cargo run --bin dialog_cli -- list-groups

echo -e "\n🔍 Checking if Bob can load the group state..."
DIALOG_PATH=$BOB_DIR DIALOG_SECRET_KEY="$BOB_SECRET" cargo run --bin dialog_cli -- --debug list-groups 2>&1 | grep -E "Found.*groups|group.*loaded|MlsGroup" || true

echo -e "\n✅ Done"