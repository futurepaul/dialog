use crate::{CliError, CliStorage};
use std::fs;
use std::path::{Path, PathBuf};
use dialog_lib::storage_debug::StorageFilter;
use nostr_sdk::prelude::*;

pub async fn wipe_db(storage: &CliStorage, confirm: bool) -> Result<(), CliError> {
    if !confirm {
        println!("WARNING: This will delete all data in the database!");
        println!("Use --confirm to proceed with deletion.");
        return Ok(());
    }
    
    let path = storage.storage_path();
    
    // Close any existing connections (storage will be dropped after this function)
    println!("Wiping database at: {}", path.display());
    
    // Remove the entire storage directory
    if path.exists() {
        fs::remove_dir_all(path)
            .map_err(|e| CliError::Io(e))?;
        println!("Database wiped successfully");
    } else {
        println!("Database directory does not exist");
    }
    
    Ok(())
}

pub async fn db_info(storage: &CliStorage) -> Result<(), CliError> {
    let path = storage.storage_path();
    println!("Database Information:");
    println!("  Path: {}", path.display());
    
    // Get directory size
    if path.exists() {
        let size = get_dir_size(path)?;
        println!("  Size: {} bytes ({:.2} MB)", size, size as f64 / 1_048_576.0);
        
        // List database files
        println!("  Files:");
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries {
                if let Ok(entry) = entry {
                    let metadata = entry.metadata()?;
                    println!("    {} - {} bytes", 
                        entry.file_name().to_string_lossy(),
                        metadata.len()
                    );
                }
            }
        }
    } else {
        println!("  Status: Database directory does not exist");
    }
    
    // Get group count
    match storage.mls_service.list_groups().await {
        Ok(groups) => println!("  Groups: {}", groups.len()),
        Err(e) => println!("  Groups: Error getting count - {}", e),
    }
    
    Ok(())
}

pub async fn export_db(storage: &CliStorage, output: &str) -> Result<(), CliError> {
    let path = storage.storage_path();
    
    if !path.exists() {
        return Err(CliError::General("Database directory does not exist".into()));
    }
    
    println!("Exporting database from: {}", path.display());
    println!("To: {}", output);
    
    // Create a tar archive of the database directory
    let output_path = PathBuf::from(output);
    let output_file = fs::File::create(&output_path)?;
    let mut archive = tar::Builder::new(output_file);
    
    // Add all files from the database directory to the archive
    archive.append_dir_all(".", path)
        .map_err(|e| CliError::General(format!("Failed to create archive: {}", e)))?;
    
    archive.finish()
        .map_err(|e| CliError::General(format!("Failed to finish archive: {}", e)))?;
    
    println!("Database exported successfully to: {}", output_path.display());
    
    Ok(())
}

pub async fn import_db(storage_path: &Path, input: &str) -> Result<(), CliError> {
    let input_path = PathBuf::from(input);
    
    if !input_path.exists() {
        return Err(CliError::General("Import file does not exist".into()));
    }
    
    println!("Importing database from: {}", input_path.display());
    println!("To: {}", storage_path.display());
    
    // Create the storage directory if it doesn't exist
    fs::create_dir_all(storage_path)?;
    
    // Extract the tar archive
    let input_file = fs::File::open(&input_path)?;
    let mut archive = tar::Archive::new(input_file);
    
    archive.unpack(storage_path)
        .map_err(|e| CliError::General(format!("Failed to extract archive: {}", e)))?;
    
    println!("Database imported successfully");
    
    Ok(())
}

pub async fn inspect_db(storage: &CliStorage, kinds: Option<Vec<u16>>, details: bool) -> Result<(), CliError> {
    // Build filter
    let mut filter = StorageFilter::new();
    
    if let Some(kind_numbers) = kinds {
        let event_kinds: Vec<Kind> = kind_numbers.into_iter()
            .map(|k| {
                // Handle standard MLS kinds
                match k {
                    443 => Kind::MlsKeyPackage,
                    444 => Kind::MlsWelcome,
                    445 => Kind::MlsGroupMessage,
                    _ => Kind::Custom(k),
                }
            })
            .collect();
        filter = filter.kinds(event_kinds);
    }
    
    if details {
        filter = filter.show_details();
    }
    
    // Use the inspect_storage method via dialog_lib
    let dialog_lib = storage.dialog_lib()?;
    dialog_lib.store().inspect_storage(Some(filter))
        .map_err(|e| CliError::Storage(e.into()))?;
    
    Ok(())
}

pub async fn export_events_json(storage: &CliStorage, output: Option<&str>, kinds: Option<Vec<u16>>) -> Result<(), CliError> {
    // Build filter
    let mut filter = StorageFilter::new();
    
    if let Some(kind_numbers) = kinds {
        let event_kinds: Vec<Kind> = kind_numbers.into_iter()
            .map(|k| {
                // Handle standard MLS kinds
                match k {
                    443 => Kind::MlsKeyPackage,
                    444 => Kind::MlsWelcome,
                    445 => Kind::MlsGroupMessage,
                    _ => Kind::Custom(k),
                }
            })
            .collect();
        filter = filter.kinds(event_kinds);
    }
    
    // Export events
    let dialog_lib = storage.dialog_lib()?;
    let json = dialog_lib.store().export_events_json(Some(filter))
        .map_err(|e| CliError::Storage(e.into()))?;
    
    if let Some(output_path) = output {
        fs::write(output_path, json)?;
        println!("Events exported to: {}", output_path);
    } else {
        println!("{}", json);
    }
    
    Ok(())
}

fn get_dir_size(path: &Path) -> Result<u64, CliError> {
    let mut size = 0;
    
    if path.is_dir() {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let metadata = entry.metadata()?;
            
            if metadata.is_file() {
                size += metadata.len();
            } else if metadata.is_dir() {
                size += get_dir_size(&entry.path())?;
            }
        }
    }
    
    Ok(size)
}