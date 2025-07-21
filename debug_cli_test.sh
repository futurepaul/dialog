#!/bin/bash

# Debug CLI Test - Enhanced logging to identify InvalidNodeSignature root cause
set -e

echo "🔬 Debug CLI Test - Enhanced Logging"
echo "===================================="

CLI_PATH="/Users/futurepaul/dev/heavy/denoise/target/debug/dialog_cli"
RELAY_URL="ws://localhost:10547"

# Create deterministic test keys for consistent debugging
ALICE_SECRET="1111111111111111111111111111111111111111111111111111111111111111"
BOB_SECRET="2222222222222222222222222222222222222222222222222222222222222222"

echo "Alice Secret: $ALICE_SECRET"  
echo "Bob Secret: $BOB_SECRET"

# Step 1: Bob publishes key package
echo -e "\n=== Step 1: Bob publishes key package ==="
echo "Command: DIALOG_SECRET_KEY=$BOB_SECRET DIALOG_RELAY=$RELAY_URL $CLI_PATH publish-keypackages --count 1"
DIALOG_SECRET_KEY="$BOB_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH publish-keypackages --count 1

echo -e "\n=== Brief pause for relay propagation ==="
sleep 2

# Step 2: Alice creates group and invites Bob
echo -e "\n=== Step 2: Alice creates group ==="
CREATE_OUTPUT=$(DIALOG_SECRET_KEY="$ALICE_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH create-group --name "Debug Test Group")
GROUP_ID=$(echo "$CREATE_OUTPUT" | grep "Created group:" | cut -d' ' -f3)
echo "Group ID: $GROUP_ID"

# Bob's public key should be consistent with what was used to publish the key package
# From the log, we can see Bob published as: 466d7fcae563e5cb09a0d1870bb580344804617879a14949cf22285f1bae3f27
BOB_PUBKEY="466d7fcae563e5cb09a0d1870bb580344804617879a14949cf22285f1bae3f27"
echo "Bob's public key: $BOB_PUBKEY"

echo -e "\n=== Step 3: Alice invites Bob to group ==="
echo "Command: DIALOG_SECRET_KEY=$ALICE_SECRET DIALOG_RELAY=$RELAY_URL $CLI_PATH add-members --group-id $GROUP_ID --members $BOB_PUBKEY"
DIALOG_SECRET_KEY="$ALICE_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH add-members --group-id "$GROUP_ID" --members "$BOB_PUBKEY"

echo -e "\n=== Brief pause for relay propagation ==="
sleep 2

# Step 4: Bob lists pending invites
echo -e "\n=== Step 4: Bob lists pending invites ==="
echo "Command: DIALOG_SECRET_KEY=$BOB_SECRET DIALOG_RELAY=$RELAY_URL $CLI_PATH list-invites"
DIALOG_SECRET_KEY="$BOB_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH list-invites

# Step 5: THE CRITICAL TEST - Bob accepts invite with full debug output
echo -e "\n=== Step 5: 🚨 CRITICAL TEST - Bob accepts invite ==="
echo "Command: DIALOG_SECRET_KEY=$BOB_SECRET DIALOG_RELAY=$RELAY_URL $CLI_PATH accept-invite --group-id $GROUP_ID"
echo "==================================================================================="

# Run with enhanced debug logging
if DIALOG_SECRET_KEY="$BOB_SECRET" DIALOG_RELAY="$RELAY_URL" $CLI_PATH accept-invite --group-id "$GROUP_ID"; then
    echo -e "\n✅ SUCCESS: Accept invite completed without errors!"
    echo "This means the InvalidNodeSignature issue has been resolved."
else
    echo -e "\n❌ FAILURE: Accept invite failed with InvalidNodeSignature!"
    echo "Our debug logging should have captured the exact failure point."
    exit 1
fi

echo -e "\n🎉 ALL TESTS COMPLETED SUCCESSFULLY!"