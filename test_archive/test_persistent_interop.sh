#!/bin/bash
set -e

echo "=== Persistent Whitenoise Test ==="

# Clean up any previous test
rm -rf /tmp/wn_persistent* /tmp/dialog_persistent*

# Create directories
DIALOG_DIR="/tmp/dialog_persistent"
WN_DIR="/tmp/wn_persistent"
WN_LOGS="/tmp/wn_persistent_logs"
mkdir -p "$DIALOG_DIR" "$WN_DIR" "$WN_LOGS"

# 1. Create Dialog identity
echo "1. Creating Dialog identity..."
DIALOG_SECRET=$(openssl rand -hex 32)
DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:10547" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- publish-keypackages --count 5 >/dev/null 2>&1
DIALOG_PUBKEY=$(DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- get-pubkey 2>&1 | head -1)
echo "Dialog: $DIALOG_PUBKEY"

# 2. Create Whitenoise identity
echo "2. Creating Whitenoise identity..."
(cd vendor/whitenoise && cargo run --bin whitenoise_runner -- --data-dir "$WN_DIR" --logs-dir "$WN_LOGS" create-identity) > wn_create.txt 2>&1
WN_PUBKEY=$(grep "PUBKEY:" wn_create.txt | cut -d: -f2)
echo "Whitenoise: $WN_PUBKEY"
echo "Waiting for key packages..."
sleep 10

# 3. Create group and invite
echo "3. Dialog creates group..."
GROUP_OUTPUT=$(DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:10547" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- create-group --name "Persistent Test" --description "Testing with persistent Whitenoise" 2>&1)
DIALOG_GROUP_ID=$(echo "$GROUP_OUTPUT" | grep "Created group:" | awk '{print $3}')
echo "Group: $DIALOG_GROUP_ID"

echo "4. Dialog invites Whitenoise..."
DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:10547" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- add-members --group-id "$DIALOG_GROUP_ID" --members "$WN_PUBKEY" >/dev/null 2>&1

# 4. Keep checking
echo "5. Checking for group join (this uses persistent storage)..."
for i in {1..10}; do
    sleep 3
    echo "   Check $i/10..."
    
    (cd vendor/whitenoise && cargo run --bin whitenoise_runner -- --data-dir "$WN_DIR" --logs-dir "$WN_LOGS" list-groups) > wn_groups.txt 2>&1
    
    if grep -q "GROUP:" wn_groups.txt; then
        echo "✓ SUCCESS! Whitenoise joined the group!"
        grep "GROUP:" wn_groups.txt
        
        # Get group ID
        WN_GROUP_ID=$(grep "GROUP:" wn_groups.txt | cut -d: -f2)
        
        # Test messages
        echo "6. Testing messages..."
        DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:10547" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
            cargo run --bin dialog_cli -- send-message --group-id "$DIALOG_GROUP_ID" --message "Hello Whitenoise!" >/dev/null 2>&1
        
        sleep 3
        
        (cd vendor/whitenoise && cargo run --bin whitenoise_runner -- --data-dir "$WN_DIR" --logs-dir "$WN_LOGS" fetch-messages --group-id "$WN_GROUP_ID") > wn_msgs.txt 2>&1
        
        if grep -q "Hello Whitenoise!" wn_msgs.txt; then
            echo "✓ Message decryption works!"
            grep "MESSAGE:" wn_msgs.txt
        else
            echo "✗ Message not found"
        fi
        
        break
    fi
done

echo "Done! (Keeping test data in /tmp/wn_persistent* for inspection)"