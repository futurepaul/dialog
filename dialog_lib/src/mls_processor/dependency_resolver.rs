//! Event dependency resolution for MLS processing
//! 
//! This module handles sorting events by their processing dependencies
//! and identifying missing dependencies that need to be fetched.

use nostr_sdk::prelude::*;
use std::collections::{HashMap, HashSet};

use crate::unified_store::{UnifiedEventStore, MlsStateType};

/// Sorts events by processing order and identifies missing dependencies
pub struct DependencyResolver;

impl DependencyResolver {
    /// Sort events by processing order based on dependencies
    /// 
    /// The order is:
    /// 1. KeyPackage - Published key packages for users
    /// 2. Welcome - Group invitations containing initial state
    /// 3. GiftWrap - Encrypted direct messages (may contain welcomes)
    /// 4. GroupMessage - Regular group messages requiring established state
    pub fn sort_events(events: Vec<Event>) -> Vec<Event> {
        let mut events = events;
        events.sort_by_key(|e| match e.kind {
            Kind::MlsKeyPackage => (0, e.created_at),
            Kind::MlsWelcome => (1, e.created_at),
            Kind::GiftWrap => (2, e.created_at),
            Kind::MlsGroupMessage => (3, e.created_at),
            _ => (4, e.created_at),
        });
        events
    }
    
    
    /// Find missing dependencies for an event
    /// 
    /// Returns a list of filters that can be used to query for missing events
    pub async fn find_missing_dependencies(
        event: &Event,
        store: &UnifiedEventStore,
    ) -> Vec<Filter> {
        let mut missing_filters = Vec::new();
        
        match event.kind {
            Kind::MlsGroupMessage => {
                // Extract group ID from tags
                if let Some(group_id_tag) = event.tags
                    .iter()
                    .find(|tag| matches!(tag.as_standardized(), Some(TagStandard::Hashtag(_))))
                {
                    if let Some(group_id_hex) = group_id_tag.content() {
                        if let Ok(group_id_bytes) = hex::decode(group_id_hex) {
                            // Check if we have the group state
                            if store.get_cached_mls_state(&group_id_bytes, MlsStateType::GroupStateCache)
                                .await
                                .unwrap_or(None)
                                .is_none() 
                            {
                                // We need a welcome message for this group
                                let filter = Filter::new()
                                    .kind(Kind::MlsWelcome)
                                    .custom_tag(
                                        SingleLetterTag::lowercase(Alphabet::H),
                                        group_id_hex
                                    );
                                missing_filters.push(filter);
                                
                                // Also check for GiftWraps that might contain welcomes
                                let gift_wrap_filter = Filter::new()
                                    .kind(Kind::GiftWrap)
                                    .pubkey(event.pubkey);
                                missing_filters.push(gift_wrap_filter);
                            }
                        }
                    }
                }
            }
            Kind::MlsWelcome => {
                // Welcome messages may require key packages from members
                // Extract member public keys from tags
                let member_pubkeys: Vec<PublicKey> = event.tags
                    .iter()
                    .filter_map(|tag| {
                        if let Some(TagStandard::PublicKey { 
                            public_key, 
                            .. 
                        }) = tag.as_standardized() {
                            Some(*public_key)
                        } else {
                            None
                        }
                    })
                    .collect();
                
                // Check if we have key packages for all members
                for pubkey in member_pubkeys {
                    let filter = Filter::new()
                        .kind(Kind::MlsKeyPackage)
                        .author(pubkey);
                    
                    let existing = store.query_events(filter.clone())
                        .await
                        .unwrap_or_default();
                    
                    if existing.is_empty() {
                        missing_filters.push(filter);
                    }
                }
            }
            _ => {}
        }
        
        missing_filters
    }
    
    /// Group events by their group ID for batch processing
    pub fn group_events_by_group_id(events: Vec<Event>) -> HashMap<String, Vec<Event>> {
        let mut grouped = HashMap::new();
        
        for event in events {
            if let Some(group_id) = Self::extract_group_id(&event) {
                grouped.entry(group_id).or_insert_with(Vec::new).push(event);
            } else {
                // Events without group ID go into a special "no_group" bucket
                grouped.entry("no_group".to_string()).or_insert_with(Vec::new).push(event);
            }
        }
        
        grouped
    }
    
    /// Extract group ID from event tags
    pub fn extract_group_id(event: &Event) -> Option<String> {
        event.tags
            .iter()
            .find(|tag| matches!(tag.as_standardized(), Some(TagStandard::Hashtag(_))))
            .and_then(|tag| tag.content())
            .map(|s| s.to_string())
    }
    
    /// Check if an event has all its dependencies available
    pub async fn has_dependencies(
        event: &Event,
        store: &UnifiedEventStore,
    ) -> bool {
        let missing = Self::find_missing_dependencies(event, store).await;
        missing.is_empty()
    }
    
    /// Get a dependency graph for a set of events
    /// Returns a map of event_id -> set of event_ids it depends on
    pub fn build_dependency_graph(events: &[Event]) -> HashMap<EventId, HashSet<EventId>> {
        let mut graph = HashMap::new();
        
        // Build a map of group_id -> welcome events
        let mut welcome_events: HashMap<String, Vec<&Event>> = HashMap::new();
        for event in events {
            if event.kind == Kind::MlsWelcome {
                if let Some(group_id) = Self::extract_group_id(event) {
                    welcome_events.entry(group_id).or_insert_with(Vec::new).push(event);
                }
            }
        }
        
        // Now determine dependencies
        for event in events {
            let mut deps = HashSet::new();
            
            match event.kind {
                Kind::MlsGroupMessage => {
                    // Group messages depend on welcome messages for the same group
                    if let Some(group_id) = Self::extract_group_id(event) {
                        if let Some(welcomes) = welcome_events.get(&group_id) {
                            // Depend on the earliest welcome
                            if let Some(earliest_welcome) = welcomes.iter()
                                .min_by_key(|w| w.created_at) 
                            {
                                deps.insert(earliest_welcome.id);
                            }
                        }
                    }
                }
                Kind::MlsWelcome => {
                    // Welcomes depend on key packages from mentioned members
                    for tag in event.tags.iter() {
                        if let Some(TagStandard::PublicKey { public_key, .. }) = tag.as_standardized() {
                            // Find key package events from this author
                            for other in events {
                                if other.kind == Kind::MlsKeyPackage && &other.pubkey == public_key {
                                    deps.insert(other.id);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
            
            graph.insert(event.id, deps);
        }
        
        graph
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::create_test_event;
    
    #[test]
    fn test_event_sorting() {
        let events = vec![
            create_test_event("1", Kind::MlsGroupMessage),
            create_test_event("2", Kind::MlsKeyPackage),
            create_test_event("3", Kind::MlsWelcome),
            create_test_event("4", Kind::GiftWrap),
            create_test_event("5", Kind::TextNote),
        ];
        
        let sorted = DependencyResolver::sort_events(events);
        
        assert_eq!(sorted[0].kind, Kind::MlsKeyPackage);
        assert_eq!(sorted[1].kind, Kind::MlsWelcome);
        assert_eq!(sorted[2].kind, Kind::GiftWrap);
        assert_eq!(sorted[3].kind, Kind::MlsGroupMessage);
        assert_eq!(sorted[4].kind, Kind::TextNote);
    }
    
    #[test]
    fn test_extract_group_id() {
        let mut event = create_test_event("1", Kind::MlsGroupMessage);
        let group_id = "abcdef123456";
        event.tags.push(Tag::hashtag(group_id));
        
        let extracted = DependencyResolver::extract_group_id(&event);
        assert_eq!(extracted, Some(group_id.to_string()));
    }
    
    #[test]
    fn test_group_events_by_group_id() {
        let mut events = vec![];
        
        // Events for group A
        let mut event1 = create_test_event("1", Kind::MlsGroupMessage);
        event1.tags.push(Tag::hashtag("groupA"));
        events.push(event1);
        
        let mut event2 = create_test_event("2", Kind::MlsWelcome);
        event2.tags.push(Tag::hashtag("groupA"));
        events.push(event2);
        
        // Events for group B
        let mut event3 = create_test_event("3", Kind::MlsGroupMessage);
        event3.tags.push(Tag::hashtag("groupB"));
        events.push(event3);
        
        // Event without group
        let event4 = create_test_event("4", Kind::MlsKeyPackage);
        events.push(event4);
        
        let grouped = DependencyResolver::group_events_by_group_id(events);
        
        assert_eq!(grouped.len(), 3);
        assert_eq!(grouped.get("groupA").unwrap().len(), 2);
        assert_eq!(grouped.get("groupB").unwrap().len(), 1);
        assert_eq!(grouped.get("no_group").unwrap().len(), 1);
    }
    
    #[test]
    fn test_build_dependency_graph() {
        let keys = Keys::generate();
        let mut events = vec![];
        
        // Key package from member
        let key_package = create_test_event("kp1", Kind::MlsKeyPackage);
        events.push(key_package.clone());
        
        // Welcome that references the member
        let mut welcome = create_test_event("w1", Kind::MlsWelcome);
        welcome.tags.push(Tag::hashtag("group1"));
        welcome.tags.push(Tag::public_key(key_package.pubkey));
        events.push(welcome.clone());
        
        // Group message for the same group
        let mut message = create_test_event("m1", Kind::MlsGroupMessage);
        message.tags.push(Tag::hashtag("group1"));
        events.push(message.clone());
        
        let graph = DependencyResolver::build_dependency_graph(&events);
        
        // Message depends on welcome
        assert!(graph.get(&message.id).unwrap().contains(&welcome.id));
        
        // Welcome depends on key package
        assert!(graph.get(&welcome.id).unwrap().contains(&key_package.id));
        
        // Key package has no dependencies
        assert!(graph.get(&key_package.id).unwrap().is_empty());
    }
}