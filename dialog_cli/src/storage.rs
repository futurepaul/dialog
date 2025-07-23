use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use home::home_dir;
use nostr::{PublicKey, Keys};
use nostr_sdk::prelude::*;
use dialog_lib::{UnifiedEventStore, Result as DialogResult, DialogError, DialogLib, MlsServiceBackend};
use dialog_lib::mls_service::MlsService as MemoryMlsService;
use dialog_lib::mls_service_sqlite::SqliteMlsService;
use dialog_lib::types::ConnectionStatus;
use crate::CliError;

pub struct CliStorage {
    pub mls_service: Arc<dyn MlsServiceBackend>,
    pub dialog_lib: Option<DialogLib>,  // Optional for offline operations
    pub keys: Keys,
    pub relay_url: String,
    pub connection_status: ConnectionStatus,
    storage_path: PathBuf,
    #[allow(dead_code)]
    pub use_sqlite: bool,  // Track which backend we're using
}

impl CliStorage {
    pub async fn new(keys: Keys) -> DialogResult<Self> {
        // Try to get relay from environment variable
        let relay_url = std::env::var("DIALOG_RELAY")
            .map_err(|_| DialogError::General("No relay URL available. Set DIALOG_RELAY env var".to_string()))?;
        Self::new_with_relay(keys, relay_url).await
    }
    
    pub async fn new_with_sqlite(keys: Keys) -> DialogResult<Self> {
        // Try to get relay from environment variable
        let relay_url = std::env::var("DIALOG_RELAY")
            .map_err(|_| DialogError::General("No relay URL available. Set DIALOG_RELAY env var".to_string()))?;
        Self::new_with_relay_sqlite(keys, relay_url).await
    }
    
    pub async fn new_offline(keys: Keys) -> DialogResult<Self> {
        Self::new_offline_with_backend(keys, false).await
    }
    
    pub async fn new_offline_sqlite(keys: Keys) -> DialogResult<Self> {
        Self::new_offline_with_backend(keys, true).await
    }
    
    async fn new_offline_with_backend(keys: Keys, use_sqlite: bool) -> DialogResult<Self> {
        let storage_path = get_user_storage_path(&keys.public_key())?;
        
        // Create directory if it doesn't exist
        std::fs::create_dir_all(&storage_path)
            .map_err(|e| DialogError::General(format!("Failed to create storage directory: {}", e)))?;
        
        // Create UnifiedEventStore with user-specific path
        let store = UnifiedEventStore::new(&storage_path, keys.clone())
            .map_err(|e| DialogError::General(format!("Failed to create event store: {}", e)))?;
        let store = Arc::new(store);
        
        // Create MlsService backend
        let mls_service: Arc<dyn MlsServiceBackend> = if use_sqlite {
            // Use per-identity database to avoid conflicts (like whitenoise does)
            let identity_hex = keys.public_key().to_hex();
            let db_path = storage_path.join(format!("mls_{}.db", identity_hex));
            let sqlite_service = SqliteMlsService::new_with_restoration(store.clone(), keys.clone(), db_path).await?;
            Arc::new(sqlite_service) as Arc<dyn MlsServiceBackend>
        } else {
            let memory_service = MemoryMlsService::new_with_restoration(store.clone(), keys.clone()).await?;
            Arc::new(memory_service) as Arc<dyn MlsServiceBackend>
        };
        
        // No DialogLib instance for offline operations
        Ok(Self {
            mls_service,
            dialog_lib: None,
            keys,
            relay_url: String::new(), // Empty since not used offline
            connection_status: ConnectionStatus::Disconnected,
            storage_path,
            use_sqlite,
        })
    }

    pub async fn new_with_relay(keys: Keys, relay_url: String) -> DialogResult<Self> {
        Self::new_with_relay_and_backend(keys, relay_url, false).await
    }
    
    pub async fn new_with_relay_sqlite(keys: Keys, relay_url: String) -> DialogResult<Self> {
        Self::new_with_relay_and_backend(keys, relay_url, true).await
    }
    
    async fn new_with_relay_and_backend(keys: Keys, relay_url: String, use_sqlite: bool) -> DialogResult<Self> {
        let storage_path = get_user_storage_path(&keys.public_key())?;
        
        // Create directory if it doesn't exist
        std::fs::create_dir_all(&storage_path)
            .map_err(|e| DialogError::General(format!("Failed to create storage directory: {}", e)))?;
        
        // Create UnifiedEventStore with user-specific path
        let store = UnifiedEventStore::new(&storage_path, keys.clone())
            .map_err(|e| DialogError::General(format!("Failed to create event store: {}", e)))?;
        let store = Arc::new(store);
        
        // Create MlsService backend that will be shared between CLI and DialogLib
        let mls_backend: Arc<dyn MlsServiceBackend> = if use_sqlite {
            // Use per-identity database to avoid conflicts (like whitenoise does)
            let identity_hex = keys.public_key().to_hex();
            let db_path = storage_path.join(format!("mls_{}.db", identity_hex));
            let sqlite_service = SqliteMlsService::new_with_restoration(store.clone(), keys.clone(), db_path).await?;
            let backend = Arc::new(sqlite_service) as Arc<dyn MlsServiceBackend>;
            println!("🟠 CLI: Created SQLite MLS backend at {:p}", &*backend);
            backend
        } else {
            let memory_service = MemoryMlsService::new_with_restoration(store.clone(), keys.clone()).await?;
            let backend = Arc::new(memory_service) as Arc<dyn MlsServiceBackend>;
            println!("🟠 CLI: Created Memory MLS backend at {:p}", &*backend);
            backend
        };
        
        // Create persistent DialogLib instance using the MLS backend we just created
        println!("🟠 CLI: Creating DialogLib with MLS backend: {:p}", &*mls_backend);
        let dialog_lib = DialogLib::new_with_backend(
            mls_backend.clone(),
            keys.clone(),
            relay_url.clone(),
            store.clone(),
        ).await?;
        println!("🟠 CLI: DialogLib created at {:p}", &dialog_lib);
        
        Ok(Self {
            mls_service: mls_backend,
            dialog_lib: Some(dialog_lib),
            keys,
            relay_url,
            connection_status: ConnectionStatus::Disconnected,
            storage_path,
            use_sqlite,
        })
    }
    
    pub fn storage_path(&self) -> &Path {
        &self.storage_path
    }
    
    pub fn dialog_lib(&self) -> DialogResult<&DialogLib> {
        self.dialog_lib.as_ref().ok_or_else(|| 
            DialogError::General("Relay connection required for this operation. Use a command that connects to relay first.".to_string())
        )
    }
    
    /// Checks if we're currently connected to any relays
    /// 
    /// This is a read-only check that doesn't attempt to establish connections.
    /// Use `ensure_connected()` if you need to establish a connection.
    /// 
    /// # Returns
    /// 
    /// * `Ok(usize)` - The number of connected relays
    /// * `Err(CliError)` - If no DialogLib instance is available (offline mode)
    #[allow(dead_code)]
    pub async fn check_connection(&self) -> Result<usize, CliError> {
        let dialog_lib = self.dialog_lib.as_ref().ok_or_else(|| 
            CliError::General("No relay connection available. This command requires online mode.".to_string())
        )?;
        
        let client = dialog_lib.client();
        let relays = client.relays().await;
        let connected_count = relays.iter()
            .filter(|(_, info)| matches!(info.status(), RelayStatus::Connected))
            .count();
            
        Ok(connected_count)
    }
    
    /// Gets the current connection status
    #[allow(dead_code)]
    pub fn connection_status(&self) -> ConnectionStatus {
        self.connection_status
    }
    
    /// Ensures that we have an active relay connection
    /// 
    /// This method checks if we're connected to any relays, and if not:
    /// 1. Adds the default relay if no relays are configured
    /// 2. Attempts to connect to all configured relays
    /// 3. Verifies that at least one connection was established
    /// 4. Updates the connection_status field accordingly
    /// 
    /// This is used throughout the CLI to ensure we have connectivity before
    /// performing operations that require fetching data from relays (like
    /// fetching key packages, listing invites, etc.)
    /// 
    /// # Returns
    /// 
    /// * `Ok(usize)` - The number of connected relays
    /// * `Err(CliError)` - If connection fails or no relays could be connected
    pub async fn ensure_connected(&mut self) -> Result<usize, CliError> {
        println!("🔌 STORAGE: ensure_connected called");
        
        // First check if we have a dialog_lib instance
        let dialog_lib = self.dialog_lib.as_ref().ok_or_else(|| 
            CliError::General("Relay connection required for this operation. Use a command that connects to relay first.".to_string())
        )?;
        
        let client = dialog_lib.client();
        
        // Check current relay connections
        let relays = client.relays().await;
        println!("📡 STORAGE: Current relays: {}", relays.len());
        for (url, info) in &relays {
            println!("  - {} (status: {:?})", url, info.status());
        }
        
        let connected_count = relays.iter()
            .filter(|(_, info)| matches!(info.status(), RelayStatus::Connected))
            .count();
        
        // If already connected, update status and return the count
        if connected_count > 0 {
            self.connection_status = ConnectionStatus::Connected;
            return Ok(connected_count);
        }
        
        println!("No active relay connections. Establishing connection...");
        self.connection_status = ConnectionStatus::Connecting;
        
        // Get relay URL before we need to use client again
        let relay_url = self.relay_url.clone();
        
        // Add relay if not already added
        if relays.is_empty() {
            client.add_relay(&relay_url).await
                .map_err(|e| CliError::General(format!("Failed to add relay: {}", e)))?;
        }
        
        // Connect to all relays
        client.connect().await;
        
        // Wait for connection to establish
        tokio::time::sleep(Duration::from_secs(2)).await;
        
        // Verify connection
        let relays_after = client.relays().await;
        let connected_after = relays_after.iter()
            .filter(|(_, info)| matches!(info.status(), RelayStatus::Connected))
            .count();
            
        if connected_after == 0 {
            self.connection_status = ConnectionStatus::Disconnected;
            return Err(CliError::General("Failed to establish relay connection".to_string()));
        }
        
        self.connection_status = ConnectionStatus::Connected;
        println!("Connected to {} relay(s)", connected_after);
        Ok(connected_after)
    }
}

pub fn get_user_storage_path(pubkey: &PublicKey) -> DialogResult<PathBuf> {
    let home = home_dir().ok_or_else(|| DialogError::General("Could not find home directory".into()))?;
    let pubkey_hex = pubkey.to_hex();
    Ok(home.join(".dialog").join(pubkey_hex))
}