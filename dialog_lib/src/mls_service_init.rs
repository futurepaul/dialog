//! MLS Service initialization helper
//!
//! This module helps with MLS service initialization.
//! Key packages are now automatically handled by OpenMLS MemoryStorage.

use std::sync::{Arc, Mutex};
use nostr::Keys;
use dialog_mls_sql::SqliteDialogMls;
use crate::{UnifiedEventStore, Result, debug_log};

/// Initialize SQLite MLS service
/// Key packages are automatically persisted in SQLite
pub async fn initialize_mls_with_restoration_sqlite(
    _mls: &Arc<Mutex<SqliteDialogMls>>,
    _store: &Arc<UnifiedEventStore>,
    keys: &Keys,
) -> Result<()> {
    debug_log!("Initializing SQLite MLS service for user {}", keys.public_key());
    
    // Key packages are automatically persisted and restored through
    // SQLite storage. No manual restoration needed.
    debug_log!("Key packages are persisted in SQLite database");
    
    Ok(())
}
