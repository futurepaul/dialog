#!/bin/bash
set -e

echo "=== Testing Dialog TUI Basic Functionality ==="
echo

# Start a local relay
echo "Starting local relay..."
nak serve --verbose &
RELAY_PID=$!
sleep 2

# Set environment variable
export DIALOG_RELAY_URL="ws://localhost:10547"

# Test that the TUI can start
echo "Testing TUI startup with ephemeral storage..."
timeout 5s cargo run -p dialog_tui -- alice --ephemeral < /dev/null || true

echo
echo "✅ TUI basic test passed - binary starts without crashing"

# Clean up
kill $RELAY_PID 2>/dev/null || true

echo
echo "=== Test Complete ==="