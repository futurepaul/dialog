//! Crypto provider setup for Dialog MLS

use openmls_rust_crypto::RustCrypto;
use openmls_memory_storage::MemoryStorage;
use openmls_traits::storage::StorageProvider;

// use crate::constants::DIALOG_STORAGE_VERSION;

/// Dialog MLS crypto provider - generic over storage type  
pub struct DialogMlsProvider<S: StorageProvider<1>> {
    crypto: RustCrypto,
    storage: S,
}

/// Type alias for the default MemoryStorage-based provider
pub type MemoryDialogMlsProvider = DialogMlsProvider<MemoryStorage>;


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

impl MemoryDialogMlsProvider {
    /// Create a new DialogMlsProvider with MemoryStorage
    pub fn new() -> Self {
        Self {
            crypto: RustCrypto::default(),
            storage: MemoryStorage::default(),
        }
    }
    
    /// Serialize storage contents for persistence
    /// This serializes the entire MemoryStorage to allow full state recovery
    #[cfg(feature = "test-utils")]
    pub fn serialize_storage(&self) -> crate::Result<Vec<u8>> {
        let mut serialized = Vec::new();
        self.storage.serialize(&mut serialized)
            .map_err(|e| crate::Error::GenericStorageError(format!("Failed to serialize storage: {}", e)))?;
        Ok(serialized)
    }
    
    /// Serialize storage contents for persistence
    /// This serializes the entire MemoryStorage to allow full state recovery
    #[cfg(not(feature = "test-utils"))]
    pub fn serialize_storage(&self) -> crate::Result<Vec<u8>> {
        let mut serialized = Vec::new();
        self.storage.serialize(&mut serialized)
            .map_err(|e| crate::Error::GenericStorageError(format!("Failed to serialize storage: {}", e)))?;
        Ok(serialized)
    }
    
    /// Restore storage contents from persistent data
    /// This deserializes the entire MemoryStorage state
    #[cfg(feature = "test-utils")]
    pub fn restore_storage(&mut self, data: &[u8]) -> crate::Result<()> {
        if data.is_empty() {
            // Empty data means fresh start
            return Ok(());
        }
        
        let new_storage = MemoryStorage::deserialize(&mut std::io::Cursor::new(data))
            .map_err(|e| crate::Error::GenericStorageError(format!("Failed to deserialize storage: {}", e)))?;
        self.storage = new_storage;
        Ok(())
    }
    
    /// Restore storage contents from persistent data
    /// This deserializes the entire MemoryStorage state
    #[cfg(not(feature = "test-utils"))]
    pub fn restore_storage(&mut self, data: &[u8]) -> crate::Result<()> {
        if data.is_empty() {
            // Empty data means fresh start
            return Ok(());
        }
        
        let new_storage = MemoryStorage::deserialize(&mut std::io::Cursor::new(data))
            .map_err(|e| crate::Error::GenericStorageError(format!("Failed to deserialize storage: {}", e)))?;
        self.storage = new_storage;
        Ok(())
    }
    
    /// Get mutable reference to storage (needed for restore)
    pub fn storage_mut(&mut self) -> &mut MemoryStorage {
        &mut self.storage
    }
}


impl Default for MemoryDialogMlsProvider {
    fn default() -> Self {
        Self::new()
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

// Implement OpenMlsCrypto by delegating to the inner RustCrypto
// This follows the pattern from OpenMLS CLI example
impl<S: StorageProvider<1> + Send + Sync> openmls_traits::crypto::OpenMlsCrypto for DialogMlsProvider<S> {
    fn supports(&self, ciphersuite: openmls_traits::types::Ciphersuite) -> Result<(), openmls_traits::types::CryptoError> {
        self.crypto.supports(ciphersuite)
    }

    fn supported_ciphersuites(&self) -> Vec<openmls_traits::types::Ciphersuite> {
        self.crypto.supported_ciphersuites()
    }

    fn hkdf_extract(
        &self,
        hash_type: openmls_traits::types::HashType,
        salt: &[u8],
        ikm: &[u8],
    ) -> Result<tls_codec::SecretVLBytes, openmls_traits::types::CryptoError> {
        self.crypto.hkdf_extract(hash_type, salt, ikm)
    }

    fn hkdf_expand(
        &self,
        hash_type: openmls_traits::types::HashType,
        prk: &[u8],
        info: &[u8],
        okm_len: usize,
    ) -> Result<tls_codec::SecretVLBytes, openmls_traits::types::CryptoError> {
        self.crypto.hkdf_expand(hash_type, prk, info, okm_len)
    }

    fn hash(&self, hash_type: openmls_traits::types::HashType, data: &[u8]) -> Result<Vec<u8>, openmls_traits::types::CryptoError> {
        self.crypto.hash(hash_type, data)
    }

    fn aead_encrypt(
        &self,
        alg: openmls_traits::types::AeadType,
        key: &[u8],
        data: &[u8],
        nonce: &[u8],
        aad: &[u8],
    ) -> Result<Vec<u8>, openmls_traits::types::CryptoError> {
        self.crypto.aead_encrypt(alg, key, data, nonce, aad)
    }

    fn aead_decrypt(
        &self,
        alg: openmls_traits::types::AeadType,
        key: &[u8],
        ct_tag: &[u8],
        nonce: &[u8],
        aad: &[u8],
    ) -> Result<Vec<u8>, openmls_traits::types::CryptoError> {
        self.crypto.aead_decrypt(alg, key, ct_tag, nonce, aad)
    }

    fn signature_key_gen(&self, alg: openmls_traits::types::SignatureScheme) -> Result<(Vec<u8>, Vec<u8>), openmls_traits::types::CryptoError> {
        self.crypto.signature_key_gen(alg)
    }

    fn verify_signature(
        &self,
        alg: openmls_traits::types::SignatureScheme,
        data: &[u8],
        pk: &[u8],
        signature: &[u8],
    ) -> Result<(), openmls_traits::types::CryptoError> {
        self.crypto.verify_signature(alg, data, pk, signature)
    }

    fn sign(&self, alg: openmls_traits::types::SignatureScheme, data: &[u8], key: &[u8]) -> Result<Vec<u8>, openmls_traits::types::CryptoError> {
        self.crypto.sign(alg, data, key)
    }

    fn hpke_seal(
        &self,
        config: openmls_traits::types::HpkeConfig,
        pk_r: &[u8],
        info: &[u8],
        aad: &[u8],
        ptxt: &[u8],
    ) -> Result<openmls_traits::types::HpkeCiphertext, openmls_traits::types::CryptoError> {
        self.crypto.hpke_seal(config, pk_r, info, aad, ptxt)
    }

    fn hpke_open(
        &self,
        config: openmls_traits::types::HpkeConfig,
        input: &openmls_traits::types::HpkeCiphertext,
        sk_r: &[u8],
        info: &[u8],
        aad: &[u8],
    ) -> Result<Vec<u8>, openmls_traits::types::CryptoError> {
        self.crypto.hpke_open(config, input, sk_r, info, aad)
    }

    fn hpke_setup_sender_and_export(
        &self,
        config: openmls_traits::types::HpkeConfig,
        pk_r: &[u8],
        info: &[u8],
        exporter_context: &[u8],
        exporter_length: usize,
    ) -> Result<(openmls_traits::types::KemOutput, openmls_traits::types::ExporterSecret), openmls_traits::types::CryptoError> {
        self.crypto.hpke_setup_sender_and_export(config, pk_r, info, exporter_context, exporter_length)
    }

    fn hpke_setup_receiver_and_export(
        &self,
        config: openmls_traits::types::HpkeConfig,
        enc: &[u8],
        sk_r: &[u8],
        info: &[u8],
        exporter_context: &[u8],
        exporter_length: usize,
    ) -> Result<openmls_traits::types::ExporterSecret, openmls_traits::types::CryptoError> {
        self.crypto.hpke_setup_receiver_and_export(config, enc, sk_r, info, exporter_context, exporter_length)
    }

    fn derive_hpke_keypair(
        &self,
        config: openmls_traits::types::HpkeConfig,
        ikm: &[u8],
    ) -> Result<openmls_traits::types::HpkeKeyPair, openmls_traits::types::CryptoError> {
        self.crypto.derive_hpke_keypair(config, ikm)
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use openmls_traits::OpenMlsProvider;

    #[test]
    fn test_memory_provider_creation() {
        let provider = MemoryDialogMlsProvider::new();
        
        // Verify all components are accessible
        let _ = provider.crypto();
        let _ = provider.storage();
    }

    #[test]
    fn test_memory_provider_default() {
        let provider1 = MemoryDialogMlsProvider::default();
        let provider2 = MemoryDialogMlsProvider::new();
        
        // Both should be functional (can't easily test equality, but can test they work)
        let _ = provider1.crypto();
        let _ = provider2.crypto();
    }

    #[test]
    fn test_openmls_provider_trait() {
        let provider = MemoryDialogMlsProvider::new();
        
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
        let provider1 = MemoryDialogMlsProvider::new();
        let provider2 = MemoryDialogMlsProvider::new();
        
        // Different providers should have different storage instances
        let storage1 = provider1.storage();
        let storage2 = provider2.storage();
        
        assert!(!std::ptr::eq(storage1, storage2));
    }

    #[test]
    fn test_generic_provider_creation() {
        let storage = MemoryStorage::default();
        let provider = DialogMlsProvider::new_with_storage(storage);
        
        // Verify all components are accessible
        let _ = provider.crypto();
        let _ = provider.storage();
    }
}