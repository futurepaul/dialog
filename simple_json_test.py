#!/usr/bin/env python3
import json
import base64

# Test binary data corruption with JSON
binary_data = bytes([0x00, 0x01, 0x02, 0x80, 0xFF, 0xFE, 0xFD])
print(f"Original binary: {binary_data.hex()}")

# Try JSON with raw bytes (will fail)
try:
    data = {"signature": binary_data}
    json_str = json.dumps(data)
    print("JSON encoding of bytes succeeded (shouldn't happen)")
except TypeError as e:
    print(f"✅ JSON can't encode raw bytes: {e}")

# JSON with byte array
data = {"signature": list(binary_data)}
json_str = json.dumps(data)
print(f"\nJSON with byte array: {json_str}")

# Decode back
decoded = json.loads(json_str)
decoded_bytes = bytes(decoded["signature"])
print(f"Decoded binary: {decoded_bytes.hex()}")

if binary_data == decoded_bytes:
    print("✅ Binary data preserved!")
else:
    print("❌ Binary data corrupted!")

# Now with base64
print("\n--- With base64 encoding ---")
data_b64 = {"signature": base64.b64encode(binary_data).decode('ascii')}
json_b64 = json.dumps(data_b64)
print(f"JSON with base64: {json_b64}")

decoded_b64 = json.loads(json_b64)
decoded_bytes_b64 = base64.b64decode(decoded_b64["signature"])
print(f"Decoded binary: {decoded_bytes_b64.hex()}")

if binary_data == decoded_bytes_b64:
    print("✅ Base64 preserved binary data!")
else:
    print("❌ Base64 corrupted data!")