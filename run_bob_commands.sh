#!/bin/bash
# Bob's commands for testing

BOB_KEY="1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b1c2d3e4f5a6b7c8d9e0f1a2b"
ALICE_PUBKEY="33617fdc816adf66b4f619581d541483b11c35b00bdd9253f156826c244e9c57"
GROUP_ID="cd888de009c10a26e1cf7deacfc34b93"

echo "Bob's Dialog CLI Commands"
echo "========================"
echo ""

case "$1" in
  "new-group")
    echo "Creating new group..."
    DIALOG_RELAY_URLS=ws://localhost:10547 cargo run --bin dialog_cli -- --secret-key $BOB_KEY create-group --name "Fresh Test Chat" --description "New testing dialog conversation"
    ;;
  
  "invite")
    echo "Inviting Alice to group $GROUP_ID..."
    DIALOG_RELAY_URLS=ws://localhost:10547 cargo run --bin dialog_cli -- --secret-key $BOB_KEY invite --group-id $GROUP_ID --pubkey $ALICE_PUBKEY
    ;;
  
  "send")
    shift
    MESSAGE="${@:-Hello from Bob!}"
    echo "Sending message: $MESSAGE"
    DIALOG_RELAY_URLS=ws://localhost:10547 cargo run --bin dialog_cli -- --secret-key $BOB_KEY send-message --group-id $GROUP_ID --message "$MESSAGE"
    ;;
  
  "list")
    echo "Listing Bob's groups..."
    DIALOG_RELAY_URLS=ws://localhost:10547 cargo run --bin dialog_cli -- --secret-key $BOB_KEY list-groups
    ;;
  
  *)
    echo "Usage: $0 {new-group|invite|send [message]|list}"
    echo ""
    echo "Commands:"
    echo "  new-group  - Create a fresh test group"
    echo "  invite     - Invite Alice to the existing group"
    echo "  send       - Send a message (default: 'Hello from Bob!')"
    echo "  list       - List all groups"
    ;;
esac