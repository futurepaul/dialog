# Next Steps: Welcome Message Publishing

## ✅ COMPLETED
The welcome message publishing feature has been implemented! When adding members to a group, the system now:
1. Fetches the `UpdateGroupResult` from the MLS service containing welcome messages
2. Gift-wraps each welcome message using NIP-59 for the recipient
3. Publishes the gift-wrapped events to the relay
4. Also publishes the commit message to notify existing group members

## Implementation Details
The implementation in `dialog_lib/src/lib.rs::add_members_to_group()`:
- Fetches group metadata (name, member count) to include in the welcome message
- Creates a rumor event with KIND_MLS_WELCOME containing the welcome data
- Tags the rumor with group ID, group name, and member count
- Gift-wraps the rumor for each recipient using their public key
- Sends both the gift-wrapped welcomes and the group commit message

## How It Works
1. New members receive gift-wrapped invites that only they can decrypt
2. The invite contains all necessary information to join the group
3. Recipients can use `list_pending_invites()` to see their invites
4. They can then `accept_invite()` to join the group

## Testing
To test the invite functionality:
1. Create a group with one member
2. Add another member using `add_members_to_group()`
3. The invited member should see the invite in their pending invites list
4. They can accept the invite to join the group