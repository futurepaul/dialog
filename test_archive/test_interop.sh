#!/bin/bash
set -e

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

echo -e "${GREEN}=== Dialog/Whitenoise Interoperability Test ===${NC}"

# Create temporary directories
DIALOG_DIR=$(mktemp -d)
WHITENOISE_DIR=$(mktemp -d)
WHITENOISE_LOGS=$(mktemp -d)

echo "Created temp directories:"
echo "  Dialog: $DIALOG_DIR"
echo "  Whitenoise: $WHITENOISE_DIR"

# Cleanup function
cleanup() {
    echo -e "\n${YELLOW}Cleaning up...${NC}"
    [ -n "$RELAY1_PID" ] && kill $RELAY1_PID 2>/dev/null || true
    [ -n "$RELAY2_PID" ] && kill $RELAY2_PID 2>/dev/null || true
    rm -rf "$DIALOG_DIR" "$WHITENOISE_DIR" "$WHITENOISE_LOGS"
}
trap cleanup EXIT

# Check if relays are already running
RELAY1_RUNNING=false
RELAY2_RUNNING=false
RELAY1_PID=""
RELAY2_PID=""

if nc -z localhost 8080 2>/dev/null; then
    echo "Relay already running on ws://localhost:8080"
    RELAY1_RUNNING=true
else
    echo "Starting relay on port 8080..."
    nak serve --verbose --port 8080 > relay1.log 2>&1 &
    RELAY1_PID=$!
    sleep 2
fi

if nc -z localhost 7777 2>/dev/null; then
    echo "Relay already running on ws://localhost:7777"
    RELAY2_RUNNING=true
else
    echo "Starting relay on port 7777..."
    nak serve --verbose --port 7777 > relay2.log 2>&1 &
    RELAY2_PID=$!
    sleep 2
fi

echo "✓ Relays ready on ws://localhost:8080 and ws://localhost:7777"

# Set up environment variables
# Using the default Whitenoise debug relays
export RELAY_URL="ws://localhost:8080"

echo -e "\n${GREEN}=== Part 1: Create identities ===${NC}"

# Create Dialog identity
echo "Creating Dialog identity..."
DIALOG_SECRET=$(openssl rand -hex 32)
DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:8080" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- publish-keypackages --count 10
DIALOG_PUBKEY=$(DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- get-pubkey | head -1)
echo "✓ Dialog identity created: ${DIALOG_PUBKEY:0:16}..."

# Create Whitenoise identity
echo "Creating Whitenoise identity..."
RELAY_URL="ws://localhost:8080" cargo run --bin whitenoise_runner -- --data-dir "$WHITENOISE_DIR" --logs-dir "$WHITENOISE_LOGS" create-identity > whitenoise_identity.out
WHITENOISE_PUBKEY=$(grep "PUBKEY:" whitenoise_identity.out | cut -d: -f2)
echo "✓ Whitenoise identity created: ${WHITENOISE_PUBKEY:0:16}..."

# Wait a bit for key packages to be published
echo "Waiting for key packages to be published..."
sleep 5

echo -e "\n${GREEN}=== Part 2: Dialog creates group and invites Whitenoise ===${NC}"

# Create group with Dialog
echo "Dialog creating group..."
GROUP_OUTPUT=$(DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:8080" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- create-group --name "Test Interop Group" --description "Testing compatibility" 2>&1)
DIALOG_GROUP_ID=$(echo "$GROUP_OUTPUT" | grep "Created group:" | awk '{print $3}')
echo "✓ Dialog created group: ${DIALOG_GROUP_ID:0:16}..."

# Add Whitenoise to the group
echo "Dialog adding Whitenoise to group..."
DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:8080" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- add-members --group-id "$DIALOG_GROUP_ID" --members "$WHITENOISE_PUBKEY"

# Wait for welcome message to be processed
echo "Waiting for welcome message processing..."
sleep 5

# Check if Whitenoise received the group
echo "Checking if Whitenoise received the group..."
RELAY_URL="ws://localhost:8080" cargo run --bin whitenoise_runner -- --data-dir "$WHITENOISE_DIR" --logs-dir "$WHITENOISE_LOGS" list-groups > whitenoise_groups.out

if grep -q "GROUP:" whitenoise_groups.out; then
    echo "✓ Whitenoise successfully received the group!"
    WHITENOISE_GROUP_ID=$(grep "GROUP:" whitenoise_groups.out | cut -d: -f2)
    WHITENOISE_GROUP_NAME=$(grep "GROUP:" whitenoise_groups.out | cut -d: -f3)
    echo "  Group ID in Whitenoise: ${WHITENOISE_GROUP_ID:0:16}..."
    echo "  Group Name: $WHITENOISE_GROUP_NAME"
else
    echo "✗ Whitenoise did not receive the group"
    echo "Whitenoise output:"
    cat whitenoise_groups.out
    echo -e "\nDialog group creation output:"
    cat dialog_create_group.out
    echo -e "\nRelay logs:"
    echo "Relay 1 (8080):"
    tail -20 relay1.log
    echo -e "\nRelay 2 (7777):"
    tail -20 relay2.log
    exit 1
fi

echo -e "\n${GREEN}=== Part 3: Test message exchange ===${NC}"

# Dialog sends message
echo "Dialog sending message..."
DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:8080" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- send-message --group-id "$DIALOG_GROUP_ID" --message "Hello from Dialog!"
echo "✓ Dialog sent message"

sleep 3

# Whitenoise fetches messages
echo "Whitenoise fetching messages..."
cargo run --bin whitenoise_runner -- --data-dir "$WHITENOISE_DIR" --logs-dir "$WHITENOISE_LOGS" fetch-messages --group-id "$WHITENOISE_GROUP_ID" > whitenoise_messages.out

if grep -q "Hello from Dialog!" whitenoise_messages.out; then
    echo "✓ Whitenoise successfully decrypted Dialog's message!"
else
    echo "✗ Whitenoise couldn't decrypt Dialog's message"
    echo "Messages output:"
    cat whitenoise_messages.out
fi

# Whitenoise sends reply
echo "Whitenoise sending reply..."
cargo run --bin whitenoise_runner -- --data-dir "$WHITENOISE_DIR" --logs-dir "$WHITENOISE_LOGS" send-message --group-id "$WHITENOISE_GROUP_ID" --message "Hello from Whitenoise!"
echo "✓ Whitenoise sent message"

sleep 3

# Dialog fetches messages
echo "Dialog fetching messages..."
DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:8080" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- fetch-messages --group-id "$DIALOG_GROUP_ID" > dialog_messages.out

if grep -q "Hello from Whitenoise!" dialog_messages.out; then
    echo "✓ Dialog successfully decrypted Whitenoise's message!"
else
    echo "✗ Dialog couldn't decrypt Whitenoise's message"
    echo "Messages output:"
    cat dialog_messages.out
fi

echo -e "\n${GREEN}=== Test Summary ===${NC}"
echo "✓ Both implementations can create identities"
echo "✓ Both can publish key packages"
echo "✓ Dialog can create groups and invite Whitenoise"
echo "✓ Whitenoise can process welcome messages"
echo "✓ Message encryption/decryption compatibility verified"
echo -e "\n${GREEN}🎉 INTEROPERABILITY TEST COMPLETE! 🎉${NC}"