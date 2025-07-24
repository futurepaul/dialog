#[cfg(test)]
mod tests {
    use super::super::crypto_provider::SqliteDialogMlsProvider;
    use super::super::constants::DEFAULT_CIPHERSUITE;
    use openmls::prelude::*;
    use openmls_basic_credential::SignatureKeyPair;
    use serde_json;
    
    #[test]
    fn test_key_package_serialization() {
        // Create crypto provider
        let crypto = SqliteDialogMlsProvider::new_in_memory().unwrap();
        
        // Create a credential with key
        let credential = BasicCredential::new(b"Test User".to_vec());
        let signature_keys = SignatureKeyPair::new(DEFAULT_CIPHERSUITE.signature_algorithm()).unwrap();
        
        let credential_with_key = CredentialWithKey {
            credential: credential.into(),
            signature_key: signature_keys.public().into(),
        };
        
        // Create a key package
        let key_package_bundle = KeyPackage::builder()
            .build(
                DEFAULT_CIPHERSUITE,
                &crypto,
                &signature_keys,
                credential_with_key.clone()
            )
            .unwrap();
        
        let key_package = key_package_bundle.key_package().clone();
        
        println!("Original key package created");
        
        // Test 1: Direct serialization of KeyPackage
        let serialized = serde_json::to_vec(&key_package).unwrap();
        println!("Serialized key package size: {} bytes", serialized.len());
        
        let deserialized: KeyPackage = serde_json::from_slice(&serialized).unwrap();
        println!("Deserialized key package");
        
        // Test 2: Verify the deserialized key package
        let key_package_in = KeyPackageIn::from(deserialized);
        
        match key_package_in.validate(&crypto, ProtocolVersion::default()) {
            Ok(_) => println!("✓ Validation passed after deserialization"),
            Err(e) => println!("✗ Validation failed: {:?}", e),
        }
        
        // Test 3: Double serialization (simulating storage + persistence)
        let first_ser = serde_json::to_vec(&key_package).unwrap();
        let base64_encoded = base64::encode(&first_ser);
        let decoded = base64::decode(&base64_encoded).unwrap();
        let final_deser: KeyPackage = serde_json::from_slice(&decoded).unwrap();
        
        let key_package_in2 = KeyPackageIn::from(final_deser);
        match key_package_in2.validate(&crypto, ProtocolVersion::default()) {
            Ok(_) => println!("✓ Validation passed after double serialization"),
            Err(e) => println!("✗ Validation failed after double serialization: {:?}", e),
        }
    }
}