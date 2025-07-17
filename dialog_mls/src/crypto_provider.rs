//! Crypto provider setup for Dialog MLS

use openmls_rust_crypto::RustCrypto;
use openmls_memory_storage::MemoryStorage;
use openmls_traits::storage::StorageProvider;
use std::sync::Arc;

use crate::lmdb_storage_provider::{LmdbBackend, LmdbStorageProvider};
use crate::constants::DIALOG_STORAGE_VERSION;

/// Dialog MLS crypto provider - generic over storage type
pub struct DialogMlsProvider<S: StorageProvider<DIALOG_STORAGE_VERSION>> {
    crypto: RustCrypto,
    storage: S,
}

/// Type alias for the default MemoryStorage-based provider
pub type MemoryDialogMlsProvider = DialogMlsProvider<MemoryStorage>;

/// Type alias for LMDB-based provider
pub type LmdbDialogMlsProvider<B> = DialogMlsProvider<LmdbStorageProvider<B>>;

impl<S: StorageProvider<DIALOG_STORAGE_VERSION>> DialogMlsProvider<S> {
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
    
    /// Serialize the memory storage contents for persistence
    /// This is a workaround for OpenMLS 0.6's storage pattern
    pub fn serialize_storage(&self) -> crate::Result<Vec<u8>> {
        // Unfortunately, MemoryStorage doesn't provide direct access to its contents
        // in OpenMLS 0.6. This is a limitation we need to work around.
        // For now, return empty data and rely on the fact that groups
        // need to be recreated each time.
        Ok(vec![])
    }
    
    /// Restore memory storage contents from persistent data
    pub fn restore_storage(&mut self, _data: &[u8]) -> crate::Result<()> {
        // Unfortunately, MemoryStorage doesn't provide a way to restore contents
        // in OpenMLS 0.6. This is why we get "Group not found in storage" errors.
        // We need a different approach.
        Ok(())
    }
}

impl<B: LmdbBackend> LmdbDialogMlsProvider<B> {
    /// Create a new DialogMlsProvider with LMDB storage
    pub fn new_with_lmdb(backend: Arc<B>) -> Self {
        Self {
            crypto: RustCrypto::default(),
            storage: LmdbStorageProvider::new(backend),
        }
    }
}

impl Default for MemoryDialogMlsProvider {
    fn default() -> Self {
        Self::new()
    }
}

// Implement the OpenMLS Provider trait for the generic provider
impl<S: StorageProvider<DIALOG_STORAGE_VERSION>> openmls_traits::OpenMlsProvider for DialogMlsProvider<S> {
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
impl<S: StorageProvider<DIALOG_STORAGE_VERSION> + Send + Sync> openmls_traits::crypto::OpenMlsCrypto for DialogMlsProvider<S> {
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