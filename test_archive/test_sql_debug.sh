#!/bin/bash
set -e

echo "🧪 Testing SQLite backend step by step..."

# Cleanup
rm -rf /tmp/alice_sql_test
pkill -f "nak serve" || true

# Start relay
echo "🔌 Starting relay..."
nak serve --verbose &
RELAY_PID=$!
sleep 2

cleanup() {
    kill $RELAY_PID 2>/dev/null || true
}
trap cleanup EXIT

# Set environment variables
export DIALOG_RELAY="ws://localhost:10547"
ALICE_SECRET="a1b2c3d4e5f6789012345678901234567890123456789012345678901234abcd"

# Test 1: Get pubkey (simple test)
echo "📋 Test 1: Get pubkey with SQLite..."
ALICE_ID=$(DIALOG_PATH=/tmp/alice_sql_test DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- --sqlite get-pubkey 2>&1 | tail -1)
echo "Alice ID: $ALICE_ID"

# Test 2: Publish key packages
echo "📋 Test 2: Publish key packages with SQLite..."
DIALOG_PATH=/tmp/alice_sql_test DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- --sqlite publish-keypackages --count 2

# Test 3: Create group
echo "📋 Test 3: Create group with SQLite..."
GROUP_OUTPUT=$(DIALOG_PATH=/tmp/alice_sql_test DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- --sqlite create-group --name "SQL Test" 2>&1)
echo "$GROUP_OUTPUT" | grep -E "(Created group:|Error:|error:|ERROR:)"
GROUP_ID=$(echo "$GROUP_OUTPUT" | grep "Created group:" | awk '{print $3}')

if [ -z "$GROUP_ID" ]; then
    echo "❌ Failed to create group"
    exit 1
fi

echo "✅ Created group: $GROUP_ID"

# Test 4: List groups
echo "📋 Test 4: List groups with SQLite..."
DIALOG_PATH=/tmp/alice_sql_test DIALOG_SECRET_KEY="$ALICE_SECRET" cargo run --bin dialog_cli -- --sqlite list-groups

echo "✅ SQLite basic functionality working!"