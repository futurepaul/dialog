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

# Generate keys
ALICE_SECRET=$(openssl rand -hex 32)
BOB_SECRET=$(openssl rand -hex 32)

echo "🔑 Alice secret: $ALICE_SECRET"
echo "🔑 Bob secret: $BOB_SECRET"

# Get identities
ALICE_IDENTITY=$(echo "$ALICE_SECRET" | nostr-cli-gw derive-pubkey)
BOB_IDENTITY=$(echo "$BOB_SECRET" | nostr-cli-gw derive-pubkey)

echo "👤 Alice: $ALICE_IDENTITY"
echo "👤 Bob: $BOB_IDENTITY"

# Publish key packages
echo "📦 Publishing key packages..."
DIALOG_PATH=/tmp/alice_dialog DIALOG_SECRET_KEY="$ALICE_SECRET" timeout 30 cargo run --bin dialog_cli -- publish-keypackages 3
DIALOG_PATH=/tmp/bob_dialog DIALOG_SECRET_KEY="$BOB_SECRET" timeout 30 cargo run --bin dialog_cli -- publish-keypackages 3

# Create group
echo "👥 Creating group..."
GROUP_OUTPUT=$(DIALOG_PATH=/tmp/alice_dialog DIALOG_SECRET_KEY="$ALICE_SECRET" timeout 30 cargo run --bin dialog_cli -- create-group --name "Sig Test Group")
GROUP_ID=$(echo "$GROUP_OUTPUT" | grep "Created group:" | awk '{print $3}')
echo "📋 Group ID: $GROUP_ID"

# Add member
echo "➕ Adding Bob to group..."
DIALOG_PATH=/tmp/alice_dialog DIALOG_SECRET_KEY="$ALICE_SECRET" timeout 30 cargo run --bin dialog_cli -- add-members --group-id "$GROUP_ID" --members "$BOB_IDENTITY"

# Accept invite
echo "✅ Bob accepting invite..."
DIALOG_PATH=/tmp/bob_dialog DIALOG_SECRET_KEY="$BOB_SECRET" timeout 30 cargo run --bin dialog_cli -- accept-invite --group-id "$GROUP_ID"

# The critical test: Alice sends a message (should use group's signature keypair)
echo "💬 Alice sending message with signature keypair continuity..."
SEND_RESULT=$(DIALOG_PATH=/tmp/alice_dialog DIALOG_SECRET_KEY="$ALICE_SECRET" timeout 30 cargo run --bin dialog_cli -- send-message --group-id "$GROUP_ID" --message "Testing signature keypair continuity!" 2>&1)
echo "📤 Send result: $SEND_RESULT"

# Wait for propagation
sleep 2

# Bob fetches messages (should decrypt successfully)
echo "📥 Bob fetching messages..."
FETCH_RESULT=$(DIALOG_PATH /tmp/bob_dialog DIALOG_SECRET_KEY="$BOB_SECRET" timeout 30 cargo run --bin dialog_cli -- fetch-messages --group-id "$GROUP_ID" 2>&1)
echo "📥 Fetch result: $FETCH_RESULT"

# Check for success indicators
if echo "$FETCH_RESULT" | grep -q "Testing signature keypair continuity"; then
    echo "✅ SUCCESS: Message decrypted successfully!"
    echo "✅ Signature keypair continuity is working!"
else
    echo "❌ FAILED: Message not found or decryption failed"
    echo "❌ Signature keypair continuity still has issues"
fi

# Check for signature verification errors
if echo "$FETCH_RESULT" | grep -q "InvalidSignature\|signature verification failed"; then
    echo "❌ SIGNATURE ERROR: Still using wrong keypair"
else
    echo "✅ NO SIGNATURE ERRORS: Keypair continuity working"
fi

# Cleanup
kill $RELAY_PID || true
echo "🧹 Test complete"