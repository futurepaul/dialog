# Milestone Plan: Getting to a Working Dialog System

**Last Updated**: 2025-07-10

## 🎯 Goal
Get from our current "scary middle" state to a working dialog_lib with real MLS encryption, then working TUI and CLI.

## 📍 Current State
- ✅ Unified Event Store (Phase 1) - Complete
- ✅ MLS Processor Core (Phase 2) - Complete with placeholder crypto
- 🚧 Service layer exists but has compilation errors
- ❌ No working binaries (TUI/CLI broken)
- ❌ No real MLS crypto integration yet

## 🛤️ Milestone Plan

### Milestone 1: Prove the Architecture Works (1-2 days)
**Goal**: Create a minimal integration test that proves our event-sourced architecture can handle a complete message flow.

**Tasks**:
1. Create `dialog_lib/tests/minimal_integration.rs`
2. Test should:
   - Create a group using MlsProcessor
   - Send a message
   - Store in UnifiedEventStore
   - Retrieve and process the message
   - Verify the decrypted content matches
3. This uses placeholder crypto but proves the architecture

**Success Criteria**: 
- Test passes
- Confidence that our event-sourcing approach works

**Files to create/modify**:
- `dialog_lib/tests/minimal_integration.rs` (new)

---

### Milestone 2: Fix UnifiedService Compilation (2-3 days)
**Goal**: Get the existing UnifiedService working with the new MlsProcessor API.

**Tasks**:
1. Fix compilation errors in `unified_service.rs`:
   - Update to use new MlsProcessor API (requires store parameter)
   - Fix ProcessingResult type mismatches
   - Update event sending to use references
2. Fix or temporarily disable broken service tests
3. Ensure service can:
   - Create conversations
   - Send messages
   - Process incoming events

**Success Criteria**:
- `cargo test -p dialog_lib unified_service` passes
- Service layer compiles without errors

**Files to modify**:
- `dialog_lib/src/unified_service.rs`
- Related test files

---

### Milestone 3: Get ONE Binary Working (1-2 days)
**Goal**: Get dialog_tui working with the new architecture, even with placeholder crypto.

**Tasks**:
1. Update dialog_tui to work with fixed UnifiedService
2. Test basic flow:
   - Start TUI
   - Create a conversation
   - Send a message
   - See it appear
3. Don't worry about multi-user or relay sync yet

**Success Criteria**:
- Can run `cargo run --bin dialog_tui`
- Can create a conversation and send messages
- Messages appear in the UI

**Files to modify**:
- `dialog_tui/src/main.rs`
- Any TUI-specific service integration

---

### Milestone 4: Real MLS Crypto Integration (3-5 days)
**Goal**: Replace placeholder crypto with real MLS from vendored nostr-mls.

**Tasks**:
1. Study vendored `nostr-mls` implementation:
   - How welcomes are created/processed
   - How messages are encrypted/decrypted
   - Key package management
2. Update `mls_processor/operations.rs`:
   - Implement real `process_welcome()`
   - Implement real `decrypt_message()`
   - Implement real `encrypt_message()`
3. Update tests to work with real crypto
4. Test multi-user scenarios

**Success Criteria**:
- Alice can create a group and invite Bob
- Bob can process the welcome and join
- Both can exchange encrypted messages
- Messages are actually encrypted (not plaintext)

**Files to modify**:
- `dialog_lib/src/mls_processor/operations.rs`
- Integration tests

---

### Milestone 5: Full Integration Testing (2-3 days)
**Goal**: Ensure everything works end-to-end with real relay.

**Tasks**:
1. Create comprehensive integration tests:
   - Multi-user conversations
   - Group conversations (3+ people)
   - Message ordering
   - Offline/online scenarios
2. Test with local relay (`nak serve`)
3. Fix any issues discovered

**Success Criteria**:
- All integration tests pass
- Can run multiple TUI instances and chat between them
- Messages sync through relay

---

### Milestone 6: Performance & Cleanup (2-3 days)
**Goal**: Optimize and remove old code.

**Tasks**:
1. Remove old storage system
2. Add bloom filters for deduplication (optional)
3. Optimize batch processing
4. Performance benchmarks
5. Update documentation

**Success Criteria**:
- Old code removed
- Performance benchmarks show acceptable speed
- Clean codebase ready for production

---

## 🚨 Risk Mitigation

### If Milestone 1 Fails
The architecture might have fundamental issues. Options:
1. Debug why the round-trip doesn't work
2. Simplify the architecture
3. Consider reverting to a simpler approach

### If Milestone 4 Fails  
Real MLS integration might be harder than expected. Options:
1. Study nostr-mls examples more carefully
2. Create smaller test cases
3. Ask for help from nostr-mls maintainers
4. Consider using nostr-mls more directly

## 📊 Progress Tracking

| Milestone | Status | Start Date | End Date | Notes |
|-----------|--------|------------|----------|-------|
| 1. Minimal Test | ✅ Done | 2025-07-10 | 2025-07-10 | Architecture validated! |
| 2. Fix Service | 🔜 Next | - | - | Unblocks everything |
| 3. Working TUI | ⏳ Todo | - | - | First visible progress! |
| 4. Real Crypto | ⏳ Todo | - | - | The big test |
| 5. Integration | ⏳ Todo | - | - | Polish |
| 6. Cleanup | ⏳ Todo | - | - | Ship it! |

## 🎉 Definition of Done

We can consider this project successful when:
1. ✅ Two users can exchange encrypted messages through dialog_tui
2. ✅ Messages are stored in LMDB and survive restarts
3. ✅ Real MLS encryption is used (not placeholders)
4. ✅ All tests pass
5. ✅ Old storage system is completely removed

## 💡 Notes

- Each milestone builds on the previous one
- We get visible progress at Milestone 3 (working TUI)
- The risky part is Milestone 4 (real crypto)
- If we get stuck, we can always spike a simpler approach
- Keep commits small and focused for easy rollback

## 📝 Milestone 1 Learnings (Completed)

### Key Fixes Applied:
1. **Tag Filtering**: The nostr Filter API doesn't support custom tags directly. We filter by kind first, then manually filter by group tag using `tag.as_slice()`
2. **Group Membership**: Creator must be included in the members list for the group state
3. **Key Packages**: Bob needs to have a key package published before processing welcomes
4. **State Persistence**: Group state caching works correctly with the UnifiedEventStore

### Architecture Validation:
- ✅ Event-sourcing approach is sound
- ✅ MLS processor pipeline handles dependencies correctly
- ✅ State caching and retrieval works as designed
- ✅ Multiple users can exchange messages successfully

### Ready for Milestone 2:
The core architecture is proven. Next step is fixing the UnifiedService compilation errors to reconnect the service layer.