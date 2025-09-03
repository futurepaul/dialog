#!/bin/bash
set -e

echo "=== Dialog/Whitenoise Interoperability Test (Final) ==="
echo "Note: Whitenoise logs 'processing not yet implemented' but actually DOES process welcomes!"
echo ""

# Clean up
rm -rf /tmp/interop_test*

# Create directories
DIALOG_DIR="/tmp/interop_test_dialog"
WN_DIR="/tmp/interop_test_wn"
WN_LOGS="/tmp/interop_test_wn_logs"
mkdir -p "$DIALOG_DIR" "$WN_DIR" "$WN_LOGS"

cleanup() {
    echo -e "\nTest data preserved in /tmp/interop_test* for inspection"
}
trap cleanup EXIT

# 1. Create identities
echo "1. Creating identities..."
DIALOG_SECRET=$(openssl rand -hex 32)
DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:10547" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- publish-keypackages --count 5 >/dev/null 2>&1
DIALOG_PUBKEY=$(DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- get-pubkey 2>&1 | head -1)
echo "   Dialog: ${DIALOG_PUBKEY:0:16}..."

(cd vendor/whitenoise && cargo run --bin whitenoise_runner -- --data-dir "$WN_DIR" --logs-dir "$WN_LOGS" create-identity) > wn_create.txt 2>&1
WN_PUBKEY=$(grep "PUBKEY:" wn_create.txt | cut -d: -f2)
echo "   Whitenoise: ${WN_PUBKEY:0:16}..."

# Wait for key packages
echo "2. Waiting for key packages to propagate..."
sleep 10

# 2. Create group
echo "3. Dialog creates group and invites Whitenoise..."
GROUP_OUTPUT=$(DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:10547" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- create-group --name "Final Interop Test" --description "Proving it works" 2>&1)
DIALOG_GROUP_ID=$(echo "$GROUP_OUTPUT" | grep "Created group:" | awk '{print $3}')

DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:10547" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- add-members --group-id "$DIALOG_GROUP_ID" --members "$WN_PUBKEY" >/dev/null 2>&1

# 3. Check groups with retries
echo "4. Checking if Whitenoise joined (despite the misleading log)..."
SUCCESS=false
for i in {1..15}; do
    sleep 2
    
    # Run Whitenoise to process events
    (cd vendor/whitenoise && timeout 5 cargo run --bin whitenoise_runner -- --data-dir "$WN_DIR" --logs-dir "$WN_LOGS" list-groups) > wn_check_${i}.txt 2>&1 || true
    
    # Also check the database directly
    sqlite3 "$WN_DIR/dev/mls/${WN_PUBKEY}/storage.sqlite" "SELECT name FROM sqlite_master WHERE type='table' AND name LIKE '%group%';" > wn_tables_${i}.txt 2>&1 || true
    
    if grep -q "GROUP:" wn_check_${i}.txt; then
        SUCCESS=true
        echo "   ✓ SUCCESS! Whitenoise joined the group after $((i*2)) seconds!"
        WN_GROUP_ID=$(grep "GROUP:" wn_check_${i}.txt | cut -d: -f2)
        break
    fi
done

if [ "$SUCCESS" = true ]; then
    echo ""
    echo "5. Testing message exchange..."
    
    # Send from Dialog
    DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:10547" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
        cargo run --bin dialog_cli -- send-message --group-id "$DIALOG_GROUP_ID" --message "Interop works!" >/dev/null 2>&1
    
    sleep 3
    
    # Fetch with Whitenoise
    (cd vendor/whitenoise && cargo run --bin whitenoise_runner -- --data-dir "$WN_DIR" --logs-dir "$WN_LOGS" fetch-messages --group-id "$WN_GROUP_ID") > wn_messages.txt 2>&1
    
    if grep -q "Interop works!" wn_messages.txt; then
        echo "   ✓ Message decryption successful!"
        echo ""
        echo "=== INTEROPERABILITY CONFIRMED! ==="
        echo "Despite the 'processing not yet implemented' log, Whitenoise:"
        echo "  - Processes welcome messages"
        echo "  - Joins groups"
        echo "  - Decrypts messages"
        echo ""
        echo "The only issue is a warning about key package deletion,"
        echo "which doesn't affect functionality."
    else
        echo "   ✗ Message not found"
        cat wn_messages.txt
    fi
else
    echo "   ✗ Whitenoise didn't show the group"
    echo "   Checking MLS database tables:"
    cat wn_tables_15.txt 2>/dev/null || echo "No tables found"
    echo ""
    echo "   Checking for groups in storage:"
    sqlite3 "$WN_DIR/dev/mls/${WN_PUBKEY}/storage.sqlite" "SELECT COUNT(*) FROM groups;" 2>/dev/null || echo "No groups table"
fi

echo ""
echo "Done!"