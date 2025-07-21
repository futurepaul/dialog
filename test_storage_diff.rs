fn main() {
    println!("\n=== STORAGE KEY GENERATION COMPARISON ===\n");
    
    // Simulate a hash reference (like what OpenMLS uses)
    let hash_ref_bytes = vec![0x88, 0x8f, 0xc1, 0x5e, 0x3a, 0x73, 0xa9, 0xd7];
    println!("Original hash_ref bytes: {:?}", hash_ref_bytes);
    println!("Original hash_ref hex: {}", hex::encode(&hash_ref_bytes));
    
    // How MemoryStorage serializes the key
    println!("\n--- MemoryStorage Approach ---");
    let json_key = serde_json::to_vec(&hash_ref_bytes).unwrap();
    println!("JSON serialized: {:?}", json_key);
    println!("JSON as string: {}", String::from_utf8_lossy(&json_key));
    
    // MemoryStorage then builds a composite key
    let label = b"KeyPackage";
    let version = 1u16;
    let mut memory_key = label.to_vec();
    memory_key.extend_from_slice(&json_key);
    memory_key.extend_from_slice(&version.to_be_bytes());
    
    println!("Final MemoryStorage key: {} bytes", memory_key.len());
    println!("Final MemoryStorage key hex: {}", hex::encode(&memory_key));
    
    // How SQLite stores it
    println!("\n--- SQLite Storage Approach ---");
    println!("SQLite stores hash_ref directly as BLOB");
    println!("SQLite key: {} bytes", hash_ref_bytes.len());
    println!("SQLite key hex: {}", hex::encode(&hash_ref_bytes));
    
    println!("\n--- Key Differences ---");
    println!("1. MemoryStorage uses JSON serialization + label + version");
    println!("2. SQLite stores the raw bytes directly");
    println!("3. Keys will NOT match between the two approaches!");
    
    // Show what happens when we try to look up
    println!("\n--- Lookup Implications ---");
    println!("If we store with one method and retrieve with another:");
    println!("- Store with key A, try to retrieve with key B = NOT FOUND");
    println!("- This could explain why key packages appear 'missing'");
}