use dialog_lib::mls::{SqliteDialogMls, KeyPackageResult};
use nostr::Keys;
use tempfile::TempDir;

fn main() {
    // Create a temporary database
    let temp_dir = TempDir::new().unwrap();
    let db_path = temp_dir.path().join("test.db");
    
    // Create MLS instance
    let mls = SqliteDialogMls::new(&db_path).unwrap();
    
    // Generate a test identity
    let keys = Keys::generate();
    let original_identity = keys.public_key();
    println!("Original identity: {}", original_identity);
    
    // Generate a key package
    let key_package_result = mls.generate_key_package(&original_identity).unwrap();
    println!("Generated key package successfully");
    
    // Extract the identity from the key package
    let extracted_identity = mls.extract_nostr_identity_from_key_package(&key_package_result.key_package).unwrap();
    println!("Extracted identity: {}", extracted_identity);
    
    // Verify they match
    if original_identity == extracted_identity {
        println!("✅ SUCCESS: Identity extraction works correctly!");
    } else {
        println!("❌ FAILED: Identities don't match");
        std::process::exit(1);
    }
}