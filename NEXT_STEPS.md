# Next Steps: Welcome Message Publishing

## Current Issue
When adding members to a group, the welcome messages are generated but not sent. The `add_members` function returns an `UpdateGroupResult` containing:
- `welcome_messages`: Vec<(PublicKey, Vec<u8>)> - Welcome messages for each new member
- `commit_message`: The MLS commit message
- `new_state`: Updated group state

Currently, we're ignoring these welcome messages, which means invited members won't receive their invitations!

## What Should Happen
1. `add_members` returns welcome messages
2. Each welcome message should be gift-wrapped (NIP-59) for the recipient
3. The gift-wrapped event should be published to the relay
4. Recipients can then fetch and process their invites

## Code that needs to be added
In `dialog_lib/src/lib.rs::add_members_to_group()`:
```rust
// Add members using MLS service
let result = self.mls_service.add_members(group_id, members_with_kp).await?;

// Send welcome messages as gift-wrapped invites
for (recipient_pubkey, welcome_data) in result.welcome_messages {
    // Create gift-wrapped invite event
    // Publish to relay
}
```

## Reference Implementation
The `unified_service.rs` shows how welcome events are handled during group creation:
```rust
// Store and send welcome events
for event in welcome_events {
    self.store.store_event(event.clone()).await?;
    self.client.send_event(&event).await?;
}
```

## Temporary Workaround
For now, members are successfully added to the group, but they won't receive notifications. The group creator can manually inform them of the group ID.