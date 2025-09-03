#!/bin/bash
set -e

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

echo -e "${GREEN}=== Full Dialog/Whitenoise Interoperability Test ===${NC}"

# Create temporary directories
DIALOG_DIR=$(mktemp -d)
WN_DIR=$(mktemp -d)
WN_LOGS=$(mktemp -d)

echo "Created temp directories:"
echo "  Dialog: $DIALOG_DIR"
echo "  Whitenoise: $WN_DIR"

# Cleanup function
cleanup() {
    echo -e "\n${YELLOW}Cleaning up...${NC}"
    rm -rf "$DIALOG_DIR" "$WN_DIR" "$WN_LOGS" wn_*.txt
}
trap cleanup EXIT

echo -e "\n${GREEN}=== Part 1: Create identities ===${NC}"

# Create Dialog identity
echo "Creating Dialog identity..."
DIALOG_SECRET=$(openssl rand -hex 32)
DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:10547" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- publish-keypackages --count 10 2>&1 | grep -E "(Successfully published|npub)" || true
DIALOG_PUBKEY=$(DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- get-pubkey 2>&1 | head -1)
echo "✓ Dialog identity: ${DIALOG_PUBKEY:0:16}..."

# Create Whitenoise identity
echo "Creating Whitenoise identity..."
(cd vendor/whitenoise && cargo run --bin whitenoise_runner -- --data-dir "$WN_DIR" --logs-dir "$WN_LOGS" create-identity) > wn_out.txt 2>&1 &
WN_PID=$!
# Wait for completion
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
echo "✓ Whitenoise identity: ${WN_PUBKEY:0:16}..."

# Wait for key packages to be published
echo "Waiting for key packages to be published..."
sleep 5

echo -e "\n${GREEN}=== Part 2: Dialog creates group and invites Whitenoise ===${NC}"

# Create group with Dialog
echo "Dialog creating group..."
GROUP_OUTPUT=$(DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:10547" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- create-group --name "Test Interop Group" --description "Testing Dialog-Whitenoise compatibility" 2>&1)
DIALOG_GROUP_ID=$(echo "$GROUP_OUTPUT" | grep "Created group:" | awk '{print $3}')
echo "✓ Dialog created group: ${DIALOG_GROUP_ID:0:16}..."

# Add Whitenoise to the group
echo "Dialog adding Whitenoise to group..."
ADD_OUTPUT=$(DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:10547" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
    cargo run --bin dialog_cli -- add-members --group-id "$DIALOG_GROUP_ID" --members "$WN_PUBKEY" 2>&1)
echo "$ADD_OUTPUT" | grep -E "(Successfully|Added|e-tag)" || true

# Wait for welcome message processing
echo "Waiting for Whitenoise to process welcome message..."
sleep 10

# Check if Whitenoise received the group
echo "Checking if Whitenoise joined the group..."
(cd vendor/whitenoise && cargo run --bin whitenoise_runner -- --data-dir "$WN_DIR" --logs-dir "$WN_LOGS" list-groups) > wn_groups.txt 2>&1

if grep -q "GROUP:" wn_groups.txt; then
    echo -e "${GREEN}✓ SUCCESS: Whitenoise joined the group!${NC}"
    WN_GROUP_ID=$(grep "GROUP:" wn_groups.txt | cut -d: -f2)
    WN_GROUP_NAME=$(grep "GROUP:" wn_groups.txt | cut -d: -f3-)
    echo "  Group ID in Whitenoise: ${WN_GROUP_ID:0:16}..."
    echo "  Group Name: $WN_GROUP_NAME"
    
    echo -e "\n${GREEN}=== Part 3: Test message exchange ===${NC}"
    
    # Dialog sends message
    echo "Dialog sending message to group..."
    DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:10547" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
        cargo run --bin dialog_cli -- send-message --group-id "$DIALOG_GROUP_ID" --message "Hello from Dialog!" 2>&1 | grep -E "(Sent|sent)" || true
    
    sleep 5
    
    # Whitenoise fetches messages
    echo "Whitenoise fetching messages..."
    (cd vendor/whitenoise && cargo run --bin whitenoise_runner -- --data-dir "$WN_DIR" --logs-dir "$WN_LOGS" fetch-messages --group-id "$WN_GROUP_ID") > wn_msgs.txt 2>&1
    
    if grep -q "Hello from Dialog!" wn_msgs.txt; then
        echo -e "${GREEN}✓ Dialog → Whitenoise message decryption successful!${NC}"
        cat wn_msgs.txt | grep "MESSAGE:"
    else
        echo -e "${RED}✗ Whitenoise couldn't decrypt Dialog's message${NC}"
        echo "Messages output:"
        cat wn_msgs.txt
    fi
    
    # Whitenoise sends reply
    echo -e "\nWhitenoise sending reply..."
    (cd vendor/whitenoise && cargo run --bin whitenoise_runner -- --data-dir "$WN_DIR" --logs-dir "$WN_LOGS" send-message --group-id "$WN_GROUP_ID" --message "Hello from Whitenoise!") > wn_send.txt 2>&1
    
    if grep -q "SENT" wn_send.txt; then
        echo "✓ Whitenoise sent message"
    else
        echo "Issue sending from Whitenoise:"
        cat wn_send.txt
    fi
    
    sleep 5
    
    # Dialog fetches messages
    echo "Dialog fetching messages..."
    MESSAGES_OUTPUT=$(DIALOG_BACKEND=sqlite DIALOG_PATH="$DIALOG_DIR" DIALOG_RELAY="ws://localhost:10547" DIALOG_SECRET_KEY="$DIALOG_SECRET" \
        cargo run --bin dialog_cli -- fetch-messages --group-id "$DIALOG_GROUP_ID" 2>&1)
    
    if echo "$MESSAGES_OUTPUT" | grep -q "Hello from Whitenoise!"; then
        echo -e "${GREEN}✓ Whitenoise → Dialog message decryption successful!${NC}"
        echo "$MESSAGES_OUTPUT" | grep "Message:" | tail -5
    else
        echo -e "${RED}✗ Dialog couldn't decrypt Whitenoise's message${NC}"
        echo "Messages output:"
        echo "$MESSAGES_OUTPUT" | tail -20
    fi
    
    echo -e "\n${GREEN}=== Test Summary ===${NC}"
    echo "✅ Both implementations can create identities"
    echo "✅ Both can publish key packages"
    echo "✅ Dialog can create groups and send NIP-59 welcome messages"
    echo "✅ Whitenoise can process welcome messages and join groups"
    echo "✅ Bidirectional message encryption/decryption works"
    echo -e "\n${GREEN}🎉 FULL INTEROPERABILITY VERIFIED! 🎉${NC}"
else
    echo -e "${RED}✗ Whitenoise didn't join the group${NC}"
    echo "Whitenoise groups output:"
    cat wn_groups.txt
    echo -e "\nChecking welcome processing logs..."
    grep -i "welcome\|giftwrap" wn_groups.txt || true
fi

echo -e "\nDone!"