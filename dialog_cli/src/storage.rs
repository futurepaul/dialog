use std::path::{Path, PathBuf};
use std::sync::Arc;
use home::home_dir;
use nostr::{PublicKey, Keys};
use dialog_lib::{UnifiedEventStore, Result as DialogResult, DialogError};
use dialog_lib::mls_service::MlsService;

pub struct CliStorage {
    pub store: Arc<UnifiedEventStore>,
    pub mls_service: MlsService,
    pub keys: Keys,
    storage_path: PathBuf,
}

impl CliStorage {
    pub fn new(keys: Keys) -> DialogResult<Self> {
        let storage_path = get_user_storage_path(&keys.public_key())?;
        
        // Create directory if it doesn't exist
        std::fs::create_dir_all(&storage_path)
            .map_err(|e| DialogError::General(format!("Failed to create storage directory: {}", e)))?;
        
        // Create UnifiedEventStore with user-specific path
        let store = UnifiedEventStore::new(&storage_path, keys.clone())
            .map_err(|e| DialogError::General(format!("Failed to create event store: {}", e)))?;
        let store = Arc::new(store);
        
        // Create MlsService wrapping the store
        let mls_service = MlsService::new(store.clone(), keys.clone());
        
        Ok(Self {
            store,
            mls_service,
            keys,
            storage_path,
        })
    }
    
    pub fn storage_path(&self) -> &Path {
        &self.storage_path
    }
}

fn get_user_storage_path(pubkey: &PublicKey) -> DialogResult<PathBuf> {
    let home = home_dir().ok_or_else(|| DialogError::General("Could not find home directory".into()))?;
    let pubkey_hex = pubkey.to_hex();
    Ok(home.join(".dialog").join(pubkey_hex))
}