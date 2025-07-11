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

#[cfg(test)]
mod tests {
    use super::*;
    use openmls_traits::OpenMlsProvider;

    #[test]
    fn test_provider_creation() {
        let provider = DialogMlsProvider::new();
        
        // Verify all components are accessible
        let _ = provider.crypto();
        let _ = provider.storage();
    }

    #[test]
    fn test_provider_default() {
        let provider1 = DialogMlsProvider::default();
        let provider2 = DialogMlsProvider::new();
        
        // Both should be functional (can't easily test equality, but can test they work)
        let _ = provider1.crypto();
        let _ = provider2.crypto();
    }

    #[test]
    fn test_openmls_provider_trait() {
        let provider = DialogMlsProvider::new();
        
        // Test trait methods
        let crypto = provider.crypto();
        let rand = provider.rand();
        let storage = provider.storage();
        
        // Verify types are correct
        assert!(std::ptr::eq(crypto, rand)); // RustCrypto serves both roles
        assert!(!std::ptr::eq(crypto as *const _ as *const u8, storage as *const _ as *const u8));
    }

    #[test]
    fn test_provider_components_independence() {
        let provider1 = DialogMlsProvider::new();
        let provider2 = DialogMlsProvider::new();
        
        // Different providers should have different storage instances
        let storage1 = provider1.storage();
        let storage2 = provider2.storage();
        
        assert!(!std::ptr::eq(storage1, storage2));
    }
}