# Signature Key Analysis - InvalidNodeSignature Root Cause

## Debug Output Analysis

### Bob's Keys
- **Nostr Public Key**: `466d7fcae563e5cb09a0d1870bb580344804617879a14949cf22285f1bae3f27`
- **MLS Signature Key**: `ca60b7ec08faba4c499662e52a62a2abfbcd93174516a352a5d04b453ac159be`
- **Key Package Hash Ref**: `888fc15e3a73a9d7ad0a3ca26562a4b4bbd9fc27768c199af2e4f0feeea2b1ac`

### Alice's Keys
- **Nostr Public Key**: `4f355bdcb7cc0af728ef3cceb9615d90684bb5b2ca5f859ab0f0b704075871aa`
- **MLS Signature Key (in commit)**: `a18923f0e1914479de89ae23dcaf072d1e38f916bc56dd53052145b92e9b36b0`
- **Alice's Own Key Package Hash Ref**: `49b4052e6ab6836881e1b5dce28f62c0609f123bc52d5084f218f4fc8c1e5de0`

## The Problem

When Bob tries to verify the ratchet tree from Alice's welcome message:
1. The tree contains Alice's commit leaf node at index 0
2. This leaf node is signed with Alice's MLS signature key: `a18923f0...`
3. OpenMLS tries to verify this signature
4. The verification fails with `InvalidSignature`

## Root Cause

The signature verification is failing because OpenMLS is trying to verify Alice's leaf node signature in the ratchet tree. The specific failure:

```
🔍 OPENMLS: Verifying Commit signature at index 0
🔍 OPENMLS: Signature key: a18923f0e1914479de89ae23dcaf072d1e38f916bc56dd53052145b92e9b36b0
🔐 OPENMLS: verify_no_out called with label: LeafNodeTBS
❌ OPENMLS: Signature verification failed: InvalidSignature
```

This suggests that either:
1. The signature was created with a different key than what's in the leaf node
2. The payload being verified has been modified
3. There's a mismatch in how the signature is created vs verified

## Next Steps

We need to:
1. Check if Alice's signature key is consistent throughout the process
2. Verify that the leaf node TBS (To Be Signed) data is consistent
3. Look at how the commit leaf node is created vs how it's verified