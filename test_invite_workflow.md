# Test Invite Workflow

## Steps to test the new group creation and invite workflow:

1. Start the nostr relay:
   ```bash
   nak serve --verbose
   ```

2. In one terminal, run Alice's TUI:
   ```bash
   ./run_alice_tui.sh
   ```

3. In another terminal, run Bob's TUI:
   ```bash
   ./run_bob_tui.sh
   ```

4. In Alice's TUI:
   - `/connect` to connect to the relay
   - `/keypackage` to publish key packages
   - `/add <bob's pubkey>` to add Bob as a contact
   - `/create test` to create a new group called "test"
   - The group should be created empty and you'll be auto-switched to it
   - `/invite` to open interactive selection, or `/invite <bob's name>` to directly invite Bob

5. In Bob's TUI:
   - `/connect` to connect to the relay
   - `/keypackage` to publish key packages
   - `/invites` to check for pending invitations
   - Accept the invitation if received

## Expected Behavior:
- Groups are created empty without member selection
- `/invite` command works within an active group
- Can invite by contact name or pubkey
- Interactive selection mode available with just `/invite`

## Notes:
- Make sure both users have published key packages before inviting
- The group ID should be properly decoded from hex when adding members