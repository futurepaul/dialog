# Nostr SDK API Changes Reference

This document lists the API changes encountered when updating from an older version of nostr-sdk to the current version.

## Event Field Access
**Old**: Method calls
```rust
event.kind()
event.pubkey()
event.tags()
event.created_at()
```

**New**: Direct field access
```rust
event.kind
event.pubkey
event.tags
event.created_at
```

## Client Construction
**Old**: Accepts reference
```rust
let client = Client::new(&keys);
```

**New**: Takes ownership (use clone)
```rust
let client = Client::new(keys.clone());
```

## Event Sending
**Old**: Takes ownership
```rust
client.send_event(event).await
```

**New**: Takes reference
```rust
client.send_event(&event).await
```

## Subscriptions
**Old**: Multiple filters
```rust
client.subscribe(vec![filter1, filter2], None).await
```

**New**: Single filter, returns Output wrapper
```rust
let output = client.subscribe(filter, None).await?;
let subscription_id = output.val;
```

## Event Fetching
**Old**: get_events_of method
```rust
client.get_events_of(vec![filter], None).await
```

**New**: fetch_events method
```rust
client.fetch_events(filter, Duration::from_secs(5)).await
```

## Disconnect
**Old**: Returns Result
```rust
client.disconnect().await?
```

**New**: Returns unit
```rust
client.disconnect().await;
```

## Tag Comparisons
**Old**: Direct enum comparison
```rust
tag.as_standardized() == Some(TagStandard::Hashtag)
```

**New**: Use matches! for tuple variants
```rust
matches!(tag.as_standardized(), Some(TagStandard::Hashtag(_)))
```

## Error Types
**Old**: String errors
```rust
DialogError::NostrSdk(e.to_string())
```

**New**: Proper error types
```rust
DialogError::NostrSdk(e)  // for client errors
DialogError::NostrSdk(nostr_sdk::client::Error::EventBuilder(e))  // for builder errors
```

## Timestamps
**Old**: as_i64()
```rust
event.created_at.as_i64()
```

**New**: as_u64() (cast if needed)
```rust
event.created_at.as_u64()
event.created_at.as_u64() as i64  // if i64 required
```

## General Error Handling
**Old**: String in General error
```rust
DialogError::General(e.to_string())
```

**New**: Box<dyn Error>
```rust
DialogError::General(e.to_string().into())
```