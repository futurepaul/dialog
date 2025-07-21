#!/bin/bash

# Stage 8 Debug Test - Focused on invitation acceptance
# This script creates a minimal test to debug the InvalidNodeSignature error

set -e

echo "🔍 Stage 8 Debug Test - Invitation Acceptance"
echo "=============================================="

# Setup test environment
TEST_DIR="/tmp/stage8_debug_$(date +%s)"
mkdir -p "$TEST_DIR"/{alice,bob}
echo "Test directory: $TEST_DIR"

# Build the CLI
echo "Building CLI..."
cargo build --bin dialog_cli > /dev/null 2>&1

ALICE_DIR="$TEST_DIR/alice"
BOB_DIR="$TEST_DIR/bob" 
CLI_PATH="/Users/futurepaul/dev/heavy/denoise/target/debug/dialog_cli"
RELAY_URL="ws://localhost:10547"

# Stage 1: Generate keys
echo -e "\n=== Stage 1: Key Generation ==="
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

# Stage 2-5: Quick setup through keypackages
echo -e "\n=== Stages 2-5: Quick Setup ==="
cd "$ALICE_DIR"
DIALOG_SECRET_KEY="$ALICE_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH connect > /dev/null
DIALOG_SECRET_KEY="$ALICE_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH publish-profile --name "Alice Debug" > /dev/null
DIALOG_SECRET_KEY="$ALICE_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH add-contact --pubkey "$BOB_PUBKEY" > /dev/null
DIALOG_SECRET_KEY="$ALICE_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH publish-keypackages --count 1 > /dev/null

cd "$BOB_DIR"
DIALOG_SECRET_KEY="$BOB_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH connect > /dev/null
DIALOG_SECRET_KEY="$BOB_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH publish-profile --name "Bob Debug" > /dev/null
DIALOG_SECRET_KEY="$BOB_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH add-contact --pubkey "$ALICE_PUBKEY" > /dev/null
DIALOG_SECRET_KEY="$BOB_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH publish-keypackages --count 1 > /dev/null

# Stage 6: Create group and send invitation
echo -e "\n=== Stage 6: Group Creation ==="
cd "$ALICE_DIR"
CREATE_OUTPUT=$(DIALOG_SECRET_KEY="$ALICE_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH create-group --name "Debug Group")
GROUP_ID=$(echo "$CREATE_OUTPUT" | grep "Created group:" | cut -d' ' -f3)
echo "Group ID: $GROUP_ID"

echo "Sending invitation..."
DIALOG_SECRET_KEY="$ALICE_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH add-members --group-id "$GROUP_ID" --members "$BOB_PUBKEY" > /dev/null

# Stage 7: THE CRITICAL TEST - Accept invitation with full debug output
echo -e "\n=== Stage 7: CRITICAL - Accept Invitation ==="
cd "$BOB_DIR"
echo "Bob checking for invitations..."
DIALOG_SECRET_KEY="$BOB_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH list-invites

echo -e "\nBob accepting invitation with DEBUG output..."
echo "Command: DIALOG_SECRET_KEY=\"$BOB_SECRET\" DIALOG_RELAY=\"$RELAY_URL\" $CLI_PATH accept-invite --group-id \"$GROUP_ID\" --debug"
echo "=========================================="

# Run with debug and capture both stdout and stderr
DIALOG_SECRET_KEY="$BOB_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH accept-invite --group-id "$GROUP_ID" --debug 2>&1 || {
    echo "❌ ACCEPT-INVITE FAILED!"
    echo "This is the error we need to debug."
    exit 1
}

echo "✅ Accept invite succeeded!"

# Stage 8: Test message exchange if we get this far
echo -e "\n=== Stage 8: Message Exchange ==="
cd "$ALICE_DIR"
echo "Alice sending message..."
DIALOG_SECRET_KEY="$ALICE_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH send-message --group-id "$GROUP_ID" --message "Hello Bob from Alice!"

cd "$BOB_DIR"  
echo "Bob sending reply..."
DIALOG_SECRET_KEY="$BOB_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH send-message --group-id "$GROUP_ID" --message "Hello Alice from Bob!"

echo -e "\n🎉 ALL STAGES COMPLETED SUCCESSFULLY!"

# Cleanup
echo -e "\nCleaning up..."
rm -rf "$TEST_DIR"