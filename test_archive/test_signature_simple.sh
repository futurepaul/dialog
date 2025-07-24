#!/bin/bash
set -e

echo "🧪 Testing signature keypair continuity fix..."

# Cleanup
rm -rf /tmp/alice_dialog /tmp/bob_dialog
pkill -f "nak serve" || true

# Start relay  
echo "🔌 Starting local nostr relay..."
nak serve --verbose &
RELAY_PID=$!
sleep 2

# Generate keys (same format as speedrun test)
ALICE_SECRET=$(openssl rand -hex 32)
BOB_SECRET=$(openssl rand -hex 32)

# Create Alice first to get her identity
mkdir -p /tmp/alice_dialog
echo "$ALICE_SECRET" > /tmp/alice_dialog/secret
ALICE_IDENTITY=$(DIALOG_PATH=/tmp/alice_dialog DIALOG_SECRET_KEY="$ALICE_SECRET" timeout 20 cargo run --bin dialog_cli -- publish-keypackages 1 2>&1 | grep "Publishing as:" | awk '{print $3}')

# Create Bob to get his identity  
mkdir -p /tmp/bob_dialog
echo "$BOB_SECRET" > /tmp/bob_dialog/secret
BOB_IDENTITY=$(DIALOG_PATH=/tmp/bob_dialog DIALOG_SECRET_KEY="$BOB_SECRET" timeout 20 cargo run --bin dialog_cli -- publish-keypackages 1 2>&1 | grep "Publishing as:" | awk '{print $3}')

echo "👤 Alice: $ALICE_IDENTITY"
echo "👤 Bob: $BOB_IDENTITY"

# Create group
echo "👥 Creating group..."
GROUP_OUTPUT=$(DIALOG_PATH=/tmp/alice_dialog DIALOG_SECRET_KEY="$ALICE_SECRET" timeout 20 cargo run --bin dialog_cli -- create-group --name "Sig Test Group" 2>&1)
GROUP_ID=$(echo "$GROUP_OUTPUT" | grep "Created group:" | awk '{print $3}')
echo "📋 Group ID: $GROUP_ID"

if [ -z "$GROUP_ID" ]; then
    echo "❌ Failed to create group"
    kill $RELAY_PID || true
    exit 1
fi

# Add member
echo "➕ Adding Bob to group..."
DIALOG_PATH=/tmp/alice_dialog DIALOG_SECRET_KEY="$ALICE_SECRET" timeout 20 cargo run --bin dialog_cli -- add-members --group-id "$GROUP_ID" --members "$BOB_IDENTITY"

# Accept invite
echo "✅ Bob accepting invite..."
DIALOG_PATH=/tmp/bob_dialog DIALOG_SECRET_KEY="$BOB_SECRET" timeout 20 cargo run --bin dialog_cli -- accept-invite --group-id "$GROUP_ID"

# The critical test: Alice sends a message (should use group's signature keypair)
echo "💬 Alice sending message with signature keypair continuity..."
SEND_RESULT=$(DIALOG_PATH=/tmp/alice_dialog DIALOG_SECRET_KEY="$ALICE_SECRET" timeout 20 cargo run --bin dialog_cli -- send-message --group-id "$GROUP_ID" --message "Testing signature keypair continuity!" 2>&1)
echo "📤 Send completed"

# Wait for propagation
sleep 2

# Bob fetches messages (should decrypt successfully)
echo "📥 Bob fetching messages..."
FETCH_RESULT=$(DIALOG_PATH=/tmp/bob_dialog DIALOG_SECRET_KEY="$BOB_SECRET" timeout 20 cargo run --bin dialog_cli -- fetch-messages --group-id "$GROUP_ID" 2>&1)

# Check for success indicators
if echo "$FETCH_RESULT" | grep -q "Testing signature keypair continuity"; then
    echo "✅ SUCCESS: Message decrypted successfully!"
    echo "✅ Signature keypair continuity is working!"
    SUCCESS=true
else
    echo "❌ FAILED: Message not found or decryption failed"
    SUCCESS=false
fi

# Check for signature verification errors
if echo "$FETCH_RESULT" | grep -q "InvalidSignature\|signature verification failed"; then
    echo "❌ SIGNATURE ERROR: Still using wrong keypair"
    SUCCESS=false
else
    echo "✅ NO SIGNATURE ERRORS: Keypair continuity working"
fi

echo ""
echo "📋 Full fetch result:"
echo "$FETCH_RESULT"

# Cleanup
kill $RELAY_PID || true

if [ "$SUCCESS" = true ]; then
    echo "🎉 Test PASSED: Signature keypair continuity is working!"
else
    echo "💥 Test FAILED: Signature keypair continuity needs more work"
fi