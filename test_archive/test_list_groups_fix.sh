#!/bin/bash

set -e

echo "Testing the list-groups fix..."
TEST_DIR=$(mktemp -d /tmp/dialog_test_list_groups_XXXXXX)
echo "Test directory: $TEST_DIR"

# Set up directories
mkdir -p "$TEST_DIR/alice" "$TEST_DIR/bob"

# Build the CLI
echo "Building dialog_cli..."
cargo build --bin dialog_cli 2>/dev/null

# Get absolute path to CLI
CLI_PATH="$(pwd)/target/debug/dialog_cli"

# Function to run CLI commands in different directories with keys (using SQLite)
run_alice() {
    ALICE_SK=$(cd "$TEST_DIR/alice" && jq -r '.secret_key' alice_key.hex)
    cd "$TEST_DIR/alice" && DIALOG_RELAY="ws://localhost:10547" "$CLI_PATH" --secret-key "$ALICE_SK" --sqlite "$@"
}

run_bob() {
    BOB_SK=$(cd "$TEST_DIR/bob" && jq -r '.secret_key' bob_key.hex)
    cd "$TEST_DIR/bob" && DIALOG_RELAY="ws://localhost:10547" "$CLI_PATH" --secret-key "$BOB_SK" --sqlite "$@"
}

# Generate keys
echo -e "\n=== Generating Keys ==="
cd "$TEST_DIR/alice" && "$CLI_PATH" generate-keys --output alice_key.hex >/dev/null
ALICE_PUBKEY=$(run_alice get-pubkey)
echo "Alice's pubkey: $ALICE_PUBKEY"

cd "$TEST_DIR/bob" && "$CLI_PATH" generate-keys --output bob_key.hex >/dev/null
BOB_PUBKEY=$(run_bob get-pubkey)
echo "Bob's pubkey: $BOB_PUBKEY"

# The relay is set via environment variable now
echo -e "\n=== Setting Up Relay Connection ==="

# Publish profiles
run_alice publish-profile --name "Alice Test" >/dev/null || true
run_bob publish-profile --name "Bob Test" >/dev/null || true

# Add contacts  
run_alice add-contact --name "Bob" --pubkey "$BOB_PUBKEY" >/dev/null || true
run_bob add-contact --name "Alice" --pubkey "$ALICE_PUBKEY" >/dev/null || true

# Publish key packages
echo -e "\n=== Publishing Key Packages ==="
run_alice publish-keypackages --count 3 >/dev/null || true
run_bob publish-keypackages --count 3 >/dev/null || true

# Wait for messages to propagate
sleep 2

# Create group
echo -e "\n=== Alice Creating Group ==="
CREATE_OUTPUT=$(run_alice create-group --name "Test Group" 2>/dev/null || echo "failed")
if [[ "$CREATE_OUTPUT" == "failed" ]]; then
    echo "Group creation failed, skipping test"
    rm -rf "$TEST_DIR"
    exit 1
fi

GROUP_ID=$(echo "$CREATE_OUTPUT" | grep "Group created with ID:" | cut -d':' -f2 | tr -d ' ')
echo "Group ID: $GROUP_ID"

# Add Bob to group
echo -e "\n=== Alice Adding Bob to Group ==="
run_alice add-members --group-id "$GROUP_ID" --members "$BOB_PUBKEY" >/dev/null || true

# Wait for welcome message
sleep 2

# Bob checks initial groups (should be empty)
echo -e "\n=== Bob's Groups Before Accept ==="
run_bob list-groups

# Bob accepts invite
echo -e "\n=== Bob Accepting Invite ==="
ACCEPT_OUTPUT=$(run_bob accept-invite 2>&1 || echo "failed")
echo "$ACCEPT_OUTPUT"

# Bob checks groups after accept (should show the group)
echo -e "\n=== Bob's Groups After Accept ==="
GROUPS_OUTPUT=$(run_bob list-groups 2>&1)
echo "$GROUPS_OUTPUT"

# Check if the fix worked
if echo "$GROUPS_OUTPUT" | grep -q "No groups found"; then
    echo -e "\n❌ FAILED: Bob still shows 'No groups found' after accepting invite"
    echo "The list-groups fix didn't work"
    rm -rf "$TEST_DIR"
    exit 1
else
    echo -e "\n✅ SUCCESS: Bob can now see groups after accepting invite!"
    echo "The list-groups fix is working"
fi

# Cleanup
echo -e "\nCleaning up..."
rm -rf "$TEST_DIR"
echo "Done!"