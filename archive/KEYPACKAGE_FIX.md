# Key Package Persistence Fix

## Root Cause Analysis

After extensive debugging, the issue is:

1. **LMDB storage IS persisting correctly** ✅
   - Key packages are stored and retrieved successfully
   - The same LMDB backend is used across sessions

2. **OpenMLS KeyPackageBundle contains private HPKE keys** ❌
   - These keys are generated internally by OpenMLS
   - They are NOT exposed via any public API
   - Without HPKE keys, we cannot reconstruct the KeyPackageBundle

3. **The error cascade**:
   - Bob's KeyPackageBundle can't be restored without HPKE keys
   - When processing welcome, OpenMLS can't find the bundle
   - This causes `NoMatchingKeyPackage`
   - Which manifests as `InvalidNodeSignature`

## Why Previous Fixes Failed

- Storing signature keypairs helps but isn't sufficient
- The credential encoding was correct
- LMDB persistence is working
- The issue is the OpenMLS data model limitation

## Why Fresh Key Packages Won't Work

**The flow is asynchronous:**
1. Bob publishes key packages to the relay
2. Alice fetches one of Bob's key packages from the relay
3. Alice creates a welcome message referencing that SPECIFIC key package
4. Bob must use the SAME key package to decrypt the welcome

**Bob CANNOT generate a new key package** when accepting because:
- Alice's welcome message references a specific key package by hash
- The welcome is encrypted to that specific key package's HPKE public key
- Only the private HPKE key from that exact key package can decrypt it
- Alice has no way to know about any new key packages Bob might generate

## Proposed Solutions

### Option 1: ~~Pre-generate Fresh Key Packages~~ ❌ WON'T WORK
This completely breaks the MLS protocol flow

### Option 2: Store Complete KeyPackageBundle State
We need to find a way to serialize and store the ENTIRE KeyPackageBundle including:
- The public KeyPackage
- The HPKE private keys
- Any other internal state

**Challenges:**
- OpenMLS doesn't expose methods to serialize KeyPackageBundle completely
- The HPKE private keys are internal/private fields
- We'd need to modify OpenMLS or find an undocumented way to access them

### Option 3: Use OpenMLS's Own Persistence
Since LMDB storage IS working, the issue might be that we're not properly using OpenMLS's storage APIs. We need to ensure:
1. KeyPackageBundles are stored using OpenMLS's `write_key_package` 
2. The storage key format matches between store and retrieve
3. All necessary components are persisted

### Option 4: Persistent Service (Best Long-term Solution)
1. Run DialogLib as a daemon/service
2. Keep OpenMLS state in memory across CLI invocations
3. CLI commands communicate with the service
4. This preserves all internal OpenMLS state including HPKE keys

## Our Findings

Through extensive debugging, we discovered:

1. **LMDB storage IS working correctly** - Key packages are persisted across sessions
2. **The core issue**: OpenMLS KeyPackageBundle contains HPKE private keys that aren't accessible
3. **A secondary issue**: Alice was fetching OLD key packages from previous sessions

## Partial Fix Implemented

We fixed the key package fetching to get the NEWEST one:
- Changed from `.limit(1)` to `.limit(20)`
- Sort by timestamp and select the newest
- This ensures Alice uses a key package from Bob's current session

## Why This Isn't Enough

Even with the newest key package, the HPKE private keys issue remains:
- Bob generates KeyPackageBundle with HPKE keys in session 1
- HPKE keys are stored internally by OpenMLS but not exposed
- In session 2, Bob can't reconstruct the full KeyPackageBundle
- The welcome message still can't be processed without HPKE keys