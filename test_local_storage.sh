#!/bin/bash

# Test local event storage
set -e

echo "🔍 Testing local event storage..."

# Use persistent directories
ALICE_DIR="/tmp/alice_dialog_persistent"
ALICE_SECRET="a1b2c3d4e5f6789012345678901234567890123456789012345678901234abcd"
export DIALOG_RELAY="ws://localhost:10547"
GROUP_ID="06ee77fe27bb733fef479afbe8642129"

# Create a simple test program to check local storage
cat > /tmp/check_storage.rs << 'EOF'
use dialog_lib::{DialogLib, UnifiedEventStore};
use nostr::Keys;
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let keys = Keys::parse("a1b2c3d4e5f6789012345678901234567890123456789012345678901234abcd")?;
    let store = Arc::new(UnifiedEventStore::new("/tmp/alice_dialog_persistent", keys.clone())?);
    
    // Query for events
    let filter = nostr::Filter::new()
        .kinds(vec![
            nostr::Kind::PrivateDirectMessage,
            nostr::Kind::Custom(10553),
            nostr::Kind::Custom(445)
        ])
        .limit(100);
    
    let events = store.query_events(filter).await?;
    println!("Found {} events in local storage", events.len());
    
    for event in events.iter().take(10) {
        println!("Event {} | Kind: {} | Created: {}", 
            event.id.to_hex(), 
            event.kind, 
            event.created_at
        );
        
        // Check for h tag
        for tag in &event.tags {
            if tag.as_vec().len() >= 2 && tag.as_vec()[0] == "h" {
                println!("  h-tag: {}", tag.as_vec()[1]);
            }
        }
    }
    
    Ok(())
}
EOF

# Build and run the test
echo "Building test program..."
cd /tmp && rustc --edition 2021 -L /Users/futurepaul/dev/heavy/denoise/target/debug/deps check_storage.rs -o check_storage \
  --extern dialog_lib=/Users/futurepaul/dev/heavy/denoise/target/debug/libdialog_lib.rlib \
  --extern nostr=/Users/futurepaul/dev/heavy/denoise/target/debug/deps/libnostr-*.rlib \
  --extern tokio=/Users/futurepaul/dev/heavy/denoise/target/debug/deps/libtokio-*.rlib 2>/dev/null || {
    echo "Direct compilation failed, trying with cargo..."
    
    # Create a temporary cargo project
    cargo new --bin check_storage_project
    cd check_storage_project
    
    # Add dependencies
    cat > Cargo.toml << 'TOML'
[package]
name = "check_storage_project"
version = "0.1.0"
edition = "2021"

[dependencies]
dialog_lib = { path = "/Users/futurepaul/dev/heavy/denoise/dialog_lib" }
nostr = "0.37"
tokio = { version = "1", features = ["full"] }
TOML
    
    cp /tmp/check_storage.rs src/main.rs
    cargo run --release
}

echo "Done!"