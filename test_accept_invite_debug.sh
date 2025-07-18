#!/bin/bash

# Test script to debug the NoMatchingKeyPackage error

set -e

# Start with a clean environment
export DIALOG_RELAY="ws://localhost:10547"
export TEST_DIR="test_manual/dialog_test_$(date +%s)"
mkdir -p $TEST_DIR

# Generate keys
echo "=== Generating keys ==="
BOB_KEYS=$(./target/debug/dialog_cli generate-keys | grep -E "(secret_key|public_key)" | cut -d'"' -f4)
BOB_SECRET=$(echo "$BOB_KEYS" | head -1)
BOB_PUBKEY=$(echo "$BOB_KEYS" | tail -1)

echo "Bob's secret: $BOB_SECRET"
echo "Bob's pubkey: $BOB_PUBKEY"

# Set Bob's environment
export BOB_DIR="$TEST_DIR/bob"
export DIALOG_DATA_DIR="$BOB_DIR"
export DIALOG_SECRET_KEY="$BOB_SECRET"

# Enable debug logging
export RUST_LOG="dialog_lib=debug,dialog_mls=debug"

# Publish Bob's key packages
echo -e "\n=== Publishing Bob's key packages with debug logging ==="
./target/debug/dialog_cli publish-keypackages

# Now run the accept-invite command with a dummy group ID to see the debug output
echo -e "\n=== Testing accept-invite with debug logging ==="
# This will fail but we want to see the debug output
./target/debug/dialog_cli accept-invite --group-id c358f1d67dfc0e352f48c4a63259b932 || true

# Clean up
rm -rf $TEST_DIR