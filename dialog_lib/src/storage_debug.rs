use crate::unified_store::lmdb_backend::LmdbBackend;
use crate::unified_store::UnifiedStoreError;
use nostr_sdk::prelude::*;
use std::collections::HashMap;

type Result<T> = std::result::Result<T, UnifiedStoreError>;

pub struct StorageInspector<'a> {
    backend: &'a LmdbBackend,
}

impl<'a> StorageInspector<'a> {
    pub fn new(backend: &'a LmdbBackend) -> Self {
        Self { backend }
    }

    /// Print a summary of all stored data with optional filtering
    pub fn print_storage_summary(&self, filter: Option<StorageFilter>) -> Result<()> {
        println!("\n=== LMDB Storage Summary ===\n");

        // Event storage summary
        self.print_events_summary(filter.as_ref())?;
        
        // MLS storage summary
        self.print_mls_summary(filter.as_ref())?;
        
        // OpenMLS storage summary
        self.print_openmls_storage_summary(filter.as_ref())?;

        Ok(())
    }

    /// Print detailed event information
    pub fn print_events_summary(&self, filter: Option<&StorageFilter>) -> Result<()> {
        println!("## Nostr Events");
        println!("----------------");

        let events = self.backend.get_all_events()?;
        let mut events_by_kind: HashMap<Kind, Vec<Event>> = HashMap::new();

        for event in events {
            if let Some(f) = filter {
                if !f.matches_event(&event) {
                    continue;
                }
            }
            events_by_kind.entry(event.kind).or_default().push(event);
        }

        if events_by_kind.is_empty() {
            println!("No events found matching filter");
        } else {
            for (kind, events) in events_by_kind.iter() {
                println!("\n### Kind: {} ({})", kind.as_u16(), kind_description(kind));
                println!("Count: {}", events.len());
                
                if filter.as_ref().map_or(false, |f| f.show_details) {
                    for (i, event) in events.iter().enumerate().take(5) {
                        println!("\n  Event {}:", i + 1);
                        println!("    ID: {}", event.id);
                        println!("    Author: {}", event.pubkey);
                        println!("    Created: {}", event.created_at);
                        println!("    Content length: {} bytes", event.content.len());
                        
                        // Show tags
                        if !event.tags.is_empty() {
                            println!("    Tags:");
                            for tag in event.tags.iter() {
                                println!("      - {:?}", tag);
                            }
                        }
                    }
                    if events.len() > 5 {
                        println!("    ... and {} more", events.len() - 5);
                    }
                }
            }
        }

        println!();
        Ok(())
    }

    /// Print MLS-specific storage summary
    pub fn print_mls_summary(&self, filter: Option<&StorageFilter>) -> Result<()> {
        println!("\n## MLS Storage");
        println!("----------------");

        // MLS Groups
        let groups = self.backend.get_all_mls_groups()?;
        println!("\n### MLS Groups: {}", groups.len());
        if filter.as_ref().map_or(false, |f| f.show_details) && !groups.is_empty() {
            for (group_id, _) in groups.iter().take(3) {
                println!("  - Group ID: {}", hex::encode(group_id));
            }
            if groups.len() > 3 {
                println!("  ... and {} more", groups.len() - 3);
            }
        }

        // Key Packages
        let key_packages = self.backend.get_all_key_packages()?;
        println!("\n### Key Package Storage:");
        for (pubkey, count) in key_packages.iter() {
            println!("  - Public Key: {} has ~{} key packages", 
                    pubkey, count);
        }

        // Welcomes
        let welcomes = self.backend.get_all_welcomes()?;
        println!("\n### Welcome Messages: {}", welcomes.len());

        // Epoch Secrets
        let epoch_secrets = self.backend.get_all_epoch_secrets()?;
        println!("\n### Epoch Secrets: {}", epoch_secrets.len());

        Ok(())
    }

    /// Print OpenMLS storage provider contents
    pub fn print_openmls_storage_summary(&self, _filter: Option<&StorageFilter>) -> Result<()> {
        println!("\n## OpenMLS Storage Provider");
        println!("---------------------------");

        let storage_entries = self.backend.get_all_mls_storage()?;
        let mut entries_by_type: HashMap<String, usize> = HashMap::new();

        let total_entries = storage_entries.len();
        
        for (key, _value) in storage_entries {
            // OpenMLS keys typically start with a label
            let key_type = extract_openmls_key_type(&key);
            *entries_by_type.entry(key_type).or_default() += 1;
        }

        if entries_by_type.is_empty() {
            println!("No OpenMLS storage entries found");
        } else {
            println!("\n### Storage Entries by Type:");
            for (key_type, count) in entries_by_type.iter() {
                println!("  - {}: {}", key_type, count);
            }
            println!("\nTotal OpenMLS storage entries: {}", total_entries);
        }

        Ok(())
    }

    /// Export filtered events to JSON
    pub fn export_events_json(&self, filter: Option<StorageFilter>) -> Result<String> {
        let events = self.backend.get_all_events()?;
        let filtered_events: Vec<Event> = events
            .into_iter()
            .filter(|e| filter.as_ref().map_or(true, |f| f.matches_event(e)))
            .collect();

        serde_json::to_string_pretty(&filtered_events)
            .map_err(|e| crate::unified_store::UnifiedStoreError::Serialization(e))
    }
}

/// Filter for storage inspection
#[derive(Debug, Clone)]
pub struct StorageFilter {
    pub kinds: Option<Vec<Kind>>,
    pub authors: Option<Vec<PublicKey>>,
    pub since: Option<Timestamp>,
    pub until: Option<Timestamp>,
    pub show_details: bool,
    pub content_contains: Option<String>,
}

impl StorageFilter {
    pub fn new() -> Self {
        Self {
            kinds: None,
            authors: None,
            since: None,
            until: None,
            show_details: false,
            content_contains: None,
        }
    }

    pub fn kinds(mut self, kinds: Vec<Kind>) -> Self {
        self.kinds = Some(kinds);
        self
    }

    pub fn show_details(mut self) -> Self {
        self.show_details = true;
        self
    }

    pub fn matches_event(&self, event: &Event) -> bool {
        if let Some(kinds) = &self.kinds {
            if !kinds.contains(&event.kind) {
                return false;
            }
        }

        if let Some(authors) = &self.authors {
            if !authors.contains(&event.pubkey) {
                return false;
            }
        }

        if let Some(since) = &self.since {
            if event.created_at < *since {
                return false;
            }
        }

        if let Some(until) = &self.until {
            if event.created_at > *until {
                return false;
            }
        }

        if let Some(contains) = &self.content_contains {
            if !event.content.contains(contains) {
                return false;
            }
        }

        true
    }
}

/// Helper function to describe event kinds
fn kind_description(kind: &Kind) -> &'static str {
    match kind {
        Kind::MlsKeyPackage => "MLS Key Package (public)",
        Kind::MlsWelcome => "MLS Welcome Message (public)",
        Kind::MlsGroupMessage => "MLS Group Message (public)",
        Kind::Custom(29001) => "Cache: Decrypted Message (ephemeral)",
        Kind::Custom(29002) => "Cache: Group State (ephemeral)",
        Kind::Custom(29003) => "Cache: Processing Checkpoint (ephemeral)",
        Kind::Custom(29004) => "Cache: Contact List (ephemeral)",
        Kind::Custom(30001) => "MLS Key Package Bundle (private, contains keys!)",
        Kind::Custom(30002) => "MLS Group State Extended (private, contains secrets!)",
        Kind::Custom(30003) => "MLS Provider State (private, contains all keys!)",
        Kind::Metadata => "User Metadata",
        Kind::TextNote => "Text Note",
        Kind::ContactList => "Contact List",
        _ => "Unknown",
    }
}

/// Extract the type from an OpenMLS storage key
fn extract_openmls_key_type(key: &[u8]) -> String {
    // OpenMLS keys often start with a string label
    if let Ok(s) = std::str::from_utf8(key) {
        // Take the first part before any separator
        s.split('\0').next().unwrap_or("binary").to_string()
    } else {
        // Try to identify by patterns in binary data
        if key.starts_with(b"KeyPackage") {
            "KeyPackage".to_string()
        } else if key.starts_with(b"MlsGroup") {
            "MlsGroup".to_string()
        } else if key.starts_with(b"EncryptionKeyPair") {
            "EncryptionKeyPair".to_string()
        } else if key.starts_with(b"SignatureKeyPair") {
            "SignatureKeyPair".to_string()
        } else {
            format!("Binary({}bytes)", key.len())
        }
    }
}

