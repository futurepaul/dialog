#!/bin/bash

set -e

echo "Setting up test environment..."
TEST_DIR=$(mktemp -d /tmp/dialog_test_XXXXXX)
echo "Test directory: $TEST_DIR"

# Set up directories
mkdir -p "$TEST_DIR/alice" "$TEST_DIR/bob"

# Build the CLI
echo "Building dialog_cli..."
cargo build --bin dialog_cli 2>/dev/null

# Copy the built binary
cp target/debug/dialog_cli "$TEST_DIR/alice/"
cp target/debug/dialog_cli "$TEST_DIR/bob/"

# Generate keys
echo -e "\n=== Generating Keys ==="
echo "Generating Alice's keys..."
"$TEST_DIR/alice/dialog_cli" --data-dir "$TEST_DIR/alice" keygen
ALICE_PUBKEY=$("$TEST_DIR/alice/dialog_cli" --data-dir "$TEST_DIR/alice" get-pubkey)
echo "Alice's pubkey: $ALICE_PUBKEY"

echo "Generating Bob's keys..."
"$TEST_DIR/bob/dialog_cli" --data-dir "$TEST_DIR/bob" keygen
BOB_PUBKEY=$("$TEST_DIR/bob/dialog_cli" --data-dir "$TEST_DIR/bob" get-pubkey)
echo "Bob's pubkey: $BOB_PUBKEY"

# Connect to relay
RELAY="ws://localhost:10547"
echo -e "\n=== Connecting to Relay ==="
"$TEST_DIR/alice/dialog_cli" --data-dir "$TEST_DIR/alice" connect --relay "$RELAY"
"$TEST_DIR/bob/dialog_cli" --data-dir "$TEST_DIR/bob" connect --relay "$RELAY"

# Publish profiles
echo -e "\n=== Publishing Profiles ==="
"$TEST_DIR/alice/dialog_cli" --data-dir "$TEST_DIR/alice" publish-profile --name "Alice Test"
"$TEST_DIR/bob/dialog_cli" --data-dir "$TEST_DIR/bob" publish-profile --name "Bob Test"

# Add contacts
echo -e "\n=== Adding Contacts ==="
"$TEST_DIR/alice/dialog_cli" --data-dir "$TEST_DIR/alice" add-contact --name "Bob" --pubkey "$BOB_PUBKEY"
"$TEST_DIR/bob/dialog_cli" --data-dir "$TEST_DIR/bob" add-contact --name "Alice" --pubkey "$ALICE_PUBKEY"

# Publish key packages
echo -e "\n=== Publishing Key Packages ==="
echo "Alice publishing key packages..."
"$TEST_DIR/alice/dialog_cli" --data-dir "$TEST_DIR/alice" publish-keypackages --number 3

echo "Bob publishing key packages..."
"$TEST_DIR/bob/dialog_cli" --data-dir "$TEST_DIR/bob" publish-keypackages --number 3

# Wait for messages to propagate
sleep 2

# Create group
echo -e "\n=== Alice Creating Group ==="
GROUP_ID=$("$TEST_DIR/alice/dialog_cli" --data-dir "$TEST_DIR/alice" create-group --name "Test Group" | grep "Group created with ID:" | cut -d':' -f2 | tr -d ' ')
echo "Group ID: $GROUP_ID"

# Add Bob to group
echo -e "\n=== Alice Adding Bob to Group ==="
"$TEST_DIR/alice/dialog_cli" --data-dir "$TEST_DIR/alice" add-member --group "$GROUP_ID" --member "$BOB_PUBKEY"

# Wait for welcome message
sleep 2

# Bob accepts invite
echo -e "\n=== Bob Accepting Invite ==="
echo "Running accept-invite command..."
"$TEST_DIR/bob/dialog_cli" --data-dir "$TEST_DIR/bob" accept-invite

echo -e "\n=== Test Complete ==="
echo "If you see this message, the accept-invite succeeded!"

# Cleanup
echo -e "\nCleaning up..."
rm -rf "$TEST_DIR"
echo "Done!"