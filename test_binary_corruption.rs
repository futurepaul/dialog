use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, PartialEq)]
struct TestStruct {
    name: String,
    signature: Vec<u8>,
}

fn main() {
    // Create test data with binary signature
    let original = TestStruct {
        name: "test".to_string(),
        signature: vec![0x00, 0x01, 0x02, 0x80, 0xFF, 0xFE, 0xFD],
    };
    
    println!("Original signature: {:?}", original.signature);
    
    // Serialize to JSON
    let json = serde_json::to_string(&original).unwrap();
    println!("JSON: {}", json);
    
    // Deserialize back
    let deserialized: TestStruct = serde_json::from_str(&json).unwrap();
    println!("Deserialized signature: {:?}", deserialized.signature);
    
    // Check if they match
    if original == deserialized {
        println!("✅ Signatures match!");
    } else {
        println!("❌ Signatures don't match!");
    }
    
    // Now test with base64 encoding
    println!("\n--- Testing with base64 encoding ---");
    
    #[derive(Debug, Serialize, Deserialize, PartialEq)]
    struct TestStructBase64 {
        name: String,
        #[serde(with = "base64_serde")]
        signature: Vec<u8>,
    }
    
    mod base64_serde {
        use serde::{Deserialize, Deserializer, Serializer};
        use base64::Engine;
        
        pub fn serialize<S>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error>
        where
            S: Serializer,
        {
            serializer.serialize_str(&base64::prelude::BASE64_STANDARD.encode(bytes))
        }
        
        pub fn deserialize<'de, D>(deserializer: D) -> Result<Vec<u8>, D::Error>
        where
            D: Deserializer<'de>,
        {
            use serde::de::Error;
            let s = String::deserialize(deserializer)?;
            base64::prelude::BASE64_STANDARD
                .decode(s)
                .map_err(D::Error::custom)
        }
    }
    
    let original_b64 = TestStructBase64 {
        name: "test".to_string(),
        signature: vec![0x00, 0x01, 0x02, 0x80, 0xFF, 0xFE, 0xFD],
    };
    
    let json_b64 = serde_json::to_string(&original_b64).unwrap();
    println!("JSON with base64: {}", json_b64);
    
    let deserialized_b64: TestStructBase64 = serde_json::from_str(&json_b64).unwrap();
    
    if original_b64 == deserialized_b64 {
        println!("✅ Base64 signatures match!");
    } else {
        println!("❌ Base64 signatures don't match!");
    }
}