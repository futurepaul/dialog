// Test to demonstrate the serialization issue with OpenMLS types

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
struct Signature(Vec<u8>);

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
struct LeafNode {
    credential: Vec<u8>,
    signature: Signature,
}

fn main() {
    println!("Testing OpenMLS-style serialization issue\n");
    
    // Create a leaf node with binary data
    let leaf = LeafNode {
        credential: vec![0x01, 0x02, 0x03, 0xFF, 0xFE],
        signature: Signature(vec![0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF]),
    };
    
    println!("Original leaf node:");
    println!("  Credential: {:?}", leaf.credential);
    println!("  Signature: {:?}", leaf.signature.0);
    
    // Simulate OpenMLS storage: serialize to JSON bytes
    let serialized = serde_json::to_vec(&leaf).unwrap();
    println!("\nSerialized to {} bytes", serialized.len());
    println!("JSON content: {}", String::from_utf8_lossy(&serialized));
    
    // Store in HashMap (like MemoryStorage does)
    let mut storage = HashMap::new();
    storage.insert(b"key".to_vec(), serialized);
    
    // Now simulate persistence layer
    println!("\n--- Simulating persistence layer ---");
    
    // The persistence layer base64 encodes everything
    let mut persistence_map = HashMap::new();
    for (k, v) in &storage {
        use base64::Engine;
        let encoded_key = base64::prelude::BASE64_STANDARD.encode(k);
        let encoded_value = base64::prelude::BASE64_STANDARD.encode(v);
        persistence_map.insert(encoded_key, encoded_value);
    }
    
    println!("Persisted {} entries", persistence_map.len());
    
    // Simulate loading from persistence
    let mut restored_storage = HashMap::new();
    for (k, v) in persistence_map {
        use base64::Engine;
        let decoded_key = base64::prelude::BASE64_STANDARD.decode(k).unwrap();
        let decoded_value = base64::prelude::BASE64_STANDARD.decode(v).unwrap();
        restored_storage.insert(decoded_key, decoded_value);
    }
    
    // Deserialize the leaf node
    let restored_bytes = restored_storage.get(b"key".as_ref()).unwrap();
    let restored_leaf: LeafNode = serde_json::from_slice(restored_bytes).unwrap();
    
    println!("\nRestored leaf node:");
    println!("  Credential: {:?}", restored_leaf.credential);
    println!("  Signature: {:?}", restored_leaf.signature.0);
    
    // Check if they match
    if leaf == restored_leaf {
        println!("\n✅ SUCCESS: Data preserved correctly!");
    } else {
        println!("\n❌ FAILURE: Data corrupted!");
    }
    
    // Now let's test what happens with double JSON encoding
    println!("\n--- Testing double JSON encoding (the bug?) ---");
    
    // First JSON encoding (what write_key_package does)
    let json1 = serde_json::to_vec(&leaf).unwrap();
    
    // Second JSON encoding (what the internal write method might do)
    let json2 = serde_json::to_vec(&json1).unwrap();
    println!("Double encoded to {} bytes", json2.len());
    println!("Double JSON: {}", String::from_utf8_lossy(&json2));
    
    // Try to decode
    let decoded1: Vec<u8> = serde_json::from_slice(&json2).unwrap();
    let decoded2: LeafNode = serde_json::from_slice(&decoded1).unwrap();
    
    if leaf == decoded2 {
        println!("✅ Double encoding still works");
    } else {
        println!("❌ Double encoding corrupted data");
    }
}