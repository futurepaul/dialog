# Signature Investigation Summary

## Root Cause Identified

The InvalidNodeSignature error occurs when Bob tries to verify Alice's commit leaf node signature in the ratchet tree.

### Key Findings:

1. **TreePosition Consistency**: The TreePosition used when signing and verifying matches exactly:
   - Group ID: Same
   - Leaf Index: 0 
   - Serialized payload: 215 bytes in both cases

2. **Signature Keys**:
   - Alice's MLS signature key: `a18923f0e1914479de89ae23dcaf072d1e38f916bc56dd53052145b92e9b36b0`
   - This is the key in the commit leaf node that Bob is trying to verify

3. **The Real Issue**: 
   The signature was created with Alice's private key, but the public key in the leaf node doesn't match the private key that was used to sign it.

## Hypothesis

This appears to be an OpenMLS bug where:
1. When creating a commit with `add_members`, Alice creates a new leaf node with updated keys
2. The leaf node is signed with Alice's current signing key
3. But the leaf node contains a NEW public key (from the commit)
4. When Bob verifies, he uses the public key from the leaf node (the new one)
5. But the signature was created with the old private key
6. This causes a key mismatch and signature verification failure

## Next Steps

1. We need to verify if Alice is using her old signing key to sign the new leaf node
2. Check if this is a known OpenMLS issue
3. Look at how other implementations (nostr-mls, whitenoise) handle this

## Additional Findings

### Working Implementations
- **Whitenoise** uses `nostr-mls` from rust-nostr
- **nostr-mls** uses OpenMLS commit `4cc0f594b11262083ad9827b3b2033052c6ef99f`
- Our implementation is using a local fork of OpenMLS (path = "../openmls-fork")

This suggests that:
1. The specific OpenMLS version/commit matters
2. nostr-mls may have workarounds or patches for this issue
3. We might need to use the same OpenMLS commit as nostr-mls