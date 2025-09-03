# OpenMLS Fork Changes

## Overview
This project uses a fork of OpenMLS with custom debug logging added for development and interoperability testing.

## Changes Made

### Debug Logging Added
Comprehensive `eprintln!` statements were added throughout the OpenMLS codebase to trace MLS operations during development and debugging. These logs help understand the flow of cryptographic operations and identify issues during interoperability testing with other NIP-EE clients.

### Files Modified:
- `openmls/src/ciphersuite/signable.rs` - Signature creation and verification logging
- `openmls/src/framing/message_in.rs` - Incoming message processing logs
- `openmls/src/framing/private_message_in.rs` - Private message handling logs
- `openmls/src/framing/public_message.rs` - Public message processing logs
- `openmls/src/framing/public_message_in.rs` - Incoming public message logs
- `openmls/src/group/mls_group/creation.rs` - Group creation process logs
- `openmls/src/group/public_group/mod.rs` - Public group operations logs
- `openmls/src/treesync/mod.rs` - Tree synchronization logs
- `openmls/src/treesync/node/leaf_node.rs` - Leaf node processing logs

## Purpose
These changes were made during:
1. **NIP-EE Interoperability Testing** - Debugging compatibility issues with Whitenoise client
2. **MLS Flow Debugging** - Understanding the sequence of cryptographic operations
3. **Group Management Debugging** - Tracing group state evolution and member management

## Future Plans
These debug statements should be removed or converted to proper logging (using `log` crate) once:
1. Interoperability testing is complete
2. All critical MLS flows are well understood
3. Production-ready logging infrastructure is implemented

## Usage
The debug logs are automatically printed to stderr when running any Dialog operations that use MLS functions. They can be helpful for understanding exactly what's happening during:
- Group creation
- Member addition/removal
- Message sending/receiving
- Key package processing
- Welcome message handling

## Maintenance Note
This fork should be kept in sync with upstream OpenMLS releases, with the debug logging changes carefully preserved or reapplied as needed.