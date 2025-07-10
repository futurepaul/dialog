//! Crypto provider setup for Dialog MLS

use openmls_rust_crypto::RustCrypto;
use openmls_memory_storage::MemoryStorage;

/// Dialog MLS crypto provider
pub struct DialogMlsProvider {
    crypto: RustCrypto,
    storage: MemoryStorage,
}

impl DialogMlsProvider {
    /// Create a new DialogMlsProvider
    pub fn new() -> Self {
        Self {
            crypto: RustCrypto::default(),
            storage: MemoryStorage::default(),
        }
    }

    /// Get reference to the crypto provider
    pub fn crypto(&self) -> &RustCrypto {
        &self.crypto
    }

    /// Get reference to the storage provider
    pub fn storage(&self) -> &MemoryStorage {
        &self.storage
    }
}

impl Default for DialogMlsProvider {
    fn default() -> Self {
        Self::new()
    }
}

// Implement the OpenMLS Provider trait
impl openmls_traits::OpenMlsProvider for DialogMlsProvider {
    type CryptoProvider = RustCrypto;
    type RandProvider = RustCrypto;
    type StorageProvider = MemoryStorage;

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