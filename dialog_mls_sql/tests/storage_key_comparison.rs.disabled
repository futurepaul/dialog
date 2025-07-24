use openmls_traits::storage::*;
use openmls_memory_storage::MemoryStorage;

#[test]
fn test_storage_key_generation() {
    eprintln!("\n=== STORAGE KEY GENERATION TEST ===\n");
    
    // Create a fake hash reference
    let hash_ref_bytes = vec![0x88, 0x8f, 0xc1, 0x5e, 0x3a, 0x73, 0xa9, 0xd7];
    
    // How MemoryStorage would serialize it
    let json_serialized = serde_json::to_vec(&hash_ref_bytes).unwrap();
    eprintln!("JSON serialized hash_ref: {:?}", json_serialized);
    eprintln!("JSON as string: {}", String::from_utf8_lossy(&json_serialized));
    
    // Build the storage key as MemoryStorage does
    let label = b"KeyPackage";
    let version = 1u16;
    
    let mut storage_key = label.to_vec();
    storage_key.extend_from_slice(&json_serialized);
    storage_key.extend_from_slice(&version.to_be_bytes());
    
    eprintln!("MemoryStorage key (hex): {}", hex::encode(&storage_key));
    eprintln!("MemoryStorage key length: {} bytes", storage_key.len());
    
    // How SQLite would store it (direct bytes)
    eprintln!("\nSQLite would store hash_ref directly as: {:?}", hash_ref_bytes);
    eprintln!("SQLite key (hex): {}", hex::encode(&hash_ref_bytes));
    eprintln!("SQLite key length: {} bytes", hash_ref_bytes.len());
    
    // Show the difference
    eprintln!("\nDifference: MemoryStorage adds JSON encoding + label + version");
    eprintln!("This could cause keys to not match between storage and retrieval!");
}