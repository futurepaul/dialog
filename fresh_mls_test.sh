#!/bin/bash

# Fresh MLS Test - No storage restoration, completely clean test
# This mimics the working nostr-mls example more closely

set -e

echo "🧪 Fresh MLS Test - No Storage Restoration"
echo "========================================="

# Setup test environment
TEST_DIR="/tmp/fresh_mls_test_$(date +%s)"
mkdir -p "$TEST_DIR"/{alice,bob}
echo "Test directory: $TEST_DIR"

# Build the CLI
echo "Building CLI..."
cargo build --bin dialog_cli > /dev/null 2>&1

ALICE_DIR="$TEST_DIR/alice"
BOB_DIR="$TEST_DIR/bob" 
CLI_PATH="/Users/futurepaul/dev/heavy/denoise/target/debug/dialog_cli"
RELAY_URL="ws://localhost:10547"

# Start completely fresh - remove any existing storage
rm -rf ~/.dialog/storage* 2>/dev/null || true
rm -rf /tmp/dialog_* 2>/dev/null || true

# Stage 1: Generate NEW keys (no existing storage)
echo -e "\n=== Stage 1: Fresh Key Generation ==="
cd "$ALICE_DIR"
ALICE_OUTPUT=$($CLI_PATH generate-keys)
ALICE_SECRET=$(echo "$ALICE_OUTPUT" | grep "Secret key:" | cut -d' ' -f3)
ALICE_PUBKEY=$(echo "$ALICE_OUTPUT" | grep "Public key:" | cut -d' ' -f3)
echo "Alice pubkey: $ALICE_PUBKEY"

cd "$BOB_DIR"
BOB_OUTPUT=$($CLI_PATH generate-keys)
BOB_SECRET=$(echo "$BOB_OUTPUT" | grep "Secret key:" | cut -d' ' -f3)
BOB_PUBKEY=$(echo "$BOB_OUTPUT" | grep "Public key:" | cut -d' ' -f3)
echo "Bob pubkey: $BOB_PUBKEY"

# Stage 2-5: Fresh setup with NEW storage
echo -e "\n=== Stages 2-5: Fresh Setup ==="
cd "$ALICE_DIR"
DIALOG_SECRET_KEY="$ALICE_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH connect > /dev/null
DIALOG_SECRET_KEY="$ALICE_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH publish-profile --name "Fresh Alice" > /dev/null
DIALOG_SECRET_KEY="$ALICE_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH add-contact --pubkey "$BOB_PUBKEY" > /dev/null
echo "Alice publishing single fresh key package..."
DIALOG_SECRET_KEY="$ALICE_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH publish-keypackages --count 1

cd "$BOB_DIR"
DIALOG_SECRET_KEY="$BOB_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH connect > /dev/null
DIALOG_SECRET_KEY="$BOB_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH publish-profile --name "Fresh Bob" > /dev/null
DIALOG_SECRET_KEY="$BOB_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH add-contact --pubkey "$ALICE_PUBKEY" > /dev/null
echo "Bob publishing single fresh key package..."
DIALOG_SECRET_KEY="$BOB_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH publish-keypackages --count 1

# Stage 6: Create group with fresh storage
echo -e "\n=== Stage 6: Fresh Group Creation ==="
cd "$ALICE_DIR"
echo "Alice creating fresh group..."
CREATE_OUTPUT=$(DIALOG_SECRET_KEY="$ALICE_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH create-group --name "Fresh Group")
GROUP_ID=$(echo "$CREATE_OUTPUT" | grep "Created group:" | cut -d' ' -f3)
echo "Group ID: $GROUP_ID"

echo "Alice sending invitation..."
DIALOG_SECRET_KEY="$ALICE_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH add-members --group-id "$GROUP_ID" --members "$BOB_PUBKEY"

# Stage 7: THE CRITICAL TEST - Fresh invitation acceptance
echo -e "\n=== Stage 7: CRITICAL - Fresh Invitation Acceptance ==="
cd "$BOB_DIR"
echo "Bob checking for invitations..."
DIALOG_SECRET_KEY="$BOB_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH list-invites

echo -e "\nBob accepting invitation with fresh storage..."
echo "Command: DIALOG_SECRET_KEY=\"$BOB_SECRET\" DIALOG_RELAY=\"$RELAY_URL\" $CLI_PATH accept-invite --group-id \"$GROUP_ID\" --debug"
echo "=========================================="

# Run with debug and capture both stdout and stderr
DIALOG_SECRET_KEY="$BOB_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH accept-invite --group-id "$GROUP_ID" --debug 2>&1 && {
    echo "✅ FRESH ACCEPT-INVITE SUCCEEDED!"
    
    # Stage 8: Test message exchange with fresh storage
    echo -e "\n=== Stage 8: Fresh Message Exchange ==="
    cd "$ALICE_DIR"
    echo "Alice sending fresh message..."
    DIALOG_SECRET_KEY="$ALICE_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH send-message --group-id "$GROUP_ID" --message "Hello Fresh Bob!"

    cd "$BOB_DIR"  
    echo "Bob sending fresh reply..."
    DIALOG_SECRET_KEY="$BOB_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH send-message --group-id "$GROUP_ID" --message "Hello Fresh Alice!"
    
    echo -e "\n🎉 ALL FRESH STAGES COMPLETED SUCCESSFULLY!"
} || {
    echo "❌ FRESH ACCEPT-INVITE ALSO FAILED!"
    echo "This confirms the issue is not storage-related."
    exit 1
}

# Cleanup
echo -e "\nCleaning up..."
rm -rf "$TEST_DIR"