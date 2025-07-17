use crate::{CliError, CliStorage};
use dialog_lib::types::ConnectionStatus;
use nostr_sdk::prelude::*;
use nostr::RelayUrl;
use std::env;

pub async fn connect(storage: &mut CliStorage, relay_url: Option<String>) -> Result<(), CliError> {
    let url = relay_url
        .or_else(|| env::var("DIALOG_RELAY").ok())
        .ok_or_else(|| CliError::General("No relay URL provided. Use --relay flag or set DIALOG_RELAY env var".to_string()))?;
    
    println!("Connecting to relay: {}", url);
    
    // Update the relay URL in storage if different
    if storage.relay_url != url {
        storage.relay_url = url.clone();
    }
    
    // Add relay to client
    storage.dialog_lib()?.client().add_relay(&url).await
        .map_err(|e| CliError::General(format!("Failed to add relay: {}", e)))?;
    
    // Connect to relay
    storage.dialog_lib()?.client().connect().await;
    
    // Wait a moment for connection to establish
    tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;
    
    // Check connection status
    let relays = storage.dialog_lib()?.client().relays().await;
    let relay_url = RelayUrl::parse(&url)
        .map_err(|e| CliError::General(format!("Invalid relay URL: {}", e)))?;
    
    if let Some(relay) = relays.get(&relay_url) {
        if relay.is_connected() {
            println!("Successfully connected to {}", url);
            storage.connection_status = ConnectionStatus::Connected;
        } else {
            println!("Failed to connect to {}", url);
            storage.connection_status = ConnectionStatus::Disconnected;
        }
    }
    
    Ok(())
}

pub async fn disconnect(storage: &mut CliStorage) -> Result<(), CliError> {
    println!("Disconnecting from all relays...");
    
    storage.dialog_lib()?.client().disconnect().await;
    
    storage.connection_status = ConnectionStatus::Disconnected;
    println!("Disconnected successfully");
    
    Ok(())
}

pub async fn status(storage: &CliStorage) -> Result<(), CliError> {
    println!("Connection Status:");
    println!("  Status: {:?}", storage.connection_status);
    println!("  Default relay: {}", storage.relay_url);
    
    let relays = storage.dialog_lib()?.client().relays().await;
    println!("\nRelays ({}):", relays.len());
    
    for (url, relay) in relays.iter() {
        let stats = relay.stats();
        println!("  {} - {}", 
            url,
            if relay.is_connected() { "Connected" } else { "Disconnected" }
        );
        println!("    Bytes sent: {}", stats.bytes_sent());
        println!("    Bytes received: {}", stats.bytes_received());
        println!("    Connected at: {:?}", stats.connected_at());
        
        if let Some(latency) = stats.latency() {
            println!("    Latency: {:?}", latency);
        }
    }
    
    Ok(())
}