#!/bin/bash
set -e

echo "=== Debug Interop Test ==="

# Create temp dirs
DIALOG_DIR=$(mktemp -d)
WN_DIR=$(mktemp -d)
WN_LOGS=$(mktemp -d)

cleanup() {
    echo "Cleaning up..."
    rm -rf "$DIALOG_DIR" "$WN_DIR" "$WN_LOGS" wn_*.txt
}
trap cleanup EXIT

# 1. Create identities
echo "1. Creating Dialog identity..."
DIALOG_SECRET=$(openssl rand -hex 32)
DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:10547" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- publish-keypackages --count 5 >/dev/null 2>&1
DIALOG_PUBKEY=$(DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- get-pubkey 2>&1 | head -1)
echo "Dialog: $DIALOG_PUBKEY"

echo "2. Creating Whitenoise identity..."
(cd vendor/whitenoise && cargo run --bin whitenoise_runner -- --data-dir "$WN_DIR" --logs-dir "$WN_LOGS" create-identity) > wn_create.txt 2>&1
WN_PUBKEY=$(grep "PUBKEY:" wn_create.txt | cut -d: -f2)
echo "Whitenoise: $WN_PUBKEY"

echo "   Waiting for Whitenoise key packages to be published..."
sleep 10

# 2. Create group and invite
echo "3. Dialog creates group..."
GROUP_OUTPUT=$(DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:10547" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- create-group --name "Debug Test" --description "Debug" 2>&1)
DIALOG_GROUP_ID=$(echo "$GROUP_OUTPUT" | grep "Created group:" | awk '{print $3}')
echo "Group: $DIALOG_GROUP_ID"

echo "4. Dialog invites Whitenoise..."
DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:10547" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- add-members --group-id "$DIALOG_GROUP_ID" --members "$WN_PUBKEY" >/dev/null 2>&1

# 3. Multiple checks with increasing delays
for delay in 2 5 10 15; do
    echo "5. Waiting $delay seconds then checking..."
    sleep $delay
    
    echo "   Running list-groups..."
    (cd vendor/whitenoise && cargo run --bin whitenoise_runner -- --data-dir "$WN_DIR" --logs-dir "$WN_LOGS" list-groups) > wn_groups_${delay}.txt 2>&1
    
    if grep -q "GROUP:" wn_groups_${delay}.txt; then
        echo "✓ SUCCESS after $delay seconds!"
        echo "Groups found:"
        grep "GROUP:" wn_groups_${delay}.txt
        break
    else
        echo "   No groups yet. Checking logs..."
        grep -i "giftwrap\|welcome\|process" wn_groups_${delay}.txt | head -5 || true
    fi
done

# Final check
echo "6. Final status:"
if ls wn_groups_*.txt | xargs grep -q "GROUP:"; then
    echo "✓ Whitenoise successfully joined the group!"
else
    echo "✗ Whitenoise never showed the group"
    echo "Last log output:"
    tail -20 wn_groups_15.txt 2>/dev/null || tail -20 wn_groups_10.txt
fi