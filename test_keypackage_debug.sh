#!/bin/bash

# Simple test to debug key package storage issues

set -e

GREEN='\033[0;32m'
RED='\033[0;31m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

TEST_DIR="/tmp/dialog_test_debug"
mkdir -p "$TEST_DIR"

# Clean up function
cleanup() {
    echo -e "\n${YELLOW}Cleaning up...${NC}"
    rm -rf "$TEST_DIR"
}
trap cleanup EXIT

echo -e "${YELLOW}=== Key Package Storage Debug Test ===${NC}"

# Set up test environment
export DIALOG_CLI_HOME_ALICE="$TEST_DIR/alice"
export DIALOG_CLI_HOME_BOB="$TEST_DIR/bob"
export DIALOG_CLI_HOME_CHARLIE="$TEST_DIR/charlie"

# Helper functions
alice() {
    DIALOG_CLI_HOME="$DIALOG_CLI_HOME_ALICE" cargo run -q --bin dialog_cli -- "$@"
}

bob() {
    DIALOG_CLI_HOME="$DIALOG_CLI_HOME_BOB" cargo run -q --bin dialog_cli -- "$@"
}

echo -e "\n${YELLOW}=== Step 1: Generate identities ===${NC}"
alice generate-keys --name "Alice Debug" > /dev/null 2>&1
bob generate-keys --name "Bob Debug" > /dev/null 2>&1

ALICE_PUBKEY=$(alice get-pubkey 2>&1 | grep -oE "[a-f0-9]{64}" | tail -1)
BOB_PUBKEY=$(bob get-pubkey 2>&1 | grep -oE "[a-f0-9]{64}" | tail -1)

echo "Alice pubkey: $ALICE_PUBKEY"
echo "Bob pubkey: $BOB_PUBKEY"

echo -e "\n${YELLOW}=== Step 2: Generate key packages with debug logging ===${NC}"
echo "Generating key packages for Alice..."
RUST_LOG=dialog_lib=debug,dialog_mls=debug alice publish-key-packages --count 3 2>&1 | grep -E "(debug|DEBUG|Key package|storage)" || echo "No debug output found"

echo -e "\nGenerating key packages for Bob..."
RUST_LOG=dialog_lib=debug,dialog_mls=debug bob publish-key-packages --count 3 2>&1 | grep -E "(debug|DEBUG|Key package|storage)" || echo "No debug output found"

echo -e "\n${YELLOW}=== Step 3: Test welcome processing ===${NC}"
echo "Creating group as Alice..."
alice create-group --name "Debug Group" > /dev/null 2>&1
GROUP_ID=$(alice list-groups 2>&1 | grep -oE "[a-f0-9]{32}" | head -1)
echo "Group ID: $GROUP_ID"

echo -e "\nInviting Bob to group..."
alice add-members --group-id "$GROUP_ID" --members "$BOB_PUBKEY" > /dev/null 2>&1

echo -e "\nBob checking for invitations..."
bob list-invites > /dev/null 2>&1

echo -e "\nBob accepting invitation with debug logging..."
RUST_LOG=dialog_lib=debug,dialog_mls=debug bob accept-invite --group-id "$GROUP_ID" 2>&1 | grep -E "(debug|DEBUG|Key package|storage|NoMatchingKeyPackage)" || echo "No debug output found"

echo -e "\n${GREEN}=== Test Complete ===${NC}"