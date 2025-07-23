//! Crypto provider setup for Dialog MLS with SQLite storage

use openmls_rust_crypto::RustCrypto;
use openmls_sqlite_storage::SqliteStorageProvider;
use openmls_traits::storage::StorageProvider;
use rusqlite::Connection;
use std::path::Path;

// JSON codec for SQLite storage
#[derive(Default)]
pub struct JsonCodec;

impl openmls_sqlite_storage::Codec for JsonCodec {
    type Error = serde_json::Error;

    fn to_vec<T: serde::Serialize>(value: &T) -> Result<Vec<u8>, Self::Error> {
        serde_json::to_vec(value)
    }

    fn from_slice<T: serde::de::DeserializeOwned>(slice: &[u8]) -> Result<T, Self::Error> {
        serde_json::from_slice(slice)
    }
}

/// Dialog MLS crypto provider - generic over storage type  
pub struct DialogMlsProvider<S: StorageProvider<1>> {
    crypto: RustCrypto,
    storage: S,
}

/// Type alias for SQLite-based provider
pub type SqliteDialogMlsProvider = DialogMlsProvider<SqliteStorageProvider<JsonCodec, Connection>>;

impl<S: StorageProvider<1>> DialogMlsProvider<S> {
    /// Create a new DialogMlsProvider with custom storage
    pub fn new_with_storage(storage: S) -> Self {
        Self {
            crypto: RustCrypto::default(),
            storage,
        }
    }

    /// Get reference to the crypto provider
    pub fn crypto(&self) -> &RustCrypto {
        &self.crypto
    }

    /// Get reference to the storage provider
    pub fn storage(&self) -> &S {
        &self.storage
    }
}

impl SqliteDialogMlsProvider {
    /// Create a new DialogMlsProvider with SQLite storage at the given path
    pub fn new(db_path: &Path) -> crate::Result<Self> {
        let conn = Connection::open(db_path)
            .map_err(|e| crate::Error::GenericStorageError(format!("Failed to open SQLite database: {}", e)))?;
        
        let mut storage = SqliteStorageProvider::<JsonCodec, _>::new(conn);
        
        // Run migrations to set up the database schema
        storage.run_migrations()
            .map_err(|e| crate::Error::GenericStorageError(format!("Failed to run migrations: {}", e)))?;
        
        Ok(Self::new_with_storage(storage))
    }
    
    /// Create a new in-memory SQLite provider (useful for testing)
    pub fn new_in_memory() -> crate::Result<Self> {
        let conn = Connection::open_in_memory()
            .map_err(|e| crate::Error::GenericStorageError(format!("Failed to create in-memory database: {}", e)))?;
        
        let mut storage = SqliteStorageProvider::<JsonCodec, _>::new(conn);
        
        // Run migrations to set up the database schema
        storage.run_migrations()
            .map_err(|e| crate::Error::GenericStorageError(format!("Failed to run migrations: {}", e)))?;
        
        Ok(Self::new_with_storage(storage))
    }
}

impl Default for SqliteDialogMlsProvider {
    fn default() -> Self {
        // Default to in-memory for tests
        Self::new_in_memory().expect("Failed to create in-memory provider")
    }
}

// Implement the OpenMLS Provider trait for the generic provider
impl<S: StorageProvider<1>> openmls_traits::OpenMlsProvider for DialogMlsProvider<S> {
    type CryptoProvider = RustCrypto;
    type RandProvider = RustCrypto;
    type StorageProvider = S;

    fn crypto(&self) -> &Self::CryptoProvider {
        &self.crypto
    }

    fn rand(&self) -> &Self::RandProvider {
        &self.crypto
    }

    fn storage(&self) -> &Self::StorageProvider {
        &self.storage
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openmls_traits::OpenMlsProvider;
    use tempfile::TempDir;

    #[test]
    fn test_sqlite_provider_creation() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        
        let provider = SqliteDialogMlsProvider::new(&db_path).unwrap();
        
        // Verify all components are accessible
        let _ = provider.crypto();
        let _ = provider.storage();
    }

    #[test]
    fn test_in_memory_provider() {
        let provider = SqliteDialogMlsProvider::new_in_memory().unwrap();
        
        // Verify all components are accessible
        let _ = provider.crypto();
        let _ = provider.storage();
    }

    #[test]
    fn test_sqlite_provider_default() {
        let provider = SqliteDialogMlsProvider::default();
        
        // Default should work (creates in-memory)
        let _ = provider.crypto();
        let _ = provider.storage();
    }

    #[test]
    fn test_openmls_provider_trait() {
        let provider = SqliteDialogMlsProvider::new_in_memory().unwrap();
        
        // Test trait methods
        let crypto = provider.crypto();
        let rand = provider.rand();
        let storage = provider.storage();
        
        // Verify types are correct
        assert!(std::ptr::eq(crypto, rand)); // RustCrypto serves both roles
        assert!(!std::ptr::eq(crypto as *const _ as *const u8, storage as *const _ as *const u8));
    }
}