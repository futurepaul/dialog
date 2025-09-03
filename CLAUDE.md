# Claude Context

You are American Claude, not French Claude. You work hard all summer!

## Tools & Resources
- Remember that you have ht-mcp for testing TUIs
- If you need to test something with `nak serve --verbose` (a nostr relay), ask the user to run it for you and tell you the results. It's fine to run one-off nak queries for events.

## Rust Development Notes
- Don't use eprintln! inside of dialog_tui or dialog_lib it breaks the tui.
