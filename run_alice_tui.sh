#!/bin/bash
echo "Starting Alice's dialog_tui with ephemeral storage..."
DIALOG_RELAY_URLS=ws://localhost:10547 cargo run --bin dialog_tui -- --key alice --ephemeral