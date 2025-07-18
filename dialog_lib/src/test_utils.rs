#[cfg(test)]
pub mod test_helpers {
    use crate::unified_store::UnifiedEventStore;
    use nostr_sdk::prelude::*;
    use tempfile::TempDir;
    
    /// Creates a temporary UnifiedEventStore for testing
    pub fn create_test_store() -> (UnifiedEventStore, TempDir, Keys) {
        let keys = Keys::generate();
        let (store, temp_dir) = UnifiedEventStore::new_temp(keys.clone())
            .expect("Failed to create test store");
        (store, temp_dir, keys)
    }
    
    /// Creates a test event with deterministic content
    pub fn create_test_event(content: &str, kind: Kind, keys: &Keys) -> Event {
        EventBuilder::new(kind, content)
            .sign_with_keys(keys)
            .expect("Failed to create test event")
    }
    
    /// Creates a test event with specific tags
    pub fn create_tagged_event(content: &str, kind: Kind, tags: Vec<Tag>, keys: &Keys) -> Event {
        EventBuilder::new(kind, content)
            .tags(tags)
            .sign_with_keys(keys)
            .expect("Failed to create tagged event")
    }
}

// Async test helper
#[cfg(test)]
pub async fn create_test_store(keys: &nostr::Keys) -> crate::UnifiedEventStore {
    let temp_dir = tempfile::TempDir::new().unwrap();
    crate::UnifiedEventStore::new(temp_dir.path(), keys.clone())
        .expect("Failed to create test store")
}

// Simple test event creator for tests
#[cfg(test)]
pub fn create_test_event(id: &str, kind: nostr_sdk::prelude::Kind) -> nostr_sdk::prelude::Event {
    use nostr_sdk::prelude::*;
    let keys = Keys::generate();
    EventBuilder::new(kind, id)
        .sign_with_keys(&keys)
        .expect("Failed to create test event")
}