#!/bin/bash
set -e

echo "=== Simple Dialog/Whitenoise Test ==="

# Create temp dirs
DIALOG_DIR=$(mktemp -d)
WN_DIR=$(mktemp -d)
WN_LOGS=$(mktemp -d)

cleanup() {
    rm -rf "$DIALOG_DIR" "$WN_DIR" "$WN_LOGS"
}
trap cleanup EXIT

echo "1. Creating Dialog identity..."
DIALOG_SECRET=$(openssl rand -hex 32)
DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:10547" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- publish-keypackages --count 5 2>&1 | grep -E "(Successfully published|npub)" || true
DIALOG_PUBKEY=$(DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- get-pubkey 2>&1 | head -1)
echo "Dialog: $DIALOG_PUBKEY"

echo "2. Creating Whitenoise identity..."
# Run in background and wait for completion
(cd vendor/whitenoise && cargo run --bin whitenoise_runner -- --data-dir "$WN_DIR" --logs-dir "$WN_LOGS" create-identity) > wn_out.txt 2>&1 &
WN_PID=$!
# Wait up to 30 seconds for it to complete
for i in {1..30}; do
    if ! kill -0 $WN_PID 2>/dev/null; then
        break
    fi
    sleep 1
done
WN_PUBKEY=$(grep "PUBKEY:" wn_out.txt | cut -d: -f2 || echo "NOT_FOUND")
if [ "$WN_PUBKEY" = "NOT_FOUND" ]; then
    echo "Failed to create Whitenoise identity"
    cat wn_out.txt
    exit 1
fi
echo "Whitenoise: $WN_PUBKEY"

sleep 5

echo "3. Dialog creates group and invites Whitenoise..."
GROUP_OUT=$(DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:10547" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- create-group --name "Test" --description "Test" 2>&1)
GROUP_ID=$(echo "$GROUP_OUT" | grep "Created group:" | awk '{print $3}')
echo "Group ID: $GROUP_ID"

DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:10547" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- add-members --group-id "$GROUP_ID" --members "$WN_PUBKEY" 2>&1 | grep -E "(Added|Success)" || true

sleep 5

echo "4. Checking if Whitenoise received group..."
(cd vendor/whitenoise && cargo run --bin whitenoise_runner -- --data-dir "$WN_DIR" --logs-dir "$WN_LOGS" list-groups) > wn_groups.txt 2>&1

if grep -q "GROUP:" wn_groups.txt; then
    echo "✓ SUCCESS: Whitenoise received the group!"
    WN_GROUP_ID=$(grep "GROUP:" wn_groups.txt | cut -d: -f2)
    
    echo "5. Testing message exchange..."
    DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:10547" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
        cargo run --bin dialog_cli -- send-message --group-id "$GROUP_ID" --message "Hello WN" 2>&1 | grep -E "(Sent|Success)" || true
    
    sleep 3
    
    (cd vendor/whitenoise && cargo run --bin whitenoise_runner -- --data-dir "$WN_DIR" --logs-dir "$WN_LOGS" fetch-messages --group-id "$WN_GROUP_ID") > wn_msgs.txt 2>&1
    
    if grep -q "Hello WN" wn_msgs.txt; then
        echo "✓ SUCCESS: Message exchange works!"
    else
        echo "✗ Message not found"
        cat wn_msgs.txt
    fi
else
    echo "✗ Whitenoise didn't receive group"
    cat wn_groups.txt
fi

echo "Done!"