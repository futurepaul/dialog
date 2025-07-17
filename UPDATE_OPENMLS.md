# Plan: Update OpenMLS to Master

## Overview

We need to upgrade from OpenMLS 0.6 to the latest master branch to resolve the `InvalidNodeSignature` error that occurs when key packages stored in our custom storage can't be found by OpenMLS's internal storage system.

## Current Problem

- ✅ Simple integration test passes (same DialogLib instance)
- ❌ Full integration test fails with `InvalidNodeSignature` 
- **Root Cause**: OpenMLS 0.6 has complex trait versioning that makes it extremely difficult to bridge our custom `UnifiedEventStore` with OpenMLS's internal `LmdbStorageProvider`
- The key packages are stored in our storage but OpenMLS can't access them during welcome message processing

## Benefits of Upgrading

1. **Better Storage APIs**: Master likely has improved APIs for custom storage integration
2. **Simplified Trait System**: Newer versions may have cleaner trait boundaries
3. **Bug Fixes**: Master includes fixes that might resolve our specific issues
4. **Future-Proofing**: Stay current with the library's evolution

## Migration Plan

### Phase 1: Research & Planning
- [ ] Check OpenMLS master branch status and stability
- [ ] Review CHANGELOG/migration guides for breaking changes
- [ ] Identify which OpenMLS dependencies need updating:
  - `openmls` (currently 0.6)
  - `openmls_traits` (currently 0.3)
  - `openmls_rust_crypto` (currently 0.3)
  - `openmls_memory_storage` (currently 0.3)
  - `openmls_basic_credential` (currently 0.3)
- [ ] Check if our `tls_codec` version (0.4) is compatible

### Phase 2: Update Dependencies
- [ ] Update `dialog_mls/Cargo.toml` to use git dependencies from master:
  ```toml
  openmls = { git = "https://github.com/openmls/openmls", branch = "main" }
  openmls_traits = { git = "https://github.com/openmls/openmls", branch = "main" }
  openmls_rust_crypto = { git = "https://github.com/openmls/openmls", branch = "main" }
  openmls_memory_storage = { git = "https://github.com/openmls/openmls", branch = "main" }
  openmls_basic_credential = { git = "https://github.com/openmls/openmls", branch = "main" }
  ```
- [ ] Update `dialog_lib/Cargo.toml` dependencies accordingly
- [ ] Run initial `cargo update` and `cargo check` to identify compilation issues

### Phase 3: Fix Compilation Errors
- [ ] **dialog_mls module**: Update trait implementations and API usage
  - `src/lib.rs` - Provider trait implementations
  - `src/groups.rs` - MLS group operations
  - `src/key_packages.rs` - Key package generation
  - `src/lmdb_storage_provider.rs` - Storage provider implementation
- [ ] **dialog_lib module**: Update MLS service integration
  - `src/mls_service.rs` - Service API calls
  - `src/mls_service_init.rs` - Storage restoration logic
  - `src/lib.rs` - DialogLib integration points
- [ ] **Key areas to focus on**:
  - Storage provider trait changes
  - Key package handling APIs
  - Welcome message processing
  - Credential and signature APIs

### Phase 4: Enhanced Storage Integration
This is where the real win should come from:
- [ ] **Investigate new storage APIs** in master for better custom storage integration
- [ ] **Implement proper key package bridge** between our `UnifiedEventStore` and OpenMLS storage
- [ ] **Update `mls_service_init.rs`** to use new APIs for key package restoration
- [ ] **Ensure welcome message processing** can access key packages from our storage

### Phase 5: Test & Validate
- [ ] **Unit tests**: Ensure all dialog_mls tests pass
- [ ] **Integration tests**: Run the simple test that currently passes
- [ ] **Full integration test**: The main goal - fix the `InvalidNodeSignature` error
- [ ] **Key package persistence**: Verify cross-session key package access works
- [ ] **Relay messaging**: Ensure end-to-end messaging still works

### Phase 6: Cleanup & Documentation
- [ ] Remove any temporary workarounds or disabled features
- [ ] Update documentation for new OpenMLS version
- [ ] Clean up unused imports and deprecated API usage
- [ ] Update `GET_TESTS_WORKING_FULLY.md` with the final resolution

## Risk Mitigation

### Backup Strategy
- [ ] Commit current working state before starting
- [ ] Create a new branch `openmls-master-upgrade`
- [ ] Keep detailed notes on each change for potential rollback

### Incremental Approach
- [ ] Update one module at a time
- [ ] Test compilation after each major change
- [ ] Keep simple test passing as baseline

### Fallback Plan
If master is too unstable or breaking:
- [ ] Try the latest stable release instead of master
- [ ] Look for specific commits that fix storage-related issues
- [ ] Consider contributing a fix to OpenMLS if we identify the specific issue

## Success Criteria

- [ ] All existing functionality preserved
- [ ] Simple integration test continues to pass
- [ ] **PRIMARY GOAL**: Full integration test passes without `InvalidNodeSignature`
- [ ] Key packages properly accessible across DialogLib instances
- [ ] Welcome message processing works correctly
- [ ] End-to-end messaging functions as expected

## Timeline Estimate

- **Phase 1-2** (Research & Dependencies): 2-4 hours
- **Phase 3** (Fix Compilation): 4-8 hours  
- **Phase 4** (Enhanced Storage): 2-6 hours
- **Phase 5** (Test & Validate): 2-4 hours
- **Phase 6** (Cleanup): 1-2 hours

**Total: 11-24 hours** depending on the extent of breaking changes

## Notes

- OpenMLS master might have significant API changes since 0.6
- The storage provider interface is likely the biggest area of change
- Key package and credential handling APIs may have evolved
- This upgrade should finally resolve the persistent `InvalidNodeSignature` issue that has been blocking full integration test success

## Getting Started

First step: Check the current state of OpenMLS master and identify the key changes we need to handle.

```bash
# Research current master
git clone https://github.com/openmls/openmls.git
cd openmls
git log --oneline --since="2024-01-01" | grep -i storage
git log --oneline --since="2024-01-01" | grep -i "key.package"
```