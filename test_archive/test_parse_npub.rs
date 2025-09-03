use nostr::PublicKey;

fn main() {
    // Using a known valid npub (from nostr.band/npub1a2c6wlwvnx4ujlrr9mys4zlw3gkwlghnz2hhqupj3x8vu8493sysqzkr09)
    let test_npub = "npub1a2c6wlwvnx4ujlrr9mys4zlw3gkwlghnz2hhqupj3x8vu8493sysqzkr09";
    let test_hex = "32e1827635450ebb3c5a7d12c1f8e7b2b514439ac10a67eef3d9fd9c5c68e245";
    
    println!("Testing npub parsing...");
    
    match PublicKey::parse(test_npub) {
        Ok(pk) => println!("✓ Parsed npub: {} -> {}", test_npub, pk.to_hex()),
        Err(e) => println!("✗ Failed to parse npub: {}", e),
    }
    
    match PublicKey::parse(test_hex) {
        Ok(pk) => println!("✓ Parsed hex: {} -> {}", test_hex, pk.to_hex()),
        Err(e) => println!("✗ Failed to parse hex: {}", e),
    }
    
    // Try from_bech32 directly
    println!("\nTrying from_bech32 directly...");
    use nostr::FromBech32;
    match PublicKey::from_bech32(test_npub) {
        Ok(pk) => println!("✓ from_bech32 worked: {}", pk.to_hex()),
        Err(e) => println!("✗ from_bech32 failed: {:?}", e),
    }
}