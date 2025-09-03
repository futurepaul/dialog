#!/bin/bash
set -e

echo "=== Reverse Dialog/Whitenoise Interoperability Test ==="
echo "Whitenoise creates group and invites Dialog"
echo ""

# Clean up
rm -rf /tmp/reverse_interop*

# Create directories
DIALOG_DIR="/tmp/reverse_interop_dialog"
WN_DIR="/tmp/reverse_interop_wn"
WN_LOGS="/tmp/reverse_interop_wn_logs"
mkdir -p "$DIALOG_DIR" "$WN_DIR" "$WN_LOGS"

cleanup() {
    echo -e "\nTest data preserved in /tmp/reverse_interop* for inspection"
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
sleep 15

# 2. Whitenoise creates group
echo "3. Whitenoise creates group..."
(cd vendor/whitenoise && cargo run --bin whitenoise_runner -- --data-dir "$WN_DIR" --logs-dir "$WN_LOGS" create-group --name "Reverse Test" --description "Whitenoise invites Dialog") > wn_group.txt 2>&1

if grep -q "GROUP:" wn_group.txt; then
    WN_GROUP_ID=$(grep "GROUP:" wn_group.txt | cut -d: -f2 | tr -d ' ')
    echo "   Created group: $WN_GROUP_ID"
else
    echo "   Failed to create group"
    cat wn_group.txt
    exit 1
fi

# 3. Whitenoise invites Dialog
echo "4. Whitenoise invites Dialog..."
(cd vendor/whitenoise && cargo run --bin whitenoise_runner -- --data-dir "$WN_DIR" --logs-dir "$WN_LOGS" add-member --group-id "$WN_GROUP_ID" --pubkey "$DIALOG_PUBKEY") > wn_invite.txt 2>&1

if grep -q "SUCCESS" wn_invite.txt || grep -q "added" wn_invite.txt; then
    echo "   ✓ Invitation sent"
else
    echo "   ✗ Failed to send invitation"
    cat wn_invite.txt
fi

# 4. Check if Dialog joined
echo "5. Checking if Dialog received and joined..."
sleep 10

GROUP_OUTPUT=$(DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:10547" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- list-groups 2>&1)

if echo "$GROUP_OUTPUT" | grep -q "$WN_GROUP_ID"; then
    echo "   ✓ Dialog joined the group!"
    
    # 5. Test message from Whitenoise
    echo "6. Whitenoise sends a message..."
    (cd vendor/whitenoise && cargo run --bin whitenoise_runner -- --data-dir "$WN_DIR" --logs-dir "$WN_LOGS" send-message --group-id "$WN_GROUP_ID" --message "Hello from Whitenoise!") > wn_send.txt 2>&1
    
    sleep 5
    
    # 6. Dialog receives
    echo "7. Dialog fetches messages..."
    MSG_OUTPUT=$(DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:10547" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
        cargo run --bin dialog_cli -- fetch-messages --group-id "$WN_GROUP_ID" 2>&1)
    
    if echo "$MSG_OUTPUT" | grep -q "Hello from Whitenoise!"; then
        echo "   ✓ Message received and decrypted!"
        echo ""
        echo "=== REVERSE INTEROPERABILITY SUCCESSFUL! ==="
        echo "Whitenoise can:"
        echo "  - Create groups"
        echo "  - Invite Dialog users"
        echo "  - Send encrypted messages"
        echo "Dialog can:"
        echo "  - Join Whitenoise groups"
        echo "  - Decrypt Whitenoise messages"
    else
        echo "   ✗ Message not found"
        echo "$MSG_OUTPUT"
    fi
else
    echo "   ✗ Dialog didn't join the group"
    echo "$GROUP_OUTPUT"
fi

echo ""
echo "Done!"