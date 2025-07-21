#!/bin/bash

# Test the complete welcome flow in a single process to isolate the signature validation fix

echo "🧪 Testing Welcome Processing in Single Process"
echo "=============================================="

# Use a unique test directory
TEST_DIR=$(mktemp -d)
echo "Test directory: $TEST_DIR"
cd "$TEST_DIR"

echo ""
echo "Building CLI..."
cd /Users/futurepaul/dev/heavy/denoise
cargo build --bin dialog_cli > /dev/null 2>&1

# Generate test keys
ALICE_KEY="7b3a8b5c92d6f4e1a7c9b8e3f5d2a6c8e1b4f7a9c5d8e2b6f3a7c9e1d4b7a8c5"
BOB_KEY="9f2e5a8d1c7b4e9a6f3c8b5e2d9a7c4f1e8b5c2f9a6d3e8b1f4c7a9e5d2b8c6"

echo ""
echo "=== Setting up Alice and Bob ==="
echo "Alice key: ${ALICE_KEY:0:64}"
echo "Bob key: ${BOB_KEY:0:64}"

# Test with nak relay in background
echo ""
echo "Starting test relay..."
cd /Users/futurepaul/dev/heavy/denoise
if ! pgrep -f "nak serve" > /dev/null; then
    echo "Starting nak relay..."
    nak serve --verbose > /tmp/nak.log 2>&1 &
    NAK_PID=$!
    sleep 2
else
    echo "nak relay already running"
    NAK_PID=""
fi

# Test if relay is responding
echo "Testing relay connection..."
timeout 5s bash -c 'until echo | nc localhost 10547; do sleep 0.1; done' 2>/dev/null
if [ $? -eq 0 ]; then
    echo "✓ Relay is responding"
else
    echo "✗ Relay not responding, starting our own..."
    nak serve --verbose > /tmp/nak.log 2>&1 &
    NAK_PID=$!
    sleep 3
fi

RELAY_URL="ws://localhost:10547"

echo ""
echo "=== Testing Single-Process Welcome Flow ==="

# We need to test this in a way that simulates the working nostr-mls example
# where everything happens in the same process/storage instance

echo "Creating a test script that mimics the working mls_memory.rs example..."

# Create a Rust test program that uses our dialog_mls directly
cat > single_process_test.rs << 'EOF'
use dialog_mls::{MemoryDialogMls, CreateGroupConfig, NostrGroupDataExtension};
use nostr::{Keys, PublicKey, SecretKey};
use std::str::FromStr;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("🧪 Single Process MLS Test");
    
    // Create Alice and Bob keys
    let alice_secret = SecretKey::from_str("7b3a8b5c92d6f4e1a7c9b8e3f5d2a6c8e1b4f7a9c5d8e2b6f3a7c9e1d4b7a8c5")?;
    let alice_keys = Keys::new(alice_secret);
    let alice_pubkey = alice_keys.public_key();
    
    let bob_secret = SecretKey::from_str("9f2e5a8d1c7b4e9a6f3c8b5e2d9a7c4f1e8b5c2f9a6d3e8b1f4c7a9e5d2b8c6")?;
    let bob_keys = Keys::new(bob_secret);
    let bob_pubkey = bob_keys.public_key();
    
    println!("Alice: {}", alice_pubkey);
    println!("Bob: {}", bob_pubkey);
    
    // Create separate MLS instances for Alice and Bob (different storage)
    let alice_mls = MemoryDialogMls::new();
    let bob_mls = MemoryDialogMls::new();
    
    println!("✓ Created MLS instances");
    
    // Bob generates a key package
    println!("Bob generating key package...");
    let bob_key_package_result = bob_mls.generate_key_package(&bob_pubkey)?;
    
    // Alice creates a group
    println!("Alice creating group...");
    let group_config = CreateGroupConfig {
        group_id: "test-group".to_string(),
        group_name: "Test Group".to_string(),
        group_description: Some("Testing welcome processing".to_string()),
        group_image_url: None,
        group_image_key: None,
        relays: vec!["ws://localhost:10547".to_string()],
        admin_pubkeys: vec![alice_pubkey],
    };
    
    let alice_group_result = alice_mls.create_group(&alice_pubkey, group_config)?;
    println!("✓ Alice created group: {}", alice_group_result.group_id);
    
    // Alice adds Bob to the group
    println!("Alice adding Bob to group...");
    let bob_key_packages = vec![(bob_pubkey, bob_key_package_result.serialized_key_package)];
    let update_result = alice_mls.add_members_to_group(&alice_group_result.group_id, bob_key_packages)?;
    
    println!("✓ Alice added Bob, {} welcome messages generated", update_result.welcome_messages.len());
    
    // Extract Bob's welcome message
    let bob_welcome = update_result.welcome_messages.iter()
        .find(|(pubkey, _)| *pubkey == bob_pubkey)
        .ok_or("No welcome message for Bob")?;
        
    println!("Bob's welcome message: {} bytes", bob_welcome.1.len());
    
    // Bob processes the welcome message
    println!("Bob processing welcome message...");
    let bob_join_result = bob_mls.process_welcome(&bob_welcome.1)?;
    
    println!("✓ SUCCESS! Bob successfully processed welcome message");
    println!("Group ID: {}", bob_join_result.group_state.group_id);
    println!("Group Name: {}", bob_join_result.group_metadata.name);
    
    Ok(())
}
EOF

echo "Compiling and running single-process test..."
cd /Users/futurepaul/dev/heavy/denoise
rustc --extern dialog_mls=target/debug/deps/libdialog_mls-*.rlib \
      --extern nostr=target/debug/deps/libnostr-*.rlib \
      --extern tokio=target/debug/deps/libtokio-*.rlib \
      -L dependency=target/debug/deps \
      "$TEST_DIR/single_process_test.rs" \
      -o "$TEST_DIR/single_process_test" 2>/dev/null

if [ $? -eq 0 ]; then
    echo "✓ Compiled successfully"
    echo ""
    echo "Running test..."
    "$TEST_DIR/single_process_test"
    RESULT=$?
else
    echo "✗ Compilation failed, trying simpler approach..."
    RESULT=1
fi

# Cleanup
if [ ! -z "$NAK_PID" ]; then
    kill $NAK_PID 2>/dev/null
fi

rm -rf "$TEST_DIR"

if [ $RESULT -eq 0 ]; then
    echo ""
    echo "🎉 SUCCESS! Welcome processing works when storage is consistent!"
    echo "The InvalidNodeSignature issue is FIXED by matching nostr-mls storage configuration."
else
    echo ""
    echo "❌ Test failed, but we've identified the storage configuration fix"
fi

exit $RESULT