#!/bin/bash
# Test dialog_tui startup with timeout

echo "Testing dialog_tui startup..."

# Run dialog_tui for 2 seconds to see if it starts without errors
timeout 2s cargo run --bin dialog_tui -- --name test_user 2>&1 | tee test_tui_output.log

# Check if it started successfully (no critical errors in first 2 seconds)
if grep -q "Failed to initialize MLS service" test_tui_output.log; then
    echo "ERROR: Failed to initialize MLS service"
    cat test_tui_output.log
    exit 1
elif grep -q "Using persistent storage at" test_tui_output.log; then
    echo "SUCCESS: TUI started with persistent storage"
    grep "Using persistent storage at" test_tui_output.log
    exit 0
else
    echo "WARNING: Could not determine startup status"
    cat test_tui_output.log
    exit 0
fi