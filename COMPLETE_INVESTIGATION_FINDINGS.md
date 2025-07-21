# Complete Investigation Findings: InvalidNodeSignature

## Executive Summary

The `InvalidNodeSignature` error occurs when Bob tries to verify Alice's commit leaf node signature in the ratchet tree during the `accept-invite` process. After extensive debugging with enhanced OpenMLS logging, we've identified this as likely an OpenMLS version-specific issue.

## Technical Details

### The Error Path
1. Alice creates a group and adds Bob via `add_members`
2. Alice's commit includes an UpdatePath with her new leaf node
3. This leaf node is included in the ratchet tree sent to Bob
4. Bob receives the welcome message and tries to reconstruct the group state
5. During ratchet tree verification, Bob fails to verify Alice's commit leaf node signature

### Debug Output Analysis

From our enhanced debugging:

```
🔍 OPENMLS: Verifying Commit signature at index 0
🔍 OPENMLS: Signature key: a18923f0e1914479de89ae23dcaf072d1e38f916bc56dd53052145b92e9b36b0
🔐 OPENMLS: verify_no_out called with label: LeafNodeTBS
❌ OPENMLS: Signature verification failed: InvalidSignature
```

Key findings:
- TreePosition matches when signing and verifying (same group_id, same leaf_index)
- Payload size matches (215 bytes)
- But signature verification still fails

### Root Cause Analysis

The signature verification fails despite matching TreePositions and payload sizes. This suggests:

1. **Signature Key Mismatch**: The public key in the leaf node doesn't match the private key used to sign it
2. **OpenMLS Bug**: This appears to be a bug in how OpenMLS handles commit leaf node signatures in cross-process scenarios

### Comparison with Working Implementations

- **Whitenoise**: Uses `nostr-mls` from rust-nostr
- **nostr-mls**: Uses OpenMLS commit `4cc0f594b11262083ad9827b3b2033052c6ef99f`
- **Our implementation**: Uses a local fork of OpenMLS

## Recommendations

### Immediate Fix Options

1. **Use nostr-mls OpenMLS version**: Switch to the exact OpenMLS commit that nostr-mls uses
   ```toml
   openmls = { git = "https://github.com/openmls/openmls", rev = "4cc0f594b11262083ad9827b3b2033052c6ef99f" }
   ```

2. **Disable ratchet tree extension**: Set `use_ratchet_tree_extension(false)`
   - Note: NIP-EE spec requires the ratchet tree extension, so this is not ideal

3. **Investigate nostr-mls patches**: Check if nostr-mls has any patches or workarounds

### Long-term Solutions

1. **Report to OpenMLS**: This appears to be an OpenMLS bug that should be reported upstream
2. **Consider using nostr-mls**: Instead of implementing MLS directly, use the battle-tested nostr-mls
3. **Add integration tests**: Create tests that run Alice and Bob as separate processes to catch async issues

## Test Results

Our investigation included:
- ✅ Enhanced OpenMLS internal debugging
- ✅ Cross-process scenario reproduction  
- ✅ TreePosition comparison during signing vs verification
- ✅ Signature key analysis
- ✅ Comparison with working implementations

## Critical Update: Storage Backend Difference

After further investigation, the key difference between our implementation and working implementations (nostr-mls/whitenoise) is:

### Storage Backends
- **nostr-mls/whitenoise**: Uses `openmls-sqlite-storage` - a proper database backend
- **Our implementation**: Uses `MemoryStorage` with custom serialization

### Why This Matters
The MemoryStorage serialization might be losing or corrupting critical cryptographic data during the serialize/deserialize cycle. Evidence:
- Works when persistence is disabled (no serialization)
- Fails when persistence is enabled (with serialization)
- The same OpenMLS version as nostr-mls didn't fix the issue

### The Real Problem
The issue is likely in the MemoryStorage's custom binary serialization (only available with `test-utils` feature):
- Mixes JSON serialization for individual items with binary serialization for the storage
- May not preserve all cryptographic data correctly
- Could have issues with concurrent access or data consistency

## Revised Recommendations

1. **Switch to SQLite storage**: Use the same storage backend as proven implementations
2. **Avoid MemoryStorage serialization**: If we must use MemoryStorage, don't serialize it
3. **Implement proper storage provider**: Create a storage provider that handles MLS data correctly

## Conclusion

The InvalidNodeSignature error is not just an OpenMLS version issue, but fundamentally a storage/persistence issue. The MemoryStorage with serialization is not suitable for production use with MLS cryptographic operations.