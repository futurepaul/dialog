#!/usr/bin/env python3
"""Test script to verify Phase 1 implementation"""

import subprocess
import time
import sys

def run_test(test_name, command):
    print(f"\n{'='*60}")
    print(f"Running: {test_name}")
    print(f"{'='*60}")
    
    result = subprocess.run(command, shell=True, capture_output=True, text=True)
    
    if result.returncode == 0:
        print(f"✅ {test_name} PASSED")
        if result.stdout:
            print(result.stdout)
    else:
        print(f"❌ {test_name} FAILED")
        print(result.stderr)
        
    return result.returncode == 0

def main():
    tests = [
        ("Unit tests for unified_store", 
         "cargo test -p dialog_lib unified_store::tests --lib -- --test-threads=1"),
        
        ("LMDB backend tests",
         "cargo test -p dialog_lib lmdb_backend::tests --lib -- --test-threads=1"),
         
        ("Integration test - MLS event flow",
         "cargo test -p dialog_lib test_mls_event_flow_simulation -- --nocapture"),
         
        ("Integration test - LMDB persistence",
         "cargo test -p dialog_lib test_lmdb_persistence -- --nocapture"),
    ]
    
    passed = 0
    failed = 0
    
    for test_name, command in tests:
        if run_test(test_name, command):
            passed += 1
        else:
            failed += 1
    
    print(f"\n{'='*60}")
    print(f"SUMMARY: {passed} passed, {failed} failed")
    print(f"{'='*60}")
    
    if failed > 0:
        sys.exit(1)

if __name__ == "__main__":
    main()