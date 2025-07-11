# dialog_mls Rewrite Completion Plan

## Status: Phase 1 - Core Infrastructure

### ✅ Completed
- Major refactor to use dialog_mls ergonomically
- Removed nostr-mls dependencies and imports  
- Updated MlsService to use dialog_mls stateless APIs
- Simplified MLS operations to match dialog_mls design
- Added proper error handling for dialog_mls::Error

### Phase 1: Core Infrastructure (High Priority)

**1. Clean Up Dead Code and Legacy Workarounds** ⭐ **MOVED UP**
- Remove unused nostr-mls compatibility code
- Delete legacy storage trait workarounds  
- Clean up unused imports and dependencies
- Remove temporarily disabled modules that won't be restored
- Simplify error handling chains

**2. Fix Remaining Nostr Library API Issues**
- Fix `get_value()` method calls on Tags (use proper nostr API)
- Resolve base64 Engine import issues 
- Fix error type mismatches in event creation (builder::Error vs event::Error)
- Address timestamp comparison type issues

**3. Restore and Update UnifiedService**
- Re-enable UnifiedService with dialog_mls integration
- Remove dependencies on old MlsGroupManager
- Update message handling to use new MlsService APIs
- Simplify event processing pipeline

**4. Update MLS Processor Pipeline** 
- Refactor MlsOperations to use dialog_mls directly
- Simplify DependencyResolver for new stateless architecture
- Update ProcessingResult to work with dialog_mls types
- Remove legacy nostr-mls compatibility layers

### Phase 2: Application Layer (Medium Priority)

**5. Fix and Update Tests**
- Update unit tests to use dialog_mls APIs
- Fix integration tests with new MlsService
- Remove tests dependent on old nostr-mls behavior
- Add new tests for dialog_mls specific functionality

**6. Update CLI and TUI Components**
- Modify CLI commands to use new MlsService APIs
- Update TUI to work with simplified group management
- Fix any display/formatting issues from API changes
- Test end-to-end workflows

### Phase 3: Optimization and Polish (Low Priority)

**7. Performance Testing**
- Benchmark new dialog_mls operations vs old implementation
- Optimize storage patterns for LMDB backend
- Test memory usage with stateless operations
- Profile group creation and message handling

**8. Documentation Updates**
- Update API documentation for new MlsService
- Revise architecture docs to reflect dialog_mls integration
- Update examples and usage guides
- Document migration path from nostr-mls

## Implementation Strategy

**Ergonomic Rewrite Principle** - Rather than maintaining compatibility:

1. **Embrace dialog_mls patterns** - Use its stateless, explicit state management
2. **Simplify rather than adapt** - Remove complex compatibility layers
3. **Focus on core functionality** - Get basic operations working first
4. **Iterative improvement** - Fix compilation, then functionality, then optimization

## Success Criteria

- ✅ **Compilation**: All code compiles without errors
- ✅ **Basic Operations**: Group creation, message sending/receiving work  
- ✅ **Storage Integration**: LMDB backend works with dialog_mls state
- ✅ **CLI/TUI Functionality**: End-to-end user workflows work
- ✅ **Performance**: Operations complete within reasonable time bounds

## Current Focus: Dead Code Cleanup

Priority is to remove all the old nostr-mls compatibility code and legacy workarounds to reduce noise and make the remaining fixes much easier to implement.