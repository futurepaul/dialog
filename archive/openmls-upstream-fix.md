# OpenMLS Memory Storage Fix Proposal

## Problem

The memory storage has an InvalidNodeSignature error when persistence is enabled due to data corruption during serialization.

## Root Cause

The storage performs multiple layers of encoding:
1. Entity types are serialized to JSON (which converts Vec<u8> to arrays)
2. The persistence layer base64-encodes these JSON bytes
3. Binary cryptographic data (signatures, keys) gets corrupted in this process

## Proposed Fix (Most Upstream-Acceptable)

### Option 1: Use Custom Serde for Binary Data (Minimal Change)

Add a serde helper module that properly handles binary data:

```rust
// memory_storage/src/serde_binary.rs
use serde::{Deserialize, Deserializer, Serializer};
use serde::de::Error;

pub fn serialize<S>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    if serializer.is_human_readable() {
        // For JSON, use base64
        use base64::Engine;
        serializer.serialize_str(&base64::engine::general_purpose::STANDARD.encode(bytes))
    } else {
        // For binary formats, use raw bytes
        serializer.serialize_bytes(bytes)
    }
}

pub fn deserialize<'de, D>(deserializer: D) -> Result<Vec<u8>, D::Error>
where
    D: Deserializer<'de>,
{
    if deserializer.is_human_readable() {
        // From JSON/base64
        use base64::Engine;
        let s = String::deserialize(deserializer)?;
        base64::engine::general_purpose::STANDARD
            .decode(s)
            .map_err(D::Error::custom)
    } else {
        // From binary format
        Vec::<u8>::deserialize(deserializer)
    }
}
```

Then update types that contain binary data to use this:

```rust
#[derive(Serialize, Deserialize)]
pub struct KeyPackageBundle {
    pub key_package: KeyPackage,
    #[serde(with = "serde_binary")]
    pub private_init_key: HpkePrivateKey,
    #[serde(with = "serde_binary")]
    pub private_encryption_key: EncryptionPrivateKey,
}
```

### Option 2: Use MessagePack Instead of JSON (Better Performance)

Replace JSON with MessagePack for internal storage:

```rust
// In write method
let value = rmp_serde::to_vec(&entity)?;

// In read method  
rmp_serde::from_slice(value)?
```

MessagePack handles binary data natively without corruption.

### Option 3: Separate Binary Storage (Most Robust)

Store metadata in JSON but binary data separately:

```rust
struct StorageEntry {
    metadata: serde_json::Value,
    binary_data: HashMap<String, Vec<u8>>,
}
```

## Recommendation

**Option 1** is the most upstream-acceptable because:
- Minimal breaking changes
- Maintains JSON format for debugging
- Only touches the specific types that have issues
- Can be implemented incrementally

The fix ensures binary cryptographic data is preserved exactly while maintaining human-readable JSON for debugging.