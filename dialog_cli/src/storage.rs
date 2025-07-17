use std::path::{Path, PathBuf};
use std::sync::Arc;
use home::home_dir;
use nostr::{PublicKey, Keys};
use dialog_lib::{UnifiedEventStore, Result as DialogResult, DialogError, DialogLib};
use dialog_lib::mls_service::MlsService;
use dialog_lib::types::ConnectionStatus;

pub struct CliStorage {
    pub mls_service: MlsService,
    pub dialog_lib: DialogLib,  // Persistent DialogLib instance
    pub keys: Keys,
    pub relay_url: String,
    pub connection_status: ConnectionStatus,
    storage_path: PathBuf,
}

impl CliStorage {
    pub fn get_storage_path(&self) -> &Path {
        &self.storage_path
    }
    
    pub async fn new(keys: Keys) -> DialogResult<Self> {
        Self::new_with_relay(keys, "wss://relay.primal.net".to_string()).await
    }
    
    pub async fn new_with_relay(keys: Keys, relay_url: String) -> DialogResult<Self> {
        let storage_path = get_user_storage_path(&keys.public_key())?;
        
        // Create directory if it doesn't exist
        std::fs::create_dir_all(&storage_path)
            .map_err(|e| DialogError::General(format!("Failed to create storage directory: {}", e)))?;
        
        // Create UnifiedEventStore with user-specific path
        let store = UnifiedEventStore::new(&storage_path, keys.clone())
            .map_err(|e| DialogError::General(format!("Failed to create event store: {}", e)))?;
        let store = Arc::new(store);
        
        // Create MlsService with full state restoration
        let mls_service = MlsService::new_with_restoration(store.clone(), keys.clone()).await
            .map_err(|e| DialogError::General(format!("Failed to create MLS service: {}", e)))?;
        
        // Create persistent DialogLib instance using the same storage path and relay
        let dialog_lib = DialogLib::new_with_storage(
            keys.clone(),
            relay_url.clone(),
            &storage_path
        ).await?;
        
        Ok(Self {
            mls_service,
            dialog_lib,
            keys,
            relay_url,
            connection_status: ConnectionStatus::Disconnected,
            storage_path,
        })
    }
    
    pub fn storage_path(&self) -> &Path {
        &self.storage_path
    }
}

pub fn get_user_storage_path(pubkey: &PublicKey) -> DialogResult<PathBuf> {
    let home = home_dir().ok_or_else(|| DialogError::General("Could not find home directory".into()))?;
    let pubkey_hex = pubkey.to_hex();
    Ok(home.join(".dialog").join(pubkey_hex))
}