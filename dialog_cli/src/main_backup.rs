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

async fn create_storage(sk_hex: &str) -> Result<CliStorage, CliError> {
    let keys = Keys::parse(sk_hex)?;
    Ok(CliStorage::new(keys).await?)
}

async fn create_offline_storage(sk_hex: &str) -> Result<CliStorage, CliError> {
    let keys = Keys::parse(sk_hex)?;
    Ok(CliStorage::new_offline(keys).await?)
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
        // Getting Started commands
        .subcommand(
            Command::new("generate-keys")
                .about("Create a new identity")
                .next_help_heading("GETTING STARTED")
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
                .next_help_heading("GETTING STARTED")
        )
        .subcommand(
            Command::new("publish-profile")
                .about("Set up your profile")
                .next_help_heading("GETTING STARTED")
        )
        .subcommand(
            Command::new("publish-keypackages")
                .about("Make yourself discoverable")
                .next_help_heading("GETTING STARTED")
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
                .next_help_heading("DAILY OPERATIONS")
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
                .next_help_heading("DAILY OPERATIONS")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("watch")
                .about("Watch for new messages in real-time")
                .next_help_heading("DAILY OPERATIONS")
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
                .next_help_heading("DAILY OPERATIONS")
        )
        .subcommand(
            Command::new("create-group")
                .about("Start a new conversation")
                .next_help_heading("DAILY OPERATIONS")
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
        )
        .subcommand(
            Command::new("list-groups")
                .about("See your groups")
                .next_help_heading("DAILY OPERATIONS")
        )
        .subcommand(
            Command::new("add-members")
                .about("Invite people to a group")
                .next_help_heading("DAILY OPERATIONS")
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
                .next_help_heading("DAILY OPERATIONS")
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
                .next_help_heading("DAILY OPERATIONS")
        )
        
        // Network & Connectivity commands
        .subcommand(
            Command::new("connect")
                .about("Connect to a relay")
                .next_help_heading("NETWORK & CONNECTIVITY")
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
                .next_help_heading("NETWORK & CONNECTIVITY")
        )
        .subcommand(
            Command::new("status")
                .about("Check connection status")
                .next_help_heading("NETWORK & CONNECTIVITY")
        )
        
        // Data Management commands
        .subcommand(
            Command::new("export-messages")
                .about("Export conversation history")
                .next_help_heading("DATA MANAGEMENT")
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
        )
        .subcommand(
            Command::new("export-db")
                .about("Backup your data")
                .next_help_heading("DATA MANAGEMENT")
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
            Command::new("import-db")
                .about("Restore from backup")
                .next_help_heading("DATA MANAGEMENT")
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
                .next_help_heading("DATA MANAGEMENT")
        )
        .subcommand(
            Command::new("wipe-db")
                .about("Reset everything (DANGER!)")
                .next_help_heading("DATA MANAGEMENT")
                .arg(
                    Arg::new("confirm")
                        .long("confirm")
                        .help("Confirm database deletion")
                        .action(clap::ArgAction::SetTrue)
                )
        )
        
        // Profile & Identity Management commands
        .subcommand(
            Command::new("get-profile")
                .about("View a profile")
                .next_help_heading("PROFILE & IDENTITY")
                .arg(
                    Arg::new("pubkey")
                        .long("pubkey")
                        .short('p')
                        .value_name("PUBKEY")
                        .help("Public key to fetch profile for")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("update-profile")
                .about("Update your profile")
                .next_help_heading("PROFILE & IDENTITY")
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
                .next_help_heading("PROFILE & IDENTITY")
        )
        .subcommand(
            Command::new("list-keypackages")
                .about("Check key package status")
                .next_help_heading("PROFILE & IDENTITY")
        )
        
        // Group Management commands
        .subcommand(
            Command::new("group-members")
                .about("View group member list")
                .next_help_heading("GROUP MANAGEMENT")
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
                .next_help_heading("GROUP MANAGEMENT")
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
                .next_help_heading("GROUP MANAGEMENT")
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
                .next_help_heading("GROUP MANAGEMENT")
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
                .next_help_heading("GROUP MANAGEMENT")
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
                .next_help_heading("GROUP MANAGEMENT")
        )
        
        // Invitations & Discovery commands
        .subcommand(
            Command::new("list-invites")
                .about("See pending invitations")
                .next_help_heading("INVITATIONS & DISCOVERY")
        )
        .subcommand(
            Command::new("accept-invite")
                .about("Join a group")
                .next_help_heading("INVITATIONS & DISCOVERY")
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
                .next_help_heading("INVITATIONS & DISCOVERY")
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
                .next_help_heading("INVITATIONS & DISCOVERY")
        )
        .subcommand(
            Command::new("remove-contact")
                .about("Remove a contact")
                .next_help_heading("INVITATIONS & DISCOVERY")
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
                .next_help_heading("INVITATIONS & DISCOVERY")
        )
        
        // Troubleshooting & Debug commands
        .subcommand(
            Command::new("verify-group")
                .about("Check group integrity")
                .next_help_heading("TROUBLESHOOTING & DEBUG")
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
                .next_help_heading("TROUBLESHOOTING & DEBUG")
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
                .next_help_heading("TROUBLESHOOTING & DEBUG")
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
                .next_help_heading("TROUBLESHOOTING & DEBUG")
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
                .next_help_heading("TROUBLESHOOTING & DEBUG")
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
                .next_help_heading("TROUBLESHOOTING & DEBUG")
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
                .next_help_heading("TROUBLESHOOTING & DEBUG")
        )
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
                .about("Disconnect from all relays")
        )
        .subcommand(
            Command::new("status")
                .about("Show connection status")
        )
        // Identity & Profile Management
        .subcommand(
            Command::new("generate-keys")
                .about("Generate new keys (creates new identity)")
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
                .about("Get the public key for this secret key")
        )
        .subcommand(
            Command::new("publish-keypackages")
                .about("Generate and publish key packages")
                .arg(
                    Arg::new("count")
                        .long("count")
                        .short('c')
                        .value_name("COUNT")
                        .help("Number of key packages to publish (default: 10)")
                        .value_parser(clap::value_parser!(u32))
                )
        )
        .subcommand(
            Command::new("list-keypackages")
                .about("List published key packages")
                .arg(
                    Arg::new("mine")
                        .long("mine")
                        .help("List only my key packages")
                        .action(clap::ArgAction::SetTrue)
                )
                .arg(
                    Arg::new("pubkey")
                        .long("pubkey")
                        .value_name("PUBKEY")
                        .help("List key packages for specific pubkey")
                )
        )
        .subcommand(
            Command::new("refresh-keypackages")
                .about("Refresh key packages")
        )
        .subcommand(
            Command::new("publish-profile")
                .about("Publish profile")
                .arg(
                    Arg::new("name")
                        .long("name")
                        .value_name("NAME")
                        .help("Profile name")
                        .required(true)
                )
                .arg(
                    Arg::new("about")
                        .long("about")
                        .value_name("ABOUT")
                        .help("Profile description")
                )
                .arg(
                    Arg::new("picture")
                        .long("picture")
                        .value_name("URL")
                        .help("Profile picture URL")
                )
        )
        .subcommand(
            Command::new("get-profile")
                .about("Get profile")
                .arg(
                    Arg::new("pubkey")
                        .long("pubkey")
                        .value_name("PUBKEY")
                        .help("Public key (default: own profile)")
                )
        )
        .subcommand(
            Command::new("update-profile")
                .about("Update profile")
                .arg(
                    Arg::new("name")
                        .long("name")
                        .value_name("NAME")
                        .help("New profile name")
                )
                .arg(
                    Arg::new("about")
                        .long("about")
                        .value_name("ABOUT")
                        .help("New profile description")
                )
                .arg(
                    Arg::new("picture")
                        .long("picture")
                        .value_name("URL")
                        .help("New profile picture URL")
                )
        )
        // Contact Management
        .subcommand(
            Command::new("add-contact")
                .about("Add contact")
                .arg(
                    Arg::new("pubkey")
                        .long("pubkey")
                        .value_name("PUBKEY")
                        .help("Public key of contact")
                        .required(true)
                )
                .arg(
                    Arg::new("fetch_profile")
                        .long("fetch-profile")
                        .help("Fetch profile information")
                        .action(clap::ArgAction::SetTrue)
                )
        )
        .subcommand(
            Command::new("list-contacts")
                .about("List contacts")
                .arg(
                    Arg::new("with_profiles")
                        .long("with-profiles")
                        .help("Include profile information")
                        .action(clap::ArgAction::SetTrue)
                )
        )
        .subcommand(
            Command::new("remove-contact")
                .about("Remove contact")
                .arg(
                    Arg::new("pubkey")
                        .long("pubkey")
                        .value_name("PUBKEY")
                        .help("Public key of contact to remove")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("sync-contacts")
                .about("Sync contacts (fetch latest profiles)")
        )
        // Existing commands
        .subcommand(
            Command::new("generate-key-package")
                .about("Generate a new key package")
        )
        .subcommand(
            Command::new("create-group")
                .about("Create a new MLS group")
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
                        .value_name("PUBKEY1,PUBKEY2,...")
                        .help("Comma-separated list of member public keys")
                )
                .arg(
                    Arg::new("from_contacts")
                        .long("from-contacts")
                        .help("Create group with all contacts as members")
                        .action(clap::ArgAction::SetTrue)
                )
        )
        .subcommand(
            Command::new("list-groups-verbose")
                .about("List all groups with detailed information")
        )
        .subcommand(
            Command::new("group-members")
                .about("Get group members")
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
                .about("Leave group")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("delete-group")
                .about("Delete group (admin only)")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("add-members")
                .about("Add members to group")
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
                        .value_name("PUBKEY1,PUBKEY2,...")
                        .help("Comma-separated list of member public keys")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("remove-member")
                .about("Remove member from group")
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
                        .value_name("PUBKEY")
                        .help("Member public key")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("list-groups")
                .about("List all MLS groups")
        )
        .subcommand(
            Command::new("list-invites")
                .about("List pending group invites")
        )
        .subcommand(
            Command::new("accept-invite")
                .about("Accept a group invite")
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
                .about("Reject a group invite")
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
                .about("Accept all pending group invites")
        )
        .subcommand(
            Command::new("send-message")
                .about("Send a message to a group")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .short('g')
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
                .about("Fetch messages for a group")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .short('g')
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
                .arg(
                    Arg::new("since")
                        .long("since")
                        .value_name("TIMESTAMP")
                        .help("Fetch messages since timestamp (Unix seconds)")
                )
                .arg(
                    Arg::new("limit")
                        .long("limit")
                        .value_name("NUMBER")
                        .help("Maximum number of messages to fetch")
                        .default_value("50")
                )
        )
        .subcommand(
            Command::new("watch")
                .about("Watch for new messages in a group (real-time)")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .short('g')
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("watch-all")
                .about("Watch for new messages in all groups (real-time)")
        )
        .subcommand(
            Command::new("export-messages")
                .about("Export messages from a group")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .short('g')
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
                .arg(
                    Arg::new("format")
                        .long("format")
                        .value_name("FORMAT")
                        .help("Export format")
                        .value_parser(["json", "csv", "txt"])
                        .default_value("json")
                )
                .arg(
                    Arg::new("output")
                        .long("output")
                        .short('o')
                        .value_name("FILE")
                        .help("Output file (default: stdout)")
                )
        )
        .subcommand(
            Command::new("get-group-info")
                .about("Get group information")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .short('g')
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
        )
        // Debug & Diagnostics Commands
        .subcommand(
            Command::new("mls-tree")
                .about("Inspect MLS tree structure for a group")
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
                .about("Dump complete group state for debugging")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
        )
        .subcommand(
            Command::new("verify-group")
                .about("Verify group consistency and integrity")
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
                .about("Process any pending commits for a group")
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
                .about("Re-sync group state from relay")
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
                .about("Debug TreeSync errors and provide detailed diagnostics")
                .arg(
                    Arg::new("group_id")
                        .long("group-id")
                        .value_name("GROUP_ID")
                        .help("Group ID (hex)")
                        .required(true)
                )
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

    match matches.subcommand() {
        // Database management commands
        Some(("wipe-db", sub_matches)) => {
            let confirm = sub_matches.get_flag("confirm");
            let storage = create_offline_storage(&sk_hex).await?;
            database::wipe_db(&storage, confirm).await?;
        }
        
        Some(("db-info", _)) => {
            let storage = create_offline_storage(&sk_hex).await?;
            database::db_info(&storage).await?;
        }
        
        Some(("export-db", sub_matches)) => {
            let output = sub_matches.get_one::<String>("output").unwrap();
            let storage = create_offline_storage(&sk_hex).await?;
            database::export_db(&storage, output).await?;
        }
        
        Some(("import-db", sub_matches)) => {
            let input = sub_matches.get_one::<String>("input").unwrap();
            let keys = Keys::parse(&sk_hex)?;
            let storage_path = dialog_lib::get_user_storage_path(&keys.public_key())?;
            database::import_db(&storage_path, input).await?;
            println!("Note: Restart the CLI to use the imported database");
        }
        
        // Connection management commands
        Some(("connect", sub_matches)) => {
            let relay_url = sub_matches.get_one::<String>("relay").cloned();
            let mut storage = create_storage(&sk_hex).await?;
            connection::connect(&mut storage, relay_url).await?;
        }
        
        Some(("disconnect", _)) => {
            let mut storage = create_storage(&sk_hex).await?;
            connection::disconnect(&mut storage).await?;
        }
        
        Some(("status", _)) => {
            let storage = create_storage(&sk_hex).await?;
            connection::status(&storage).await?;
        }
        
        // Identity & Profile Management commands
        
        Some(("get-pubkey", _)) => {
            let storage = create_offline_storage(&sk_hex).await?;
            identity::get_pubkey(&storage)?;
        }
        
        Some(("publish-keypackages", sub_matches)) => {
            let count = sub_matches.get_one::<u32>("count").cloned();
            let storage = create_storage(&sk_hex).await?;
            identity::publish_keypackages(&storage, count).await?;
        }
        
        Some(("list-keypackages", sub_matches)) => {
            let mine = sub_matches.get_flag("mine");
            let pubkey = sub_matches.get_one::<String>("pubkey").map(|s| s.as_str());
            let storage = create_storage(&sk_hex).await?;
            identity::list_keypackages(&storage, mine, pubkey).await?;
        }
        
        Some(("refresh-keypackages", _)) => {
            let storage = create_storage(&sk_hex).await?;
            identity::refresh_keypackages(&storage).await?;
        }
        
        Some(("publish-profile", sub_matches)) => {
            let name = sub_matches.get_one::<String>("name").unwrap();
            let about = sub_matches.get_one::<String>("about").map(|s| s.as_str());
            let picture = sub_matches.get_one::<String>("picture").map(|s| s.as_str());
            let storage = create_storage(&sk_hex).await?;
            identity::publish_profile(&storage, name, about, picture).await?;
        }
        
        Some(("get-profile", sub_matches)) => {
            let pubkey = sub_matches.get_one::<String>("pubkey").map(|s| s.as_str());
            let storage = create_storage(&sk_hex).await?;
            identity::get_profile(&storage, pubkey).await?;
        }
        
        Some(("update-profile", sub_matches)) => {
            let name = sub_matches.get_one::<String>("name").map(|s| s.as_str());
            let about = sub_matches.get_one::<String>("about").map(|s| s.as_str());
            let picture = sub_matches.get_one::<String>("picture").map(|s| s.as_str());
            let storage = create_storage(&sk_hex).await?;
            identity::update_profile(&storage, name, about, picture).await?;
        }
        
        // Contact Management commands
        Some(("add-contact", sub_matches)) => {
            let pubkey = sub_matches.get_one::<String>("pubkey").unwrap();
            let fetch_profile = sub_matches.get_flag("fetch_profile");
            let storage = create_storage(&sk_hex).await?;
            contact::add_contact(&storage, pubkey, fetch_profile).await?;
        }
        
        Some(("list-contacts", sub_matches)) => {
            let with_profiles = sub_matches.get_flag("with_profiles");
            let storage = create_storage(&sk_hex).await?;
            contact::list_contacts(&storage, with_profiles).await?;
        }
        
        Some(("remove-contact", sub_matches)) => {
            let pubkey = sub_matches.get_one::<String>("pubkey").unwrap();
            let storage = create_storage(&sk_hex).await?;
            contact::remove_contact(&storage, pubkey).await?;
        }
        
        Some(("sync-contacts", _)) => {
            let storage = create_storage(&sk_hex).await?;
            contact::sync_contacts(&storage).await?;
        }
        
        // Enhanced Group Management commands
        Some(("list-groups-verbose", _)) => {
            let storage = create_offline_storage(&sk_hex).await?;
            group::list_groups_verbose(&storage).await?;
        }
        
        Some(("group-members", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            let storage = create_offline_storage(&sk_hex).await?;
            group::get_group_members(&storage, group_id).await?;
        }
        
        Some(("leave-group", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            let storage = create_storage(&sk_hex).await?;
            group::leave_group(&storage, group_id).await?;
        }
        
        Some(("delete-group", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            let storage = create_storage(&sk_hex).await?;
            group::delete_group(&storage, group_id).await?;
        }
        
        Some(("add-members", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            let members = sub_matches.get_one::<String>("members").unwrap();
            let storage = create_storage(&sk_hex).await?;
            group::add_members_to_group(&storage, group_id, members).await?;
        }
        
        Some(("remove-member", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            let member = sub_matches.get_one::<String>("member").unwrap();
            let storage = create_storage(&sk_hex).await?;
            group::remove_member_from_group(&storage, group_id, member).await?;
        }
        
        // Existing commands
        
        Some(("generate-key-package", _)) => {
            let storage = create_storage(&sk_hex).await?;
            let result = storage.mls_service.generate_key_package().await?;
            println!("Generated key package with {} bytes", result.serialized_key_package.len());
            println!("Key package signature: {}", nostr::util::hex::encode(&result.serialized_key_package[..32.min(result.serialized_key_package.len())]));
        }
        
        Some(("create-group", sub_matches)) => {
            let name = sub_matches.get_one::<String>("name").unwrap();
            let description = sub_matches.get_one::<String>("description").map(|s| s.as_str());
            let members = sub_matches.get_one::<String>("members").map(|s| s.as_str());
            let from_contacts = sub_matches.get_flag("from_contacts");
            
            let storage = create_storage(&sk_hex).await?;
            
            if from_contacts {
                group::create_group_from_contacts(&storage, name, description).await?;
            } else {
                group::create_group_with_members(&storage, name, description, members).await?;
            }
        }
        
        Some(("list-groups", _)) => {
            let storage = create_offline_storage(&sk_hex).await?;
            let groups = storage.mls_service.list_groups().await?;
            
            if groups.is_empty() {
                println!("No groups found");
            } else {
                println!("Groups ({}):", groups.len());
                for group_id in groups {
                    let group_id_hex = nostr::util::hex::encode(&group_id);
                    println!("  {}", group_id_hex);
                    
                    // Try to get group metadata
                    if let Ok(metadata) = storage.mls_service.get_group_metadata(&group_id).await {
                        println!("    Name: {}", metadata.name());
                        println!("    Description: {}", metadata.description());
                    }
                }
            }
        }
        
        Some(("list-invites", _)) => {
            let storage = create_storage(&sk_hex).await?;
            group::list_pending_invites(&storage).await?;
        }
        
        Some(("accept-invite", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            let storage = create_storage(&sk_hex).await?;
            group::accept_invite(&storage, group_id).await?;
        }
        
        Some(("reject-invite", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            let storage = create_storage(&sk_hex).await?;
            group::reject_invite(&storage, group_id).await?;
        }
        
        Some(("accept-all-invites", _)) => {
            let storage = create_storage(&sk_hex).await?;
            group::accept_all_invites(&storage).await?;
        }
        
        Some(("send-message", sub_matches)) => {
            let group_id_hex = sub_matches.get_one::<String>("group_id").unwrap();
            let message = sub_matches.get_one::<String>("message").unwrap();
            
            let storage = create_storage(&sk_hex).await?;
            message::send_message(&storage, group_id_hex, message).await?;
        }
        
        Some(("fetch-messages", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            let limit = sub_matches.get_one::<String>("limit")
                .unwrap()
                .parse::<usize>()
                .unwrap_or(50);
            let since = sub_matches.get_one::<String>("since")
                .and_then(|s| s.parse::<i64>().ok());
            
            let storage = create_storage(&sk_hex).await?;
            commands::message::fetch_messages(&storage, group_id, limit, since).await?;
        }
        
        Some(("watch", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            let storage = create_storage(&sk_hex).await?;
            commands::message::watch_group(&storage, group_id).await?;
        }
        
        Some(("watch-all", _)) => {
            let storage = create_storage(&sk_hex).await?;
            commands::message::watch_all_groups(&storage).await?;
        }
        
        Some(("export-messages", sub_matches)) => {
            let group_id = sub_matches.get_one::<String>("group_id").unwrap();
            let format = sub_matches.get_one::<String>("format").unwrap();
            let output = sub_matches.get_one::<String>("output").map(|s| s.as_str());
            
            let storage = create_storage(&sk_hex).await?;
            
            // For now, use the fetch_messages function and format the output
            println!("Note: Message export functionality is partially implemented");
            println!("Using fetch_messages for now. Full export with format '{}' coming soon.", format);
            
            if let Some(output_file) = output {
                println!("Would export to: {}", output_file);
            }
            
            commands::message::fetch_messages(&storage, group_id, 1000, None).await?;
        }
        
        Some(("get-group-info", sub_matches)) => {
            let group_id_hex = sub_matches.get_one::<String>("group_id").unwrap();
            let group_id = nostr::util::hex::decode(group_id_hex)?;
            
            let storage = create_storage(&sk_hex).await?;
            
            match storage.mls_service.get_group_metadata(&group_id).await {
                Ok(metadata) => {
                    println!("Group: {}", group_id_hex);
                    println!("Name: {}", metadata.name());
                    println!("Description: {}", metadata.description());
                    println!("Admins: {:?}", metadata.admins.iter().map(|pk| pk.to_hex()).collect::<Vec<_>>());
                    println!("Relays: {:?}", metadata.relays.iter().map(|url| url.to_string()).collect::<Vec<_>>());
                    
                    // Get group members
                    match storage.mls_service.get_group_members(&group_id).await {
                        Ok(members) => {
                            println!("Members ({}):", members.len());
                            for (pubkey, leaf_index) in members {
                                println!("  {} (leaf: {})", pubkey.to_hex(), leaf_index.u32());
                            }
                        }
                        Err(e) => println!("Failed to get members: {}", e),
                    }
                }
                Err(e) => {
                    println!("Failed to get group info: {}", e);
                }
            }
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
            println!("No subcommand specified. Use --help for usage information.");
        }
    }

    Ok(())
}