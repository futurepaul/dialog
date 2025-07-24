# Fix for OpenMLS Memory Storage Binary Data Corruption

## Problem
The current memory storage implementation uses `serde_json` to serialize all data, including binary data like cryptographic signatures and credentials. When `Vec<u8>` is serialized by serde_json, it becomes a JSON array of numbers (e.g., `[72, 101, 108, 108, 111]`), which can corrupt binary data and cause InvalidNodeSignature errors.

## Root Cause
1. The `Entity` trait requires `Serialize + DeserializeOwned`
2. There's a blanket implementation: `impl<const VERSION: u16> Entity<VERSION> for Vec<u8> {}`
3. serde_json serializes `Vec<u8>` as JSON arrays, not as base64-encoded strings
4. This representation can be lossy and inefficient for binary data

## Solution
Instead of storing raw JSON-serialized data, we need to ensure binary data is properly encoded. There are several approaches:

### Option 1: Use Base64 Encoding in Storage Layer
Modify the memory storage to detect binary data and encode it properly:

```rust
// In memory_storage/src/lib.rs

// Helper to wrap binary data for proper serialization
#[derive(Serialize, Deserialize)]
struct BinaryWrapper(#[serde(with = "base64")] Vec<u8>);

// Modify the write method to handle binary data
fn write<const VERSION: u16>(
    &self,
    label: &[u8],
    key: &[u8],
    value: Vec<u8>,
) -> Result<(), <Self as StorageProvider<CURRENT_VERSION>>::Error> {
    let mut values = self.values.write().unwrap();
    let storage_key = build_key_from_vec::<VERSION>(label, key.to_vec());
    
    // Store the raw bytes directly without JSON serialization
    values.insert(storage_key, value);
    Ok(())
}
```

### Option 2: Use a Different Serialization Format
Replace serde_json with a binary-safe format like bincode or MessagePack:

```rust
// Replace serde_json calls with bincode
let value = bincode::serialize(&key_package)?;
// ...
let key_package: KeyPackage = bincode::deserialize(value)?;
```

### Option 3: Create Custom Serde Implementations
Add custom serde implementations for types containing binary data:

```rust
mod base64_serde {
    use serde::{Deserialize, Deserializer, Serializer};
    use base64::{Engine as _, engine::general_purpose};
    
    pub fn serialize<S>(bytes: &Vec<u8>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&general_purpose::STANDARD.encode(bytes))
    }
    
    pub fn deserialize<'de, D>(deserializer: D) -> Result<Vec<u8>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        general_purpose::STANDARD
            .decode(s)
            .map_err(serde::de::Error::custom)
    }
}
```

## Recommended Fix
The simplest and most effective fix is **Option 1** - modify the storage layer to store raw bytes directly without JSON serialization for the values, while keeping JSON serialization only for keys. This maintains compatibility while fixing the binary data corruption issue.

The key insight is that the `HashMap<Vec<u8>, Vec<u8>>` in MemoryStorage already stores raw bytes - the problem occurs when we serialize the values before storing them. We should store the serialized data as-is without double-serialization through JSON.

## Implementation Steps
1. Remove JSON serialization from value storage in the `write` method
2. Update the `read` method to deserialize directly from stored bytes
3. Keep JSON serialization only for keys and structured data like lists
4. Test with binary data to ensure signatures are preserved correctly