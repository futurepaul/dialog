# BETTER_FETCH.md - Comprehensive Message Handling Plan

## Current Problem

The TUI and CLI message fetching has several issues:
1. **Missing own messages**: When we send messages, they're not stored locally so `/fetch` doesn't show them
2. **No message interleaving**: Messages aren't properly sorted/merged chronologically  
3. **No live updates**: TUI doesn't have real-time message subscription like modern chat apps
4. **Inconsistent storage**: CLI and TUI might see different message histories

## Root Cause Analysis

### Issue 1: Own Messages Not Stored
Currently when we send a message:
1. `dialog_lib.send_message()` encrypts and publishes to relay
2. **MISSING**: We don't store our own sent message locally 
3. Later `/fetch` only finds messages from OTHER people
4. Result: Incomplete conversation history

### Issue 2: No Proper Message Merging  
Current fetch logic:
1. Gets local events from storage
2. Gets remote events from relay
3. **MISSING**: Doesn't properly merge/sort by timestamp
4. **MISSING**: Doesn't handle duplicate detection properly

### Issue 3: No Live Updates in TUI
Current TUI behavior:
1. User manually types `/fetch` to see new messages
2. No automatic subscription to new messages
3. **MISSING**: Real-time chat experience

## Solution Architecture

### Phase 1: Store Own Messages ⚡ CRITICAL
When sending messages, we need to store them locally immediately.

#### 1.1 Update `send_message()` Logic
```rust
// Current flow:
send_message(group_id, text) -> publish_to_relay()

// New flow:  
send_message(group_id, text) -> {
    1. encrypt_message()
    2. publish_to_relay() 
    3. store_own_message_locally() // NEW!
    4. return message_id
}
```

#### 1.2 Local Message Storage Format
Store our own messages in the same format as received messages:
```rust
pub struct LocalMessage {
    pub sender: PublicKey,     // Our own pubkey
    pub content: String,       // Plaintext content
    pub timestamp: i64,        // When we sent it
    pub group_id: Vec<u8>,     // MLS group ID
    pub nostr_event_id: Option<String>, // Event ID from relay
}
```

#### 1.3 Storage Location
Add to existing `UnifiedEventStore`:
- Table: `local_messages`
- Indexed by: `(group_id, timestamp)` 
- Include our messages alongside fetched ones

### Phase 2: Better Message Fetching 🔄 HIGH PRIORITY

#### 2.1 Unified Message Query
Replace separate local/remote queries with unified approach:

```rust
pub async fn fetch_all_messages(&self, group_id: &[u8]) -> Result<Vec<Message>> {
    let mut all_messages = Vec::new();
    
    // 1. Get our own sent messages
    let own_messages = self.store.get_local_messages(group_id).await?;
    all_messages.extend(own_messages);
    
    // 2. Get messages from others (local storage)  
    let received_messages = self.store.get_received_messages(group_id).await?;
    all_messages.extend(received_messages);
    
    // 3. Get messages from relay (if connected)
    if self.is_connected() {
        let relay_messages = self.fetch_from_relay(group_id).await?;
        // Store relay messages locally for offline access
        for msg in &relay_messages {
            self.store.store_received_message(msg).await?;
        }
        all_messages.extend(relay_messages);
    }
    
    // 4. Deduplicate and sort
    self.dedupe_and_sort_messages(all_messages)
}
```

#### 2.2 Smart Deduplication
Handle edge cases properly:
- Same message from local storage + relay = dedupe by event_id
- Our own message from send + relay echo = dedupe by timestamp + content
- Out-of-order delivery = sort by timestamp, not arrival order

#### 2.3 Timestamp Consistency  
Use consistent timestamps:
- **Sent messages**: Use system time when we send
- **Received messages**: Use Nostr event `created_at` field
- **Sort key**: Always use original creation time, not processing time

### Phase 3: Real-time TUI Subscriptions 🚀 MEDIUM PRIORITY

#### 3.1 Group-Specific Subscriptions
When user switches to a conversation in TUI:

```rust
impl App {
    pub async fn switch_to_conversation(&mut self, group_id: String) {
        // Cancel any existing subscription
        self.cancel_current_subscription().await;
        
        // Start subscription for this specific group
        let (tx, rx) = tokio::sync::mpsc::channel(100);
        let subscription_id = self.dialog_lib
            .subscribe_to_group_messages(&group_id, tx)
            .await?;
            
        self.active_subscription = Some((subscription_id, rx));
        self.active_conversation = Some(group_id);
        
        // Initial fetch of message history
        self.fetch_conversation_history().await;
    }
}
```

#### 3.2 Subscription Implementation
Add to `DialogLib`:

```rust
impl DialogLib {
    pub async fn subscribe_to_group_messages(
        &self, 
        group_id: &str,
        message_tx: tokio::sync::mpsc::Sender<Message>
    ) -> Result<SubscriptionId> {
        
        // Convert Nostr group ID to filter
        let filter = Filter::new()
            .kinds(vec![event_kinds::MLS_GROUP_MESSAGE])
            .hashtag(group_id) // h-tag filter for this group
            .since(Timestamp::now()); // Only new messages
            
        // Subscribe to relay
        let subscription_id = self.client.subscribe(vec![filter]).await?;
        
        // Spawn background task to process incoming events
        let client = self.client.clone();
        let mls_service = self.mls_service.clone();
        let group_id_bytes = hex::decode(group_id)?;
        
        tokio::spawn(async move {
            let mut notifications = client.notifications();
            while let Ok(notification) = notifications.recv().await {
                if let RelayPoolNotification::Event { event, .. } = notification {
                    // Decrypt and forward to TUI
                    if let Ok(message) = decrypt_and_parse_message(&mls_service, &group_id_bytes, event).await {
                        let _ = message_tx.send(message).await;
                    }
                }
            }
        });
        
        Ok(subscription_id)
    }
}
```

#### 3.3 TUI Message Processing Loop
Update TUI's main loop:

```rust
// In run_app():
loop {
    // Check for new messages from subscription
    if let Some((_, rx)) = &mut app.active_subscription {
        while let Ok(message) = rx.try_recv() {
            app.add_live_message(message);
            app.scroll_to_bottom(); // Auto-scroll to new messages
        }
    }
    
    // ... rest of TUI event handling
}
```

### Phase 4: Message Display Improvements 📱 LOW PRIORITY

#### 4.1 Better Message Formatting
```rust
pub fn format_message(&self, message: &Message, own_pubkey: &PublicKey) -> String {
    let timestamp = format_timestamp(message.timestamp);
    let sender_name = if message.sender == *own_pubkey {
        "You".to_string()
    } else {
        self.get_contact_name(&message.sender)
            .unwrap_or_else(|| truncate_pubkey(&message.sender))
    };
    
    format!("{} {}: {}", timestamp, sender_name, message.content)
}
```

#### 4.2 Message Threading
- Show conversation flow clearly
- Handle out-of-order delivery gracefully
- Visual indicators for message status (sent/delivered/failed)

## Implementation Plan

### Priority 1: Store Own Messages (Phase 1) 
**Goal**: Fix the immediate issue where `/fetch` doesn't show sent messages

1. **Update `send_message()`** to store locally after sending
2. **Update `fetch_messages()`** to include own messages  
3. **Test**: Send message in CLI, `/fetch` in TUI should show it

### Priority 2: Better Fetching (Phase 2)
**Goal**: Proper chronological message ordering

1. **Unified query logic** that combines all message sources
2. **Smart deduplication** handling edge cases
3. **Timestamp-based sorting** for proper conversation flow  
4. **Test**: Mixed conversation should show proper timeline

### Priority 3: Live Updates (Phase 3)  
**Goal**: Real-time chat experience in TUI

1. **Group-specific subscriptions** when switching conversations
2. **Background message processing** with async channels
3. **Auto-scroll and notifications** for new messages
4. **Test**: Send message from CLI, see it appear live in TUI

### Priority 4: Polish (Phase 4)
**Goal**: Professional chat UX

1. **Better message formatting** and sender identification
2. **Message status indicators** and error handling  
3. **Performance optimizations** for large conversations

## Success Criteria

✅ **Complete Conversation History**: `/fetch` shows ALL messages including own  
✅ **Chronological Order**: Messages appear in proper timeline regardless of source  
✅ **Live Updates**: TUI shows new messages immediately without manual `/fetch`  
✅ **Offline/Online Consistency**: Same message history whether connected or not  
✅ **Performance**: Fast message loading even with large conversation history  

## Technical Details

### Database Schema Changes
```sql
-- Add table for our own sent messages
CREATE TABLE local_messages (
    id INTEGER PRIMARY KEY,
    group_id BLOB NOT NULL,
    sender_pubkey TEXT NOT NULL, 
    content TEXT NOT NULL,
    timestamp INTEGER NOT NULL,
    nostr_event_id TEXT,
    UNIQUE(group_id, timestamp, content)
);

-- Index for efficient queries
CREATE INDEX idx_local_messages_group_time ON local_messages(group_id, timestamp);
```

### API Changes
```rust
// Add to DialogLib
impl DialogLib {
    pub async fn send_message(&self, group_id: &[u8], content: &str) -> Result<EventId>;
    pub async fn fetch_all_messages(&self, group_id: &[u8]) -> Result<Vec<Message>>;
    pub async fn subscribe_to_group_messages(&self, group_id: &str, tx: MessageSender) -> Result<SubscriptionId>;
}

// Add to UnifiedEventStore  
impl UnifiedEventStore {
    pub async fn store_local_message(&self, message: LocalMessage) -> Result<()>;
    pub async fn get_local_messages(&self, group_id: &[u8]) -> Result<Vec<Message>>;
}
```

This plan will transform the messaging experience from a basic "fetch on demand" system to a modern real-time chat experience that properly handles message history and live updates.