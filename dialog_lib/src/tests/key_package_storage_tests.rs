//! Comprehensive tests for key package storage and retrieval
//!
//! This module tests the key package storage system to ensure that:
//! 1. Key packages are properly stored during generation
//! 2. Key packages can be retrieved across different sessions
//! 3. Storage consistency is maintained between our extended storage and OpenMLS
//! 4. The restoration process works correctly

use std::sync::Arc;
use tempfile::TempDir;
use tokio;
use nostr::Keys;
use openmls_traits::storage::StorageProvider;
use crate::{
    mls_service::MlsService,
    UnifiedEventStore,
    mls_events_extended::*,
    debug::*,
};

/// Test helper to create a temporary MLS service
async fn create_test_mls_service() -> (MlsService, Arc<UnifiedEventStore>, TempDir) {
    let temp_dir = TempDir::new().unwrap();
    let keys = Keys::generate();
    let store = Arc::new(UnifiedEventStore::new(temp_dir.path(), keys.clone()).unwrap());
    let service = MlsService::new_with_restoration(store.clone(), keys).await.unwrap();
    
    (service, store, temp_dir)
}

#[tokio::test]
async fn test_key_package_generation_and_storage() {
    set_debug_handler(Box::new(StdoutDebugHandler::new(true)));
    
    let (service, store, _temp_dir) = create_test_mls_service().await;
    
    // Generate a key package
    let result = service.generate_key_package().await.unwrap();
    
    // Verify the key package was generated
    assert!(!result.serialized_key_package.is_empty());
    
    // Check that the key package is stored in our extended storage
    let bundles = load_user_key_packages(&store).await.unwrap();
    assert_eq!(bundles.len(), 1);
    
    // Verify the bundle contains the expected data
    let bundle = &bundles[0];
    assert_eq!(bundle.key_package, result.serialized_key_package);
    assert!(!bundle.hash_ref.is_empty());
    
    eprintln!("✓ Key package generation and storage test passed");
}

#[tokio::test]
async fn test_key_package_accessibility_in_openmls() {
    set_debug_handler(Box::new(StdoutDebugHandler::new(true)));
    
    let (service, store, _temp_dir) = create_test_mls_service().await;
    
    // Generate a key package
    let result = service.generate_key_package().await.unwrap();
    
    // Parse the key package to get the hash reference
    use openmls::prelude::*;
    use openmls::prelude::tls_codec::Deserialize;
    
    let key_package_in = KeyPackageIn::tls_deserialize(&mut result.serialized_key_package.as_slice()).unwrap();
    let key_package = key_package_in.validate(service.provider().crypto(), ProtocolVersion::default()).unwrap();
    let hash_ref = key_package.hash_ref(service.provider().crypto()).unwrap();
    
    // Verify the key package is accessible through OpenMLS storage
    let retrieved_bundle = service.provider().storage()
        .key_package::<_, openmls::prelude::KeyPackageBundle>(&hash_ref)
        .unwrap();
    
    assert!(retrieved_bundle.is_some());
    
    eprintln!("✓ Key package accessibility in OpenMLS test passed");
}

#[tokio::test]
async fn test_key_package_restoration_across_sessions() {
    set_debug_handler(Box::new(StdoutDebugHandler::new(true)));
    
    let temp_dir = TempDir::new().unwrap();
    let keys = Keys::generate();
    
    // Session 1: Generate key packages
    {
        let store = Arc::new(UnifiedEventStore::new(temp_dir.path(), keys.clone()).unwrap());
        let service = MlsService::new_with_restoration(store.clone(), keys.clone()).await.unwrap();
        
        // Generate multiple key packages
        service.generate_key_package().await.unwrap();
        service.generate_key_package().await.unwrap();
        service.generate_key_package().await.unwrap();
        
        // Verify they're stored
        let bundles = load_user_key_packages(&store).await.unwrap();
        assert_eq!(bundles.len(), 3);
    }
    
    // Session 2: New service instance should restore key packages
    {
        let store = Arc::new(UnifiedEventStore::new(temp_dir.path(), keys.clone()).unwrap());
        let service = MlsService::new_with_restoration(store.clone(), keys.clone()).await.unwrap();
        
        // Verify key packages are restored
        let bundles = load_user_key_packages(&store).await.unwrap();
        assert_eq!(bundles.len(), 3);
        
        // Verify they're accessible in OpenMLS storage
        for bundle in &bundles {
            use openmls::prelude::*;
            use openmls::prelude::tls_codec::Deserialize;
            
            let key_package_in = KeyPackageIn::tls_deserialize(&mut bundle.key_package.as_slice()).unwrap();
            let key_package = key_package_in.validate(service.provider().crypto(), ProtocolVersion::default()).unwrap();
            let hash_ref = key_package.hash_ref(service.provider().crypto()).unwrap();
            
            // This should succeed if restoration worked
            let retrieved_bundle = service.provider().storage()
                .key_package::<_, openmls::prelude::KeyPackageBundle>(&hash_ref)
                .unwrap();
            
            assert!(retrieved_bundle.is_some());
        }
    }
    
    eprintln!("✓ Key package restoration across sessions test passed");
}

#[tokio::test]
async fn test_storage_consistency_verification() {
    set_debug_handler(Box::new(StdoutDebugHandler::new(true)));
    
    let (service, store, _temp_dir) = create_test_mls_service().await;
    
    // Generate key packages
    service.generate_key_package().await.unwrap();
    service.generate_key_package().await.unwrap();
    
    // Load bundles from our extended storage
    let bundles = load_user_key_packages(&store).await.unwrap();
    assert_eq!(bundles.len(), 2);
    
    // Verify each bundle is consistent between our storage and OpenMLS
    for bundle in &bundles {
        use openmls::prelude::*;
        use openmls::prelude::tls_codec::Deserialize;
        
        // Parse the key package
        let key_package_in = KeyPackageIn::tls_deserialize(&mut bundle.key_package.as_slice()).unwrap();
        let key_package = key_package_in.validate(service.provider().crypto(), ProtocolVersion::default()).unwrap();
        let hash_ref = key_package.hash_ref(service.provider().crypto()).unwrap();
        
        // Verify hash reference consistency
        assert_eq!(hash_ref.as_slice(), bundle.hash_ref.as_slice());
        
        // Verify it's accessible in OpenMLS
        let retrieved_bundle = service.provider().storage()
            .key_package::<_, openmls::prelude::KeyPackageBundle>(&hash_ref)
            .unwrap();
        
        assert!(retrieved_bundle.is_some());
    }
    
    eprintln!("✓ Storage consistency verification test passed");
}

#[tokio::test]
async fn test_key_package_expiry_handling() {
    set_debug_handler(Box::new(StdoutDebugHandler::new(true)));
    
    let (service, store, _temp_dir) = create_test_mls_service().await;
    
    // Generate key packages
    service.generate_key_package().await.unwrap();
    
    // Load bundles
    let bundles = load_user_key_packages(&store).await.unwrap();
    assert_eq!(bundles.len(), 1);
    
    // Verify the bundle has a reasonable expiry time (future)
    let bundle = &bundles[0];
    assert!(bundle.expiry.as_u64() > nostr::Timestamp::now().as_u64());
    
    // The expiry should be approximately 30 days in the future (give or take for test timing)
    let expected_expiry = nostr::Timestamp::now().as_u64() + 86400 * 30;
    let actual_expiry = bundle.expiry.as_u64();
    let diff = if actual_expiry > expected_expiry {
        actual_expiry - expected_expiry
    } else {
        expected_expiry - actual_expiry
    };
    
    // Allow for some variance due to test execution time
    assert!(diff < 3600); // Within 1 hour
    
    eprintln!("✓ Key package expiry handling test passed");
}

#[tokio::test]
async fn test_multiple_key_packages_storage() {
    set_debug_handler(Box::new(StdoutDebugHandler::new(true)));
    
    let (service, store, _temp_dir) = create_test_mls_service().await;
    
    // Generate multiple key packages
    let mut results = Vec::new();
    for i in 0..5 {
        let result = service.generate_key_package().await.unwrap();
        results.push(result);
        eprintln!("Generated key package {}", i + 1);
        
        // Delay to ensure different timestamps (nostr timestamps have second precision)
        tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;
    }
    
    // Verify all are stored
    let bundles = load_user_key_packages(&store).await.unwrap();
    
    // Debug: Check all events of kind 30001
    use nostr::Filter;
    let debug_filter = Filter::new()
        .kind(crate::event_kinds::MLS_KEY_PACKAGE_BUNDLE)
        .author(store.keys().public_key());
    let all_events = store.query_events(debug_filter).await.unwrap();
    eprintln!("DEBUG: Found {} total events of kind 30001", all_events.len());
    
    // Also check the raw backend
    let all_events_raw = store.backend().get_all_events().unwrap();
    let kind_30001_events: Vec<_> = all_events_raw.iter()
        .filter(|e| e.kind == crate::event_kinds::MLS_KEY_PACKAGE_BUNDLE)
        .collect();
    eprintln!("DEBUG: Found {} raw events of kind 30001 in backend", kind_30001_events.len());
    
    // Debug raw events
    for (i, event) in kind_30001_events.iter().enumerate() {
        eprintln!("  Raw Event {}: id={}, created_at={}", i + 1, event.id, event.created_at);
    }
    
    for (i, event) in all_events.iter().enumerate() {
        eprintln!("  Event {}: id={}, created_at={}", i + 1, event.id, event.created_at);
        // Look for d tag
        for tag in event.tags.iter() {
            let tag_kind = tag.kind();
            if tag_kind == nostr::TagKind::d() {
                eprintln!("    d-tag: {:?}", tag.content());
            }
        }
    }
    
    eprintln!("Expected 5 bundles, found {}", bundles.len());
    for (i, bundle) in bundles.iter().enumerate() {
        eprintln!("Bundle {}: hash={}", i+1, hex::encode(&bundle.hash_ref));
    }
    assert_eq!(bundles.len(), 5);
    
    // Verify each one is accessible in OpenMLS
    for (i, bundle) in bundles.iter().enumerate() {
        use openmls::prelude::*;
        use openmls::prelude::tls_codec::Deserialize;
        
        let key_package_in = KeyPackageIn::tls_deserialize(&mut bundle.key_package.as_slice()).unwrap();
        let key_package = key_package_in.validate(service.provider().crypto(), ProtocolVersion::default()).unwrap();
        let hash_ref = key_package.hash_ref(service.provider().crypto()).unwrap();
        
        let retrieved_bundle = service.provider().storage()
            .key_package::<_, openmls::prelude::KeyPackageBundle>(&hash_ref)
            .unwrap();
        
        assert!(retrieved_bundle.is_some());
        eprintln!("✓ Key package {} is accessible in OpenMLS", i + 1);
    }
    
    eprintln!("✓ Multiple key packages storage test passed");
}

#[tokio::test]
async fn test_key_package_uniqueness() {
    set_debug_handler(Box::new(StdoutDebugHandler::new(true)));
    
    let (service, store, _temp_dir) = create_test_mls_service().await;
    
    // Generate multiple key packages
    let mut hash_refs = std::collections::HashSet::new();
    
    for i in 0..5 {
        let result = service.generate_key_package().await.unwrap();
        
        // Parse to get hash reference
        use openmls::prelude::*;
        use openmls::prelude::tls_codec::Deserialize;
        
        let key_package_in = KeyPackageIn::tls_deserialize(&mut result.serialized_key_package.as_slice()).unwrap();
        let key_package = key_package_in.validate(service.provider().crypto(), ProtocolVersion::default()).unwrap();
        let hash_ref = key_package.hash_ref(service.provider().crypto()).unwrap();
        
        // Verify uniqueness
        assert!(hash_refs.insert(hash_ref.as_slice().to_vec()));
        eprintln!("Key package {} has unique hash reference", i + 1);
    }
    
    eprintln!("✓ Key package uniqueness test passed");
}