use clap::{Arg, Command};
use dotenv::{dotenv, from_path};
use nostr::{Keys, PublicKey};
use std::{env, path::PathBuf, fs};
use thiserror::Error;
use tracing::Level;
use tracing_subscriber::FmtSubscriber;

mod storage;
use storage::CliStorage;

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

    #[error("Invalid hex string format")]
    InvalidHex,
    
    #[error("Invalid pubkey format")]
    InvalidPubkey,
    
    #[error("Group not found")]
    GroupNotFound,
    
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

fn get_secret_key(key_arg: &str) -> Result<String, CliError> {
    match key_arg {
        "env" => {
            find_and_load_env();
            env::var("DIALOG_SECRET_KEY").map_err(CliError::Env)
        }
        _ => Ok(key_arg.to_string()),
    }
}

async fn create_storage(sk_hex: &str) -> Result<CliStorage, CliError> {
    let keys = Keys::parse(sk_hex)?;
    Ok(CliStorage::new(keys)?)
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
                .help("Secret key (hex) or 'env' to read from DIALOG_SECRET_KEY env var")
                .required(true)
        )
        .subcommand(
            Command::new("get-pubkey")
                .about("Get the public key for this secret key")
        )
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
                        .required(true)
                )
        )
        .subcommand(
            Command::new("list-groups")
                .about("List all MLS groups")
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
        .get_matches();

    // Get secret key
    let sk_arg = matches.get_one::<String>("secret_key").unwrap();
    let sk_hex = get_secret_key(sk_arg)?;

    match matches.subcommand() {
        Some(("get-pubkey", _)) => {
            let keys = Keys::parse(&sk_hex)?;
            println!("{}", keys.public_key().to_hex());
        }
        
        Some(("generate-key-package", _)) => {
            let storage = create_storage(&sk_hex).await?;
            let result = storage.mls_service.generate_key_package().await?;
            println!("Generated key package with {} bytes", result.serialized_key_package.len());
            println!("Key package signature: {}", nostr::util::hex::encode(&result.serialized_key_package[..32.min(result.serialized_key_package.len())]));
        }
        
        Some(("create-group", sub_matches)) => {
            let name = sub_matches.get_one::<String>("name").unwrap();
            let description = sub_matches.get_one::<String>("description").unwrap();
            
            let storage = create_storage(&sk_hex).await?;
            
            let config = dialog_mls::NostrGroupConfigData {
                name: name.clone(),
                description: description.clone(),
                admins: vec![storage.keys.public_key()],
                relays: vec!["wss://relay.primal.net".to_string()],
                image_url: None,
                image_key: None,
            };
            
            let result = storage.mls_service.create_group(config).await?;
            let group_id_hex = nostr::util::hex::encode(&result.group_state.group_id);
            
            println!("Created group: {}", group_id_hex);
            println!("Group epoch: {}", result.group_state.epoch);
        }
        
        Some(("list-groups", _)) => {
            let storage = create_storage(&sk_hex).await?;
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
        
        Some(("send-message", sub_matches)) => {
            let group_id_hex = sub_matches.get_one::<String>("group_id").unwrap();
            let message = sub_matches.get_one::<String>("message").unwrap();
            
            let group_id = nostr::util::hex::decode(group_id_hex)?;
            let storage = create_storage(&sk_hex).await?;
            
            let event_id = storage.mls_service.send_message(&group_id, message).await?;
            println!("Sent message with event ID: {}", event_id.to_hex());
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
        
        _ => {
            println!("No subcommand specified. Use --help for usage information.");
        }
    }

    Ok(())
}