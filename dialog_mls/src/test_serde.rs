#[cfg(test)]
mod tests {
    use serde::{Serialize, Deserialize};
    use serde_json;

    #[test]
    fn test_serde_json_binary_data() {
        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct TestStruct {
            data: Vec<u8>,
        }

        // Create test data with various byte values including high bytes
        let original_bytes = vec![
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07,
            0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F,
            0x80, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87,
            0xF0, 0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7,
            0xF8, 0xF9, 0xFA, 0xFB, 0xFC, 0xFD, 0xFE, 0xFF,
        ];

        let test_struct = TestStruct { data: original_bytes.clone() };

        // Test 1: serde_json::to_vec (as used in memory_storage)
        let json_vec = serde_json::to_vec(&test_struct).unwrap();
        println!("JSON as string: {}", String::from_utf8_lossy(&json_vec));
        
        let deserialized: TestStruct = serde_json::from_slice(&json_vec).unwrap();
        assert_eq!(test_struct, deserialized, "Direct serialization failed");

        // Test 2: Double serialization (simulating storage + persistence)
        let first_ser = serde_json::to_vec(&test_struct).unwrap();
        let base64_encoded = base64::encode(&first_ser);
        let decoded = base64::decode(&base64_encoded).unwrap();
        let final_deser: TestStruct = serde_json::from_slice(&decoded).unwrap();
        
        assert_eq!(test_struct, final_deser, "Double serialization failed");
        
        // Print the JSON representation to see how binary data is encoded
        let json_string = serde_json::to_string(&test_struct).unwrap();
        println!("JSON representation: {}", json_string);
        
        // Check if any bytes are corrupted
        for (i, (orig, deser)) in original_bytes.iter().zip(final_deser.data.iter()).enumerate() {
            if orig != deser {
                println!("Byte {} differs: original 0x{:02X}, deserialized 0x{:02X}", i, orig, deser);
            }
        }
    }
}