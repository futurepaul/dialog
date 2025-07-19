//! MLS Service initialization helper
//!
//! This module helps with MLS service initialization.
//! Key packages are now automatically handled by OpenMLS MemoryStorage.

use std::sync::Arc;
use nostr::Keys;
use dialog_mls::MemoryDialogMls;
use crate::{UnifiedEventStore, Result, debug_log};

/// Initialize MLS service
/// Key packages are now automatically restored from MemoryStorage
pub async fn initialize_mls_with_restoration(
    _mls: &MemoryDialogMls,
    _store: &Arc<UnifiedEventStore>,
    keys: &Keys,
) -> Result<()> {
    debug_log!("Initializing MLS service for user {}", keys.public_key());
    
    // Key packages are now automatically persisted and restored through
    // OpenMLS MemoryStorage. No manual restoration needed.
    debug_log!("Key packages will be restored automatically from MemoryStorage");
    
    Ok(())
}
