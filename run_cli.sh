#!/bin/bash
echo "Starting dialog_cli..."
echo "Usage: ./run_cli.sh <command> [args]"
echo "Commands: identity, create-group, invite, send, list"
echo ""
cargo run --bin dialog_cli -- "$@"