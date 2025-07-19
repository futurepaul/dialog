use crate::CliError;
use nostr::{Event, Filter};
use nostr_sdk::prelude::*;
use std::time::Duration;

/// Subscribe to a filter and wait for events with a timeout
#[allow(dead_code)]
pub async fn subscribe_and_wait(
    client: &Client,
    filter: Filter,
    wait_duration: Duration,
) -> Result<Vec<Event>, CliError> {
    // Create a unique subscription ID
    let sub_id = SubscriptionId::generate();
    
    // Subscribe with the filter
    client.subscribe_with_id(sub_id.clone(), filter.clone(), None).await
        .map_err(|e| CliError::General(format!("Failed to subscribe: {}", e)))?;
    
    // Wait for the specified duration
    tokio::time::sleep(wait_duration).await;
    
    // Query the local database for results
    let events = client.database().query(filter).await
        .map_err(|e| CliError::General(format!("Failed to query events: {}", e)))?;
    
    // Unsubscribe to clean up
    client.unsubscribe(&sub_id).await;
    
    Ok(events.into_iter().collect())
}

/// Subscribe and wait for a single event (like a profile)
#[allow(dead_code)]
pub async fn subscribe_and_get_one(
    client: &Client,
    filter: Filter,
    wait_duration: Duration,
) -> Result<Option<Event>, CliError> {
    let events = subscribe_and_wait(client, filter, wait_duration).await?;
    Ok(events.into_iter().next())
}

/// More advanced version that can return early if we get the expected number of events
#[allow(dead_code)]
pub async fn subscribe_and_wait_for_count(
    client: &Client,
    filter: Filter,
    expected_count: usize,
    max_wait: Duration,
) -> Result<Vec<Event>, CliError> {
    let sub_id = SubscriptionId::generate();
    
    // Subscribe with the filter
    client.subscribe_with_id(sub_id.clone(), filter.clone(), None).await
        .map_err(|e| CliError::General(format!("Failed to subscribe: {}", e)))?;
    
    // Poll for events with exponential backoff
    let mut events = Vec::new();
    let mut wait_time = Duration::from_millis(100);
    let start = tokio::time::Instant::now();
    
    while start.elapsed() < max_wait {
        // Query the database
        let new_events = client.database().query(filter.clone()).await
            .map_err(|e| CliError::General(format!("Failed to query events: {}", e)))?;
        
        events = new_events.into_iter().collect();
        
        // If we have enough events, return early
        if events.len() >= expected_count {
            break;
        }
        
        // Wait before next check
        tokio::time::sleep(wait_time).await;
        
        // Increase wait time (exponential backoff with cap)
        wait_time = std::cmp::min(wait_time * 2, Duration::from_millis(500));
    }
    
    // Unsubscribe to clean up
    client.unsubscribe(&sub_id).await;
    
    Ok(events)
}

/// Watch for events matching a filter with a callback
#[allow(dead_code)]
pub async fn watch_with_callback<F>(
    client: &Client,
    filter: Filter,
    max_wait: Duration,
    mut callback: F,
) -> Result<Vec<Event>, CliError>
where
    F: FnMut(&Event) -> bool,
{
    let sub_id = SubscriptionId::generate();
    
    // Subscribe with the filter
    client.subscribe_with_id(sub_id.clone(), filter.clone(), None).await
        .map_err(|e| CliError::General(format!("Failed to subscribe: {}", e)))?;
    
    let mut matching_events = Vec::new();
    let mut wait_time = Duration::from_millis(100);
    let start = tokio::time::Instant::now();
    
    while start.elapsed() < max_wait {
        // Query the database
        let events = client.database().query(filter.clone()).await
            .map_err(|e| CliError::General(format!("Failed to query events: {}", e)))?;
        
        // Check each event with the callback
        let mut found_match = false;
        for event in events {
            if callback(&event) {
                matching_events.push(event);
                found_match = true;
            }
        }
        
        // If callback returned true for any event, we can return
        if found_match {
            break;
        }
        
        // Wait before next check
        tokio::time::sleep(wait_time).await;
        
        // Increase wait time (exponential backoff with cap)
        wait_time = std::cmp::min(wait_time * 2, Duration::from_millis(500));
    }
    
    // Unsubscribe to clean up
    client.unsubscribe(&sub_id).await;
    
    Ok(matching_events)
}