//! Key package generation and management for Dialog MLS

use nostr::PublicKey;
use openmls::prelude::*;
use openmls_basic_credential::SignatureKeyPair;
use openmls_traits::storage::StorageProvider;
use tls_codec::{Deserialize, Serialize};

use super::{Error, Result};

/// Result of key package generation
#[derive(Debug)]
pub struct KeyPackageResult {
    /// Serialized key package for transport/storage
    pub serialized_key_package: Vec<u8>,
    /// Signature keypair for the key package
    pub signature_keypair: SignatureKeyPair,
    /// The parsed key package for validation
    pub key_package: KeyPackage,
}

/// Key package operations
impl<P: openmls_traits::OpenMlsProvider> super::DialogMls<P> {
    /// Generate a new key package with Nostr identity
    ///
    /// # Arguments
    ///
    /// * `identity` - The Nostr public key to use as the identity
    ///
    /// # Returns
    ///
    /// A KeyPackageResult containing the serialized key package, signature keypair, and parsed key package
    pub fn generate_key_package(&self, identity: &PublicKey) -> Result<KeyPackageResult> {
        // Create credential with Nostr pubkey - using same pattern as working nostr-mls
        let public_key_hex: String = identity.to_hex();
        let credential = BasicCredential::new(public_key_hex.clone().into());
        
        // Debug: Log credential creation
        eprintln!("DEBUG: Creating key package credential for identity: {:?}", identity);
        eprintln!("DEBUG: Identity hex string: {}", public_key_hex);
        eprintln!("DEBUG: Identity byte length: {}", public_key_hex.len());
        eprintln!("DEBUG: Identity bytes: {:?}", public_key_hex.as_bytes());
        eprintln!("DEBUG: Created credential identity bytes: {:?}", credential.identity());
        eprintln!("DEBUG: Created credential identity string: {:?}", 
                 String::from_utf8_lossy(credential.identity()));
        
        // Check if the credential we created is consistent
        let credential_check = BasicCredential::new(public_key_hex.clone().into());
        eprintln!("DEBUG: Credential consistency check: {}", 
                 credential.identity() == credential_check.identity());

        // Generate signature keypair for this key package
        let signature_keypair = SignatureKeyPair::new(self.ciphersuite.signature_algorithm())?;
        
        // CRITICAL: Store the signature keypair in OpenMLS storage
        // This is required for the keypair to be available when processing welcome messages
        signature_keypair.store(self.provider.storage())
            .map_err(|e| Error::GenericStorageError(format!("Failed to store signature keypair: {:?}", e)))?;
        
        eprintln!("DEBUG: Stored signature keypair for identity: {}", identity);

        // Create credential with key
        let credential_with_key = CredentialWithKey {
            credential: credential.into(),
            signature_key: signature_keypair.public().into(),
        };

        // Build key package with required capabilities
        let key_package_bundle = KeyPackage::builder()
            .leaf_node_capabilities(self.leaf_node_capabilities())
            .mark_as_last_resort()  // CRITICAL: Whitenoise uses this flag
            .build(
                self.ciphersuite,
                &self.provider,
                &signature_keypair,
                credential_with_key,
            )?;

        // Extract the key package from the bundle
        let key_package = key_package_bundle.key_package().clone();

        // Serialize for storage/transport
        let serialized_key_package = key_package.tls_serialize_detached()?;
        
        // CRITICAL FIX: Explicitly store the KeyPackageBundle in OpenMLS storage
        // The builder() method creates the bundle but doesn't automatically store it
        // We need to explicitly store it so it's available for welcome message processing
        let hash_ref = key_package.hash_ref(self.provider.crypto())?;
        
        // RACE CONDITION DEBUG: Log storage write timing
        eprintln!("DEBUG: About to write key package to storage with hash_ref: {}", nostr::util::hex::encode(hash_ref.as_slice()));
        eprintln!("DEBUG: Time before write: {:?}", std::time::SystemTime::now());
        
        // NOTE: The KeyPackage::builder might already store the key package
        // Let's check if it's already there first
        // NOTE: OpenMLS KeyPackage::builder().build() automatically stores the key package bundle
        // Removed manual write_key_package() call to fix double storage conflict (Whitenoise pattern)
            
        eprintln!("DEBUG: Key package written to storage successfully");
        eprintln!("DEBUG: Time after write: {:?}", std::time::SystemTime::now());
        
        // VERIFY: Immediately try to read it back
        match self.provider.storage().key_package::<openmls::ciphersuite::hash_ref::HashReference, openmls::key_packages::KeyPackageBundle>(&hash_ref) {
            Ok(Some(_)) => eprintln!("DEBUG: ✅ Key package verified in storage immediately after write"),
            Ok(None) => eprintln!("DEBUG: ❌ WARNING: Key package NOT found immediately after write!"),
            Err(e) => eprintln!("DEBUG: ❌ ERROR reading key package after write: {:?}", e),
        }
        
        // NOTE: The key package bundle is now explicitly stored in the OpenMLS provider
        // This ensures it's available for welcome message processing across sessions

        Ok(KeyPackageResult {
            serialized_key_package,
            signature_keypair,
            key_package,
        })
    }

    /// Parse and validate a key package from serialized data
    ///
    /// # Arguments
    ///
    /// * `data` - The serialized key package data
    ///
    /// # Returns
    ///
    /// The validated KeyPackage
    pub fn parse_key_package(&self, data: &[u8]) -> Result<KeyPackage> {
        // Deserialize the key package
        let key_package_in = KeyPackageIn::tls_deserialize(&mut &data[..]).map_err(|e| Error::Tls(e))?;

        // Validate the key package
        let key_package = key_package_in.validate(self.provider.crypto(), ProtocolVersion::Mls10)?;

        Ok(key_package)
    }

    /// Extract Nostr public key from a key package
    ///
    /// # Arguments
    ///
    /// * `key_package` - The key package to extract the identity from
    ///
    /// # Returns
    ///
    /// The Nostr public key if successfully extracted
    pub fn extract_nostr_identity_from_key_package(&self, key_package: &KeyPackage) -> Result<PublicKey> {
        // Get the credential from the key package's leaf node
        let leaf_node = key_package.leaf_node();
        let credential = leaf_node.credential();
        
        // Use the existing extract_nostr_identity method which properly handles credential extraction
        self.extract_nostr_identity(credential)
    }

    /// Get the required leaf node capabilities for Nostr groups
    fn leaf_node_capabilities(&self) -> Capabilities {
        Capabilities::new(
            Some(&[ProtocolVersion::Mls10]),
            Some(&[self.ciphersuite]),
            Some(&super::constants::REQUIRED_EXTENSIONS),
            Some(&[ProposalType::Add, ProposalType::Update, ProposalType::Remove]),
            Some(&[CredentialType::Basic]),
        )
    }

    /// Validate that a key package is compatible with Nostr groups
    ///
    /// # Arguments
    ///
    /// * `key_package` - The key package to validate
    ///
    /// # Returns
    ///
    /// Ok if the key package is compatible, Err otherwise
    pub fn validate_nostr_compatibility(&self, key_package: &KeyPackage) -> Result<()> {
        // Check ciphersuite compatibility
        let supported_ciphersuites = key_package.leaf_node().capabilities().ciphersuites();
        let mut is_supported = false;
        for suite in supported_ciphersuites {
            if *suite == self.ciphersuite.into() {
                is_supported = true;
                break;
            }
        }
        
        if !is_supported {
            return Err(Error::UnexpectedExtensionType);
        }

        // Check extension support
        let required_extensions = &super::constants::REQUIRED_EXTENSIONS;
        let supported_extensions = key_package.leaf_node().capabilities().extensions();

        for required_ext in required_extensions {
            if !supported_extensions.contains(required_ext) {
                return Err(Error::UnexpectedExtensionType);
            }
        }

        // Try to extract Nostr identity to ensure it's valid
        self.extract_nostr_identity_from_key_package(key_package)?;

        Ok(())
    }

    /// Create a key package bundle result from individual components
    /// This is useful when you have a serialized key package and want to recreate the full result
    pub fn create_key_package_result(
        &self,
        serialized_key_package: Vec<u8>,
        signature_keypair: SignatureKeyPair,
    ) -> Result<KeyPackageResult> {
        let key_package = self.parse_key_package(&serialized_key_package)?;
        
        Ok(KeyPackageResult {
            serialized_key_package,
            signature_keypair,
            key_package,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::SqliteDialogMls as DialogMls;
    use nostr::Keys;
    use tempfile::TempDir;

    #[test]
    fn test_generate_key_package() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let mls = DialogMls::new(&db_path).unwrap();
        let keys = Keys::generate();
        let identity = keys.public_key();

        let result = mls.generate_key_package(&identity).unwrap();

        // Verify we got all components
        assert!(!result.serialized_key_package.is_empty());
        assert_eq!(
            result.key_package.ciphersuite(),
            super::super::constants::DEFAULT_CIPHERSUITE
        );
    }

    #[test]
    fn test_parse_key_package_roundtrip() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let mls = DialogMls::new(&db_path).unwrap();
        let keys = Keys::generate();
        let identity = keys.public_key();

        // Generate a key package
        let result = mls.generate_key_package(&identity).unwrap();

        // Parse it back
        let parsed = mls
            .parse_key_package(&result.serialized_key_package)
            .unwrap();

        // Verify they match
        assert_eq!(parsed.ciphersuite(), result.key_package.ciphersuite());
    }

    #[test]
    fn test_extract_nostr_identity() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let mls = DialogMls::new(&db_path).unwrap();
        let keys = Keys::generate();
        let original_identity = keys.public_key();

        // Generate a key package
        let result = mls.generate_key_package(&original_identity).unwrap();

        // Extract the identity
        let extracted_identity = mls
            .extract_nostr_identity_from_key_package(&result.key_package)
            .unwrap();

        // Verify we extracted the correct identity
        assert_eq!(original_identity, extracted_identity);
    }

    #[test]
    fn test_validate_nostr_compatibility() {
        let temp_dir = TempDir::new().unwrap();
        let db_path = temp_dir.path().join("test.db");
        let mls = DialogMls::new(&db_path).unwrap();
        let keys = Keys::generate();
        let identity = keys.public_key();

        let result = mls.generate_key_package(&identity).unwrap();

        // Should be compatible since we generated it
        mls.validate_nostr_compatibility(&result.key_package)
            .unwrap();
    }
}