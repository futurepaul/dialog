# NIP-EE Encryption/Decryption Compatibility Plan

## Goal
Test and fix message encryption/decryption compatibility between our implementation and Whitenoise (a spec-compliant NIP-EE client).

## Current Status - BLOCKED
- ✅ H-tag creation fixed (using proper SingleLetterTag)
- ✅ Messages are being found on the relay with correct h-tags
- ✅ E-tag added to welcome messages for key package rotation (required by Whitenoise)
- ✅ Both wrapped and non-wrapped welcome messages tested
- ❌ Whitenoise doesn't successfully join Dialog-created groups
- ❌ Cannot test encryption/decryption because Whitenoise won't join groups

## Blocking Issues Found

### 1. Welcome Processing Failure
Whitenoise receives the gift-wrapped welcome message and logs "processing not yet implemented" but actually DOES have the `process_welcome` function implemented. However, the group never appears in Whitenoise's list, suggesting the welcome processing fails silently somewhere in the MLS layer.

### 2. Key Package Issues
- Whitenoise attempts to delete used key packages but fails because it filters by author when searching
- When trying reverse testing (Whitenoise creating groups), it can't find Dialog's key packages despite them being published to the relay

### 3. Undocumented Requirements
- Whitenoise requires all group members to be added as "contacts" before they can be included in groups
- The creator cannot be included in the member list when creating a group
- These requirements aren't part of the NIP-EE specification

## Attempted Solutions
1. Added e-tag to welcome messages pointing to key package event ID
2. Published non-wrapped welcome messages in addition to wrapped ones
3. Created whitenoise_runner CLI tool to facilitate testing
4. Added contacts before creating groups
5. Waited longer for key package propagation
6. Used exact relay configuration (localhost:10547)

## Conclusion
After extensive debugging, interoperability testing is blocked because Whitenoise won't successfully join groups created by Dialog, despite receiving and attempting to process the welcome messages. The root cause appears to be in the MLS welcome processing layer, but without more detailed error messages or the ability to modify Whitenoise's logging, it's not possible to determine the exact failure point.

Further progress would require either:
- Working directly with Whitenoise developers to understand the expected behavior
- Using a different NIP-EE reference implementation
- Building our own reference implementation for testing

The Dialog implementation appears to follow the NIP-EE specification correctly (proper message formats, correct tags, working gift-wrapping), but subtle differences in MLS group management prevent interoperability with Whitenoise.

## Test Setup
- **Our client**: dialog_cli with SQLite backend
- **Other client**: Whitenoise (vendor/whitenoise/)
- **Relay**: ws://localhost:10547 (both clients configured to use this)
- **Reference**: vendor/whitenoise/src/bin/integration_test.rs

## Testing Plan

### Phase 1: Create Group and Exchange Welcomes
1. **Our side**: Create a new group
   ```bash
   DIALOG_BACKEND=sqlite DIALOG_PATH=/tmp/alice_dialog cargo run --bin dialog_cli -- create-group --name "Interop Test" --description "Testing with Whitenoise"
   ```
   - Note the group ID (Nostr group ID, 32 bytes)
   - Note the MLS group ID (16 bytes)

2. **Our side**: Publish key packages for Alice
   ```bash
   DIALOG_BACKEND=sqlite DIALOG_PATH=/tmp/alice_dialog cargo run --bin dialog_cli -- publish-keypackages --count 10
   ```

3. **Whitenoise side**: Publish key packages for Bob
   - Check integration_test.rs for API usage
   - Ensure key packages are on the relay

4. **Our side**: Add Bob to the group
   ```bash
   DIALOG_BACKEND=sqlite DIALOG_PATH=/tmp/alice_dialog cargo run --bin dialog_cli -- add-members --group-id <GROUP_ID> --members <BOB_PUBKEY>
   ```

5. **Whitenoise side**: Process the welcome and join the group
   - Check if welcome is received
   - Join the group

### Phase 2: Debug Message Exchange

1. **Test 1: Our client → Whitenoise**
   - Send a message from our client
   - Check relay for the event (note the event ID and content)
   - See if Whitenoise can decrypt it
   - If not, debug:
     - Check h-tag format
     - Check NIP-44 encryption parameters
     - Check exporter secret derivation

2. **Test 2: Whitenoise → Our client**
   - Send a message from Whitenoise
   - Check relay for the event
   - Try to decrypt with our client
   - Current error: `Utf8Encode` in NIP-44 decryption

### Phase 3: Debug Points

1. **NIP-44 Encryption Analysis**
   - What exactly is being NIP-44 encrypted?
     - Us: TLS-serialized MLS message (from `message.tls_serialize_detached()`)
     - Whitenoise: Check their implementation
   
2. **Exporter Secret**
   - Label: "nostr" (per NIP-EE spec)
   - Context: `b"nostr"` (we fixed this to match vendor)
   - Length: 32 bytes
   - Both sides should derive the same secret for the same epoch

3. **NIP-44 Keys**
   - Derived from exporter secret
   - Both sender and receiver use the same keypair (not ephemeral keys)
   - Public key should be: `Keys::new(SecretKey::from_slice(&exporter_secret)).public_key()`

4. **Event Structure**
   - Kind: 445
   - Content: NIP-44 encrypted TLS-serialized MLS message
   - Tags: h-tag with Nostr group ID (32 bytes hex)
   - Signed with: Ephemeral keys (new keypair for each message)

### Debugging Tools

1. **Add logging to both sides**:
   - Exporter secret (first 16 bytes)
   - Derived NIP-44 public key
   - MLS message size before encryption
   - NIP-44 encrypted content size
   - Event ID and h-tag

2. **Manual decryption test**:
   - Get the exporter secret from both sides for the same epoch
   - Try to manually decrypt a message using known parameters
   - Use `nostr::nips::nip44::decrypt_to_bytes()` with the exact keys

3. **Compare with vendor/nostr/mls**:
   - Check how they handle the NIP-44 encryption
   - Verify we're encrypting the same content

### Code References

**Our Implementation:**
- Send: `dialog_lib/src/mls_service.rs::send_message()`
  - Creates MLS message with `group.create_message()`
  - TLS-serializes with `tls_serialize_detached()`
  - Derives NIP-44 keys from exporter secret
  - NIP-44 encrypts the TLS-serialized MLS message
  - Creates event with ephemeral keys

**Whitenoise Implementation:**
- Send: `vendor/whitenoise/src/whitenoise/accounts/messages.rs::send_message_to_group()`
  - Calls `nostr_mls.create_message()`
  - Which calls `vendor/nostr/mls/nostr-mls/src/messages.rs::create_message()`
  - Which uses `build_encrypted_message_event()` from `groups.rs`

### Test Commands

**Setup:**
```bash
# Start relay (if not already running)
nak serve --verbose

# Create directories
mkdir -p /tmp/alice_dialog /tmp/bob_whitenoise
```

**Our side (Alice):**
```bash
# Generate keys and publish key packages
DIALOG_BACKEND=sqlite DIALOG_PATH=/tmp/alice_dialog DIALOG_RELAY="ws://localhost:10547" \
  cargo run --bin dialog_cli -- generate-keys

DIALOG_BACKEND=sqlite DIALOG_PATH=/tmp/alice_dialog DIALOG_RELAY="ws://localhost:10547" \
  cargo run --bin dialog_cli -- publish-keypackages --count 10

# Create group
DIALOG_BACKEND=sqlite DIALOG_PATH=/tmp/alice_dialog DIALOG_RELAY="ws://localhost:10547" \
  cargo run --bin dialog_cli -- create-group --name "Interop Test" --description "Testing with Whitenoise"
```

**Whitenoise side (Bob):**
```bash
# Run integration test with custom paths
cargo run --bin integration_test -- \
  --data-dir /tmp/bob_whitenoise/data \
  --logs-dir /tmp/bob_whitenoise/logs
```

### Expected Outcomes

1. Identify the exact incompatibility:
   - Different content being encrypted?
   - Different key derivation?
   - Different NIP-44 parameters?

2. Fix the implementation to be compatible

3. Document any deviations from the spec that are needed for compatibility

## Next Steps

1. Set up the test environment with both clients
2. Run through Phase 1 to establish a shared group
3. Attempt message exchange and collect debug logs
4. Analyze the differences and implement fixes