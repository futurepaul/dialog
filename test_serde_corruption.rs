use serde::{Serialize, Deserialize};
use serde_json;

#[derive(Debug, Serialize, Deserialize)]
struct TestSignature {
    data: Vec<u8>,
}

fn main() {
    // Create a test signature with various byte values
    let original_bytes = vec![
        0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07,
        0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F,
        0x80, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87,
        0xF0, 0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7,
        0xF8, 0xF9, 0xFA, 0xFB, 0xFC, 0xFD, 0xFE, 0xFF,
    ];
    
    let test_sig = TestSignature { data: original_bytes.clone() };
    
    // Test 1: Direct serde_json serialization
    println!("=== Test 1: Direct serde_json ===");
    let json = serde_json::to_string(&test_sig).unwrap();
    println!("JSON representation: {}", json);
    
    let deserialized: TestSignature = serde_json::from_str(&json).unwrap();
    println!("Original bytes:     {:?}", original_bytes);
    println!("Deserialized bytes: {:?}", deserialized.data);
    println!("Bytes match: {}", original_bytes == deserialized.data);
    
    // Test 2: serde_json::to_vec (as used in memory_storage)
    println!("\n=== Test 2: serde_json::to_vec ===");
    let json_vec = serde_json::to_vec(&test_sig).unwrap();
    println!("JSON as bytes: {:?}", String::from_utf8_lossy(&json_vec));
    
    let deserialized2: TestSignature = serde_json::from_slice(&json_vec).unwrap();
    println!("Bytes match after to_vec: {}", original_bytes == deserialized2.data);
    
    // Test 3: Double serialization (simulating storage + persistence)
    println!("\n=== Test 3: Double serialization ===");
    // First serialization (write_key_package)
    let first_ser = serde_json::to_vec(&test_sig).unwrap();
    
    // Second serialization (persistence with base64)
    let base64_encoded = base64::encode(&first_ser);
    println!("Base64 encoded: {}", base64_encoded);
    
    // Deserialize back
    let decoded = base64::decode(&base64_encoded).unwrap();
    let final_deser: TestSignature = serde_json::from_slice(&decoded).unwrap();
    println!("Bytes match after double serialization: {}", original_bytes == final_deser.data);
}