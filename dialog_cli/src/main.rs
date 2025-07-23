use clap::{Arg, Command};
use dotenv::{dotenv, from_path};
use nostr::Keys;
use std::{env, path::PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use thiserror::Error;
use tracing::Level;
use tracing_subscriber::FmtSubscriber;

// Global debug flag
pub static DEBUG_ENABLED: AtomicBool = AtomicBool::new(false);

// Debug macro for CLI
#[macro_export]
macro_rules! debug_println {
    ($($arg:tt)*) => {
        if $crate::DEBUG_ENABLED.load(std::sync::atomic::Ordering::Relaxed) {
            println!($($arg)*);
        }
    };
}

mod storage;
use storage::CliStorage;

mod relay_utils;

mod commands;
use commands::{database, connection, identity, contact, group, message};

#[derive(Error, Debug)]
enum CliError {
    #[error("Storage error: {0}")]
    Storage(#[from] dialog_lib::DialogError),
    
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    
    #[error("Environment variable error: {0}")]
    Env(#[from] std::env::VarError),
    
    #[error("Nostr error: {0}")]
    Nostr(#[from] nostr::key::Error),
    
    #[error("Hex decode error: {0}")]
    HexDecode(#[from] nostr::util::hex::Error),
    
    #[error("Dotenv error: {0}")]
    Dotenv(#[from] dotenv::Error),
    
    #[error("Parse error: {0}")]
    Parse(#[from] std::num::ParseIntError),
    
    #[error("Tracing error: {0}")]
    Tracing(#[from] tracing::subscriber::SetGlobalDefaultError),
    
    #[error("MLS error: {0}")]
    Mls(#[from] dialog_mls::Error),
    
    #[error("General error: {0}")]
    General(String),
}

fn find_and_load_env() {
    // First try the standard dotenv() which looks for .env in current dir
    dotenv().ok();

    // Then walk up the directory tree looking for .env.local
    let mut current_dir = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

    loop {
        let env_file = current_dir.join(".env.local");
        if env_file.exists() {
            from_path(&env_file).ok();
            break;
        }

        // Move up one directory
        match current_dir.parent() {
            Some(parent) => current_dir = parent.to_path_buf(),
            None => break, // Reached filesystem root
        }
    }
}

fn get_secret_key(key_arg: Option<&String>) -> Result<String, CliError> {
    match key_arg {
        Some(key) => Ok(key.to_string()),
        None => {
            // Try to get from environment variable
            find_and_load_env();
            env::var("DIALOG_SECRET_KEY")
                .map_err(|_| CliError::General("No secret key provided. Use --secret-key flag or set DIALOG_SECRET_KEY env var".to_string()))
        }
    }
}

async fn create_storage(sk_hex: &str, use_sqlite: bool) -> Result<CliStorage, CliError> {
    let keys = Keys::parse(sk_hex)?;
    if use_sqlite {
        Ok(CliStorage::new_with_sqlite(keys).await?)
    } else {
        Ok(CliStorage::new(keys).await?)
    }
}

async fn create_offline_storage(sk_hex: &str, use_sqlite: bool) -> Result<CliStorage, CliError> {
    let keys = Keys::parse(sk_hex)?;
    if use_sqlite {
        Ok(CliStorage::new_offline_sqlite(keys).await?)
    } else {
        Ok(CliStorage::new_offline(keys).await?)
    }
}

#[tokio::main]
async fn main() -> Result<(), CliError> {
    // Set up tracing subscriber
    let subscriber = FmtSubscriber::builder()
        .with_max_level(Level::INFO)
        .finish();
    tracing::subscriber::set_global_default(subscriber)?;

    let matches = Command::new("dialog_cli")
        .version("1.0")
        .author("Dialog Team")
        .about("Dialog MLS CLI for private group messaging")
        .arg(
            Arg::new("secret_key")
                .long("secret-key")
                .short('s')
                .value_name("SECRET_KEY")
                .help("Secret key (hex). If not provided, reads from DIALOG_SECRET_KEY env var")
                .required(false)
        )
        .arg(
            Arg::new("debug")
                .long("debug")
                .help("Enable debug output")
                .action(clap::ArgAction::SetTrue)
                .global(true)
        )
        .arg(
            Arg::new("sqlite")
                .long("sqlite")
                .help("Use SQLite storage backend instead of memory storage")
                .action(clap::ArgAction::SetTrue)
                .global(true)
        )
        // Getting Started commands
        .subcommand(
            Command::new("generate-keys")
                .about("Create a new identity")
                .arg(
                    Arg::new("output")
                        .long("output")
                        .short('o')
                        .value_name("FILE")
                        .help("Output file path for keys")
                )
        )
        .subcommand(
            Command::new("get-pubkey")
                .about("View your public key")
        )
        .subcommand(
            Command::new("publish-profile")
                .about("Set up your profile")
                .arg(
                    Arg::new("name")
                        .long("name")
                        .short('n')
                        .value_name("NAME")
                        .help("Profile name")
                        .required(true)
                )
                .arg(
                    Arg::new("about")
                        .long("about")
                        .short('a')
                        .value_name("ABOUT")
                        .help("Profile description")
                )
                .arg(
                    Arg::new("picture")
                        .long("picture")
                        .short('p')
                        .value_name("URL")
                        .help("Profile picture URL")
                )
        )
        .subcommand(
            Command::new("publish-keypackages")
                .about("Make yourself discoverable")
                .arg(
                    Arg::new("count")
                        .long("count")
                        .short('c')
                        .value_name("COUNT")
                        .help("Number of key packages to publish (default: 10)")
                        .value_parser(clap::value_parser!(u32))
                )
        )
        
        // Daily Operations commands
        .subcommand(
            Command::new("send-message")
                .about("Send a message to a group")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
                .arg(
                    Arg::new("message")
                        .long("message")
                        .short('m')
                        .value_name("MESSAGE")
                        .help("Message content")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("fetch-messages")
                .about("Read messages from a group")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
                .arg(
                    Arg::new("limit")
                        .long("limit")
                        .short('l')
                        .value_name("LIMIT")
                        .help("Maximum number of messages to fetch (default: 50)")
                        .value_parser(clap::value_parser!(u32))
                )
                .arg(
                    Arg::new("since")
                        .long("since")
                        .short('s')
                        .value_name("TIMESTAMP")
                        .help("Fetch messages since timestamp (Unix seconds)")
                        .value_parser(clap::value_parser!(u64))
                )
        )
        .subcommand(
            Command::new("watch")
                .about("Watch for new messages in real-time")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("watch-all")
                .about("Watch for new messages in all groups")
        )
        .subcommand(
            Command::new("create-group")
                .about("Start a new conversation")
                .arg(
                    Arg::new("name")
                        .long("name")
                        .short('n')
                        .value_name("NAME")
                        .help("Group name")
                        .required(true)
                )
                .arg(
                    Arg::new("description")
                        .long("description")
                        .short('d')
                        .value_name("DESCRIPTION")
                        .help("Group description")
                )
                .arg(
                    Arg::new("members")
                        .long("members")
                        .short('m')
                        .value_name("PUBKEYS")
                        .help("Comma-separated list of member public keys")
                )
        )
        .subcommand(
            Command::new("list-groups")
                .about("See your groups")
        )
        .subcommand(
            Command::new("add-members")
                .about("Invite people to a group")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
                .arg(
                    Arg::new("members")
                        .long("members")
                        .short('m')
                        .value_name("PUBKEYS")
                        .help("Comma-separated list of public keys")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("add-contact")
                .about("Add a new contact")
                .arg(
                    Arg::new("pubkey")
                        .long("pubkey")
                        .short('p')
                        .value_name("PUBKEY")
                        .help("Public key of the contact")
                        .required(true)
                )
                .arg(
                    Arg::new("name")
                        .long("name")
                        .short('n')
                        .value_name("NAME")
                        .help("Contact name")
                )
        )
        .subcommand(
            Command::new("list-contacts")
                .about("View your contacts")
        )
        
        // Network & Connectivity commands
        .subcommand(
            Command::new("connect")
                .about("Connect to a relay")
                .arg(
                    Arg::new("relay")
                        .long("relay")
                        .short('r')
                        .value_name("URL")
                        .help("Relay URL. If not provided, reads from DIALOG_RELAY env var")
                )
        )
        .subcommand(
            Command::new("disconnect")
                .about("Disconnect from relays")
        )
        .subcommand(
            Command::new("status")
                .about("Check connection status")
        )
        
        // Profile & Identity Management commands
        .subcommand(
            Command::new("get-profile")
                .about("View a profile")
                .arg(
                    Arg::new("pubkey")
                        .long("pubkey")
                        .short('p')
                        .value_name("PUBKEY")
                        .help("Public key to fetch profile for (defaults to own profile)")
                        .required(false)
                )
        )
        .subcommand(
            Command::new("update-profile")
                .about("Update your profile")
                .arg(
                    Arg::new("name")
                        .long("name")
                        .short('n')
                        .value_name("NAME")
                        .help("Display name")
                )
                .arg(
                    Arg::new("about")
                        .long("about")
                        .short('a')
                        .value_name("ABOUT")
                        .help("About text")
                )
                .arg(
                    Arg::new("picture")
                        .long("picture")
                        .short('i')
                        .value_name("URL")
                        .help("Profile picture URL")
                )
        )
        .subcommand(
            Command::new("refresh-keypackages")
                .about("Maintain discoverability")
        )
        .subcommand(
            Command::new("list-keypackages")
                .about("Check key package status")
        )
        
        // Group Management commands
        .subcommand(
            Command::new("group-members")
                .about("View group member list")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("leave-group")
                .about("Exit a conversation")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("remove-member")
                .about("Remove a member (admin only)")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
                .arg(
                    Arg::new("member")
                        .long("member")
                        .short('m')
                        .value_name("PUBKEY")
                        .help("Public key of member to remove")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("delete-group")
                .about("Delete a group (admin only)")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("get-group-info")
                .about("View detailed group info")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("list-groups-verbose")
                .about("View detailed group listing")
        )
        
        // Invitations & Discovery commands
        .subcommand(
            Command::new("list-invites")
                .about("See pending invitations")
        )
        .subcommand(
            Command::new("accept-invite")
                .about("Join a group")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("reject-invite")
                .about("Decline an invitation")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("accept-all-invites")
                .about("Accept all pending invitations")
        )
        .subcommand(
            Command::new("remove-contact")
                .about("Remove a contact")
                .arg(
                    Arg::new("pubkey")
                        .long("pubkey")
                        .short('p')
                        .value_name("PUBKEY")
                        .help("Public key of contact to remove")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("sync-contacts")
                .about("Update contact info")
        )
        
        // Data Management commands
        .subcommand(
            Command::new("export-messages")
                .about("Export conversation history")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
                .arg(
                    Arg::new("output")
                        .long("output")
                        .short('o')
                        .value_name("FILE")
                        .help("Output file path")
                        .required(true)
                )
                .arg(
                    Arg::new("format")
                        .long("format")
                        .short('f')
                        .value_name("FORMAT")
                        .help("Export format (json, csv, txt)")
                        .value_parser(clap::value_parser!(String))
                        .default_value("json")
                )
        )
        .subcommand(
            Command::new("export-db")
                .about("Backup your data")
                .arg(
                    Arg::new("output")
                        .long("output")
                        .short('o')
                        .value_name("FILE")
                        .help("Output file path")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("inspect-db")
                .about("Inspect LMDB storage contents")
                .arg(
                    Arg::new("kinds")
                        .long("kinds")
                        .short('k')
                        .value_name("KINDS")
                        .help("Filter by event kinds (comma-separated numbers, e.g., 443,444,445)")
                        .value_parser(clap::value_parser!(String))
                )
                .arg(
                    Arg::new("details")
                        .long("details")
                        .short('d')
                        .help("Show detailed event information")
                        .action(clap::ArgAction::SetTrue)
                )
        )
        .subcommand(
            Command::new("export-events")
                .about("Export events to JSON")
                .arg(
                    Arg::new("output")
                        .long("output")
                        .short('o')
                        .value_name("FILE")
                        .help("Output file path (prints to stdout if not specified)")
                )
                .arg(
                    Arg::new("kinds")
                        .long("kinds")
                        .short('k')
                        .value_name("KINDS")
                        .help("Filter by event kinds (comma-separated numbers)")
                        .value_parser(clap::value_parser!(String))
                )
        )
        .subcommand(
            Command::new("import-db")
                .about("Restore from backup")
                .arg(
                    Arg::new("input")
                        .long("input")
                        .short('i')
                        .value_name("FILE")
                        .help("Input file path")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("db-info")
                .about("View database statistics")
        )
        .subcommand(
            Command::new("wipe-db")
                .about("Reset everything (DANGER!)")
                .arg(
                    Arg::new("confirm")
                        .long("confirm")
                        .help("Confirm database deletion")
                        .action(clap::ArgAction::SetTrue)
                )
        )
        
        // Troubleshooting & Debug commands
        .subcommand(
            Command::new("verify-group")
                .about("Check group integrity")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("sync-group")
                .about("Re-sync group state")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("process-commits")
                .about("Process pending updates")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("debug-tree-sync")
                .about("Diagnose sync issues")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("mls-tree")
                .about("Inspect MLS tree structure")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("dump-group-state")
                .about("Export full group state")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("generate-key-package")
                .about("Manual key package generation")
        )
        .get_matches();

    // Initialize debug system
    let debug_enabled = matches.get_flag("debug");
    if debug_enabled {
        use dialog_lib::debug::{set_debug_handler, StdoutDebugHandler};
        set_debug_handler(Box::new(StdoutDebugHandler::new(true)));
        DEBUG_ENABLED.store(true, Ordering::Relaxed);
    }

    match matches.subcommand() {
        // Commands that don't need secret key
        Some(("generate-keys", sub_matches)) => {
            let output = sub_matches.get_one::<String>("output").map(|s| s.as_str());
            identity::generate_keys(output)?;
            return Ok(());
        }
        
        _ => {} // Continue with other commands that need secret key
    }
    
    // Get secret key for commands that need it
    let sk_arg = matches.get_one::<String>("secret_key");
    let sk_hex = get_secret_key(sk_arg)?;
    
    // Get SQLite flag
    let use_sqlite = matches.get_flag("sqlite");
    if use_sqlite {
        println!("🗄️  Using SQLite storage backend");
    }

    match matches.subcommand() {
        // Database management commands
        Some(("wipe-db", sub_matches)) => {
            let confirm = sub_matches.get_flag("confirm");
            let storage = create_offline_storage(&sk_hex, use_sqlite).await?;
            database::wipe_db(&storage, confirm).await?;
        }
        
        Some(("db-info", _)) => {
            let storage = create_offline_storage(&sk_hex, use_sqlite).await?;
            database::db_info(&storage).await?;
        }
        
        Some(("export-db", sub_matches)) => {
            let output = sub_matches.get_one::<String>("output").unwrap();
            let storage = create_offline_storage(&sk_hex, use_sqlite).await?;
            database::export_db(&storage, output).await?;
        }
        
        Some(("inspect-db", sub_matches)) => {
            let kinds_str = sub_matches.get_one::<String>("kinds");
            let details = sub_matches.get_flag("details");
            
            let kinds = if let Some(kinds_str) = kinds_str {
                Some(kinds_str.split(',')
                    .filter_map(|s| s.trim().parse::<u16>().ok())
                    .collect())
            } else {
                None
            };
            
            let storage = create_offline_storage(&sk_hex, use_sqlite).await?;
            database::inspect_db(&storage, kinds, details).await?;
        }
        
        Some(("export-events", sub_matches)) => {
            let output = sub_matches.get_one::<String>("output").map(|s| s.as_str());
            let kinds_str = sub_matches.get_one::<String>("kinds");
            
            let kinds = if let Some(kinds_str) = kinds_str {
                Some(kinds_str.split(',')
                    .filter_map(|s| s.trim().parse::<u16>().ok())
                    .collect())
            } else {
                None
            };
            
            let storage = create_offline_storage(&sk_hex, use_sqlite).await?;
            database::export_events_json(&storage, output, kinds).await?;
        }
        
        Some(("import-db", sub_matches)) => {
            let input = sub_matches.get_one::<String>("input").unwrap();
            let keys = Keys::parse(&sk_hex)?;
            let storage_path = storage::get_user_storage_path(&keys.public_key())?;
            database::import_db(&storage_path, input).await?;
            println!("Note: Restart the CLI to use the imported database");
        }
        
        // Connection management commands
        Some(("connect", sub_matches)) => {
            let relay_url = sub_matches.get_one::<String>("relay").cloned();
            let mut storage = create_storage(&sk_hex, use_sqlite).await?;
            connection::connect(&mut storage, relay_url).await?;
        }
        
        Some(("disconnect", _)) => {
            let mut storage = create_storage(&sk_hex, use_sqlite).await?;
            connection::disconnect(&mut storage).await?;
        }
        
        Some(("status", _)) => {
            let storage = create_storage(&sk_hex, use_sqlite).await?;
            connection::status(&storage).await?;
        }
        
        // Identity & Profile Management commands
        Some(("get-pubkey", _)) => {
            let storage = create_offline_storage(&sk_hex, use_sqlite).await?;
            identity::get_pubkey(&storage)?;
        }
        
        Some(("publish-keypackages", sub_matches)) => {
            let count = sub_matches.get_one::<u32>("count").cloned();
            let storage = create_storage(&sk_hex, use_sqlite).await?;
            identity::publish_keypackages(&storage, count).await?;
        }
        
        Some(("list-keypackages", _)) => {
            let storage = create_storage(&sk_hex, use_sqlite).await?;
            identity::list_keypackages(&storage, true, None).await?;
        }
        
        Some(("refresh-keypackages", _)) => {
            let storage = create_storage(&sk_hex, use_sqlite).await?;
            identity::refresh_keypackages(&storage).await?;
        }
        
        Some(("publish-profile", sub_matches)) => {
            let name = sub_matches.get_one::<String>("name").unwrap();
            let about = sub_matches.get_one::<String>("about").map(|s| s.as_str());
            let picture = sub_matches.get_one::<String>("picture").map(|s| s.as_str());
            let storage = create_storage(&sk_hex, use_sqlite).await?;
            identity::publish_profile(&storage, name, about, picture).await?;
        }
        
        Some(("get-profile", sub_matches)) => {
            let pubkey = sub_matches.get_one::<String>("pubkey").map(|s| s.as_str());
            let storage = create_storage(&sk_hex, use_sqlite).await?;
            identity::get_profile(&storage, pubkey).await?;
        }
        
        Some(("update-profile", sub_matches)) => {
            let name = sub_matches.get_one::<String>("name").map(|s| s.as_str());
            let about = sub_matches.get_one::<String>("about").map(|s| s.as_str());
            let picture = sub_matches.get_one::<String>("picture").map(|s| s.as_str());
            let storage = create_storage(&sk_hex, use_sqlite).await?;
            identity::update_profile(&storage, name, about, picture).await?;
        }
        
        // Contact Management commands
        Some(("add-contact", sub_matches)) => {
            let pubkey = sub_matches.get_one::<String>("pubkey").unwrap();
            let name = sub_matches.get_one::<String>("name").map(|s| s.as_str());
            let storage = create_storage(&sk_hex, use_sqlite).await?;
            contact::add_contact(&storage, pubkey, name).await?;
        }
        
        Some(("list-contacts", _)) => {
            let storage = create_storage(&sk_hex, use_sqlite).await?;
            contact::list_contacts(&storage, false).await?;
        }
        
        Some(("remove-contact", sub_matches)) => {
            let pubkey = sub_matches.get_one::<String>("pubkey").unwrap();
            let storage = create_storage(&sk_hex, use_sqlite).await?;
            contact::remove_contact(&storage, pubkey).await?;
        }
        
        Some(("sync-contacts", _)) => {
            let storage = create_storage(&sk_hex, use_sqlite).await?;
            contact::sync_contacts(&storage).await?;
        }
        
        // Group Management commands
        Some(("generate-key-package", _)) => {
            println!("Command not yet implemented");
        }
        
        Some(("create-group", sub_matches)) => {
            let name = sub_matches.get_one::<String>("name").unwrap();
            let description = sub_matches.get_one::<String>("description").map(|s| s.as_str());
            let members = sub_matches.get_one::<String>("members").map(|s| s.as_str());
            let mut storage = create_storage(&sk_hex, use_sqlite).await?;
            group::create_group_with_members(&mut storage, name, description, members).await?
        }
        
        Some(("list-groups-verbose", _)) => {
            let storage = create_offline_storage(&sk_hex, use_sqlite).await?;
            group::list_groups_verbose(&storage).await?;
        }
        
        Some(("group-members", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            let storage = create_offline_storage(&sk_hex, use_sqlite).await?;
            group::get_group_members(&storage, group_id).await?;
        }
        
        Some(("leave-group", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            let storage = create_storage(&sk_hex, use_sqlite).await?;
            group::leave_group(&storage, group_id).await?;
        }
        
        Some(("delete-group", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            let storage = create_storage(&sk_hex, use_sqlite).await?;
            group::delete_group(&storage, group_id).await?;
        }
        
        Some(("add-members", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            let members = sub_matches.get_one::<String>("members").unwrap();
            let mut storage = create_storage(&sk_hex, use_sqlite).await?;
            group::add_members_to_group(&mut storage, group_id, members).await?
        }
        
        Some(("remove-member", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            let member = sub_matches.get_one::<String>("member").unwrap();
            let storage = create_storage(&sk_hex, use_sqlite).await?;
            group::remove_member_from_group(&storage, group_id, member).await?;
        }
        
        Some(("list-groups", _)) => {
            let storage = create_offline_storage(&sk_hex, use_sqlite).await?;
            let groups = storage.mls_service.list_groups().await?;
            
            if groups.is_empty() {
                println!("No groups found");
            } else {
                for group in groups {
                    println!("{}", hex::encode(&group));
                }
            }
        }
        
        Some(("list-invites", _)) => {
            let mut storage = create_storage(&sk_hex, use_sqlite).await?;
            group::list_pending_invites(&mut storage).await?
        }
        
        Some(("accept-invite", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            println!("🎯 CLI: Starting accept-invite for group: {}", group_id);
            let mut storage = create_storage(&sk_hex, use_sqlite).await?;
            println!("🏗️ CLI: Storage initialized, proceeding with accept-invite");
            group::accept_invite(&mut storage, group_id).await?;
            println!("✅ CLI: Accept-invite completed successfully");
        }
        
        Some(("reject-invite", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            let storage = create_storage(&sk_hex, use_sqlite).await?;
            group::reject_invite(&storage, group_id).await?;
        }
        
        Some(("accept-all-invites", _)) => {
            let mut storage = create_storage(&sk_hex, use_sqlite).await?;
            group::accept_all_invites(&mut storage).await?;
        }
        
        // Messaging commands
        Some(("send-message", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            let message = sub_matches.get_one::<String>("message").unwrap();
            let storage = create_storage(&sk_hex, use_sqlite).await?;
            message::send_message(&storage, group_id, message).await?;
        }
        
        Some(("fetch-messages", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            let limit = sub_matches.get_one::<u32>("limit").cloned().unwrap_or(50) as usize;
            let since = sub_matches.get_one::<u64>("since").cloned().map(|v| v as i64);
            let storage = create_storage(&sk_hex, use_sqlite).await?;
            message::fetch_messages(&storage, group_id, limit, since).await?;
        }
        
        Some(("watch", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            let storage = create_storage(&sk_hex, use_sqlite).await?;
            message::watch_group(&storage, group_id).await?;
        }
        
        Some(("watch-all", _)) => {
            let storage = create_storage(&sk_hex, use_sqlite).await?;
            message::watch_all_groups(&storage).await?;
        }
        
        Some(("export-messages", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            let output = sub_matches.get_one::<String>("output").unwrap();
            let format = sub_matches.get_one::<String>("format").unwrap();
            let storage = create_storage(&sk_hex, use_sqlite).await?;
            // For now, use fetch_messages_with_result to get the messages
            message::fetch_messages_with_result(&storage, group_id, 1000, None).await?;
            println!("Messages would be exported to: {} in {} format", output, format);
        }
        
        Some(("get-group-info", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            let storage = create_offline_storage(&sk_hex, use_sqlite).await?;
            group::get_group_info(&storage, group_id).await?;
        }
        
        // Debug & Diagnostics Commands
        Some(("mls-tree", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            commands::debug::mls_tree(&sk_hex, group_id).await?;
        }
        
        Some(("dump-group-state", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            commands::debug::dump_group_state(&sk_hex, group_id).await?;
        }
        
        Some(("verify-group", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            commands::debug::verify_group(&sk_hex, group_id).await?;
        }
        
        Some(("process-commits", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            commands::debug::process_commits(&sk_hex, group_id).await?;
        }
        
        Some(("sync-group", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            commands::debug::sync_group(&sk_hex, group_id).await?;
        }
        
        Some(("debug-tree-sync", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            commands::debug::debug_tree_sync(&sk_hex, group_id).await?;
        }
        
        _ => {
            println!("Invalid command. Use --help to see available commands.");
        }
    }
    
    Ok(())
}