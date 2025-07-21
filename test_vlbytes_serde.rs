use serde::{Serialize, Deserialize};
use serde_json;
use tls_codec::{VLBytes, TlsSerialize, TlsSize};

#[derive(Debug, Serialize, Deserialize)]
struct TestStruct {
    data: VLBytes,
}

fn main() {
    // Create some test data
    let original_bytes = vec![0x01, 0x02, 0x03, 0x04, 0x05, 0xFF, 0xAA, 0xBB];
    let vlbytes = VLBytes::from(original_bytes.clone());
    
    let test_struct = TestStruct { data: vlbytes };
    
    // Serialize to JSON
    let json = serde_json::to_string(&test_struct).unwrap();
    println!("Serialized JSON: {}", json);
    
    // Deserialize back
    let deserialized: TestStruct = serde_json::from_str(&json).unwrap();
    
    // Compare
    let deserialized_bytes: Vec<u8> = deserialized.data.as_slice().to_vec();
    println!("Original bytes: {:?}", original_bytes);
    println!("Deserialized bytes: {:?}", deserialized_bytes);
    println!("Bytes match: {}", original_bytes == deserialized_bytes);
}