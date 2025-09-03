use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use tui_textarea::TextArea;
use tokio::sync::mpsc;
use ratatui::widgets::ListState;
use dialog_lib::{DialogLib, Contact, Conversation, ConnectionStatus, AppMode, AppResult, ToBech32, hex, UiUpdate, PendingInvite, PublicKey, Message};
use dialog_lib::mls_service::MlsService;
use std::sync::Arc;
use fuzzy_matcher::{FuzzyMatcher, skim::SkimMatcherV2};
use chrono::{DateTime, Local};
use std::str::FromStr;

/// Helper function to format current timestamp in IRC style
fn format_timestamp() -> String {
    let now: DateTime<Local> = Local::now();
    format!("[{}]", now.format("%H:%M"))
}


#[derive(Debug, Clone)]
pub enum MessageType {
    Info,
    Success,
    Warning,
    Error,
    Normal,
}

#[derive(Debug, Clone)]
pub struct StatusMessage {
    pub content: String,
    pub message_type: MessageType,
}

#[derive(Debug, Clone)]
pub struct ConversationSuggestion {
    pub conversation: Conversation,
    pub score: i64,
    pub display_text: String,
}

#[derive(Debug)]
pub enum SelectionMode {
    None,
    InviteSelection { 
        invites: Vec<PendingInvite>, 
        state: ListState,
    },
    ConversationSelection { 
        state: ListState,
    },
    ContactSelection { 
        group_name: String,
        selections: Vec<bool>,
        state: ListState,
    },
    InviteConfirmation {
        invite: PendingInvite,
        accept: bool, // true if cursor is on "Accept", false if on "Reject"
    },
}

pub struct App {
    pub mode: AppMode,
    pub text_area: TextArea<'static>,
    pub connection_status: ConnectionStatus,
    pub active_conversation: Option<String>,
    pub contact_count: usize,
    pub pending_invites: usize,
    pub pending_invites_list: Vec<PendingInvite>,
    pub messages: Vec<StatusMessage>,  // For system messages/status
    pub conversation_messages: std::collections::HashMap<String, Vec<Message>>, // Per-conversation message history
    pub scroll_offset: usize,
    pub contacts: Vec<Contact>,
    pub conversations: Vec<Conversation>,
    pub dialog_lib: DialogLib,
    pub mls_service: Arc<MlsService>,
    
    // Search functionality
    pub conversation_suggestions: Vec<ConversationSuggestion>,
    pub selected_suggestion: usize,
    pub is_searching: bool,
    pub is_chat_switching: bool, // True when @ is used for chat switching
    pub search_query: String,
    pub search_start_pos: usize,
    
    // Real-time update receiver
    pub ui_update_rx: Option<mpsc::Receiver<UiUpdate>>,
    
    // Selection mode for interactive commands
    pub selection_mode: SelectionMode,
    
    // Command history
    pub command_history: Vec<String>,
    pub history_index: Option<usize>,
    
    // Sidebar state
    pub show_sidebar: bool,
    pub sidebar_selection: usize,
}

impl App {
    /// Convert MLS group states to conversations using real metadata
    async fn load_conversations_from_mls(mls_service: &Arc<MlsService>) -> Vec<Conversation> {
        // Get real groups from MLS service
        let group_states = match mls_service.list_groups().await {
            Ok(groups) => groups,
            Err(e) => {
                eprintln!("Error loading groups: {}", e);
                return Vec::new();
            }
        };
        
        let mut conversations = Vec::new();
        for group_state in group_states {
            // Get real metadata for each group
            let (name, id) = match mls_service.get_group_metadata(&group_state.group_id).await {
                Ok(metadata) => {
                    // Use the Nostr group ID (32 bytes) as the conversation ID
                    (metadata.name().to_string(), hex::encode(&metadata.nostr_group_id))
                },
                Err(_) => {
                    // Fallback if metadata fetch fails
                    let mls_id_hex = hex::encode(&group_state.group_id);
                    (format!("Group {}", &mls_id_hex[..8]), mls_id_hex)
                }
            };
            
            let conversation = Conversation {
                id,
                name,
                participants: vec![], // TODO: Get real participants using mls_service.get_group_members()
                last_message: None,   // TODO: Get real last message
                unread_count: 0,      // TODO: Implement unread tracking
            };
            
            conversations.push(conversation);
        }
        
        conversations
    }

    pub async fn new_with_service(dialog_lib: DialogLib) -> Result<Self, Box<dyn std::error::Error>> {
        let mut text_area = TextArea::default();
        text_area.set_cursor_line_style(ratatui::style::Style::default());
        text_area.set_placeholder_text("Type '/' to start a command");
        

        // Create channel for UI updates
        let (_ui_update_tx, ui_update_rx) = mpsc::channel(100);

        // Get initial data from the real service
        let contacts = dialog_lib.get_contacts().await.unwrap_or_default();
        
        // Get direct access to MLS service for local operations
        let mls_service = dialog_lib.mls_service().clone();

        // Load real conversations from MLS service
        let conversations = Self::load_conversations_from_mls(&mls_service).await;
        let connection_status = dialog_lib.get_connection_status().await.unwrap_or(ConnectionStatus::Disconnected);
        let pending_invites = dialog_lib.get_pending_invites_count().await.unwrap_or(0);
        let pending_invites_list = Vec::new(); // Will be populated when needed
        let active_conversation = dialog_lib.get_active_conversation().await.unwrap_or(None);

        // Get direct access to MLS service for local operations
        let mls_service = dialog_lib.mls_service().clone();

        // Don't auto-start subscription - let user connect manually

        let mut app = Self {
            mode: AppMode::Normal,
            text_area,
            connection_status,
            active_conversation,
            contact_count: contacts.len(),
            pending_invites,
            pending_invites_list,
            messages: Vec::new(),  // System messages
            conversation_messages: std::collections::HashMap::new(), // Per-conversation messages
            scroll_offset: 0,
            contacts,
            conversations,
            dialog_lib,
            mls_service,
            
            // Initialize search fields
            conversation_suggestions: Vec::new(),
            selected_suggestion: 0,
            is_searching: false,
            is_chat_switching: false,
            search_query: String::new(),
            search_start_pos: 0,
            
            // Real-time updates
            ui_update_rx: Some(ui_update_rx),
            
            // Interactive selection mode
            selection_mode: SelectionMode::None,
            
            // Command history
            command_history: Vec::new(),
            history_index: None,
            
            // Sidebar state
            show_sidebar: false,
            sidebar_selection: 0,
        };

        // Add welcome messages
        app.add_message("* Welcome to Dialog!");
        app.add_message("");
        app.add_message("/help for help, /status for your current setup");
        app.add_message(&format!("cwd: {}", std::env::current_dir().map(|p| p.display().to_string()).unwrap_or_else(|_| "unknown".to_string())));
        app.add_message("");

        // Show initial state info
        if app.contacts.is_empty() {
            app.add_message("No contacts yet. MLS mode active.");
        }
        if app.conversations.is_empty() {
            app.add_message("No conversations yet. Use CLI to create groups and invite this TUI.");
        }

        Ok(app)
    }

    pub async fn refresh_data(&mut self) {
        // Refresh contacts
        if let Ok(contacts) = self.dialog_lib.get_contacts().await {
            self.contacts = contacts;
            self.contact_count = self.contacts.len();
        }

        // Refresh conversations using real MLS data
        self.conversations = Self::load_conversations_from_mls(&self.mls_service).await;

        // Refresh connection status
        if let Ok(status) = self.dialog_lib.get_connection_status().await {
            self.connection_status = status;
        }

        // Refresh active conversation
        if let Ok(active) = self.dialog_lib.get_active_conversation().await {
            self.active_conversation = active;
        }

        // Refresh pending invites
        if let Ok(invites) = self.dialog_lib.get_pending_invites_count().await {
            self.pending_invites = invites;
        }
    }

    pub async fn handle_key(&mut self, key: KeyEvent) -> AppResult {
        // Handle selection mode navigation first
        if !matches!(self.selection_mode, SelectionMode::None) {
            return self.handle_selection_key(key).await;
        }
        
        match key.code {
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                return AppResult::Exit;
            }
            KeyCode::Char('b') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.show_sidebar = !self.show_sidebar;
                if self.show_sidebar {
                    // Fetch pending invites when opening sidebar
                    if self.connection_status == ConnectionStatus::Connected {
                        if let Ok(result) = self.dialog_lib.list_pending_invites().await {
                            self.pending_invites_list = result.invites;
                            self.pending_invites = self.pending_invites_list.len();
                        }
                    }
                    
                    // Ensure sidebar selection is within bounds
                    let total_items = self.conversations.len() + self.contacts.len() + self.pending_invites_list.len();
                    if self.sidebar_selection >= total_items && total_items > 0 {
                        self.sidebar_selection = 0;
                    }
                }
                return AppResult::Continue;
            }
            KeyCode::Esc => {
                if self.mode != AppMode::Normal {
                    self.mode = AppMode::Normal;
                    self.text_area.delete_line_by_head();
                    self.text_area.delete_line_by_end();
                    self.update_placeholder();
                }
                return AppResult::Continue;
            }
            KeyCode::Enter => {
                // If sidebar is open, select the current item
                if self.show_sidebar {
                    self.sidebar_select().await;
                    return AppResult::Continue;
                }
                
                // If we're in search mode, accept the selected suggestion
                if self.is_searching && self.is_chat_switching && !self.conversation_suggestions.is_empty() {
                    if let Some(conversation_id) = self.accept_suggestion() {
                        // Handle conversation switch with proper message loading
                        let _ = self.switch_to_conversation(conversation_id).await;
                    }
                    return AppResult::Continue;
                }
                
                let input = self.text_area.lines().join("\n");
                if !input.trim().is_empty() {
                    self.process_input(&input).await;
                    self.text_area.delete_line_by_head();
                    self.text_area.delete_line_by_end();
                    self.mode = AppMode::Normal;
                    self.update_placeholder();
                }
                return AppResult::Continue;
            }
            KeyCode::Up => {
                if self.show_sidebar {
                    self.sidebar_up();
                    return AppResult::Continue;
                } else if self.is_searching {
                    self.move_suggestion_up();
                    return AppResult::Continue;
                } else if self.mode == AppMode::CommandInput || self.mode == AppMode::MessageInput {
                    // Navigate command history
                    self.navigate_history_up();
                    return AppResult::Continue;
                } else {
                    self.scroll_up();
                    return AppResult::Continue;
                }
            }
            KeyCode::Down => {
                if self.show_sidebar {
                    self.sidebar_down();
                    return AppResult::Continue;
                } else if self.is_searching {
                    self.move_suggestion_down();
                    return AppResult::Continue;
                } else if self.mode == AppMode::CommandInput || self.mode == AppMode::MessageInput {
                    // Navigate command history
                    self.navigate_history_down();
                    return AppResult::Continue;
                } else {
                    self.scroll_down();
                    return AppResult::Continue;
                }
            }
            KeyCode::PageUp => {
                if !self.is_searching {
                    self.scroll_up();
                }
                return AppResult::Continue;
            }
            KeyCode::PageDown => {
                if !self.is_searching {
                    self.scroll_down();
                }
                return AppResult::Continue;
            }
            KeyCode::Char('/') if self.mode == AppMode::Normal => {
                self.mode = AppMode::CommandInput;
                self.text_area.delete_line_by_head();
                self.text_area.delete_line_by_end();
                self.text_area.insert_char('/');
                self.update_placeholder();
                return AppResult::Continue;
            }
            KeyCode::Char('?') if self.mode == AppMode::Normal => {
                // Quick help shortcut
                self.process_command("/help").await;
                return AppResult::Continue;
            }
            _ => {}
        }

        // Handle text input
        if self.text_area.input(key) {
            // Check if we're switching modes based on input
            let current_text = self.text_area.lines().join("");
            if current_text.starts_with('/') && self.mode != AppMode::CommandInput {
                self.mode = AppMode::CommandInput;
                self.update_placeholder();
            } else if !current_text.starts_with('/') && !current_text.is_empty() && self.mode != AppMode::MessageInput {
                self.mode = AppMode::MessageInput;
                self.update_placeholder();
            } else if current_text.is_empty() && self.mode != AppMode::Normal {
                self.mode = AppMode::Normal;
                self.update_placeholder();
            }
            
            // Check for @ search in message input mode
            if self.mode == AppMode::MessageInput {
                self.detect_at_search(&current_text);
            }
        }

        AppResult::Continue
    }

    fn detect_at_search(&mut self, input: &str) {
        // Find the last @ in the current input
        if let Some(at_pos) = input.rfind('@') {
            // Make sure we can safely get the text after @
            if at_pos + 1 <= input.len() {
                let after_at = &input[at_pos + 1..];
                if !after_at.contains(' ') {
                    self.is_searching = true;
                    self.is_chat_switching = true; // Enable chat switching mode
                    self.search_query = after_at.to_string();
                    self.search_start_pos = at_pos;
                    self.update_conversation_suggestions(); // Use conversation suggestions instead
                    return;
                }
            }
        }
        
        // If no valid @ search found, disable searching
        if self.is_searching {
            self.is_searching = false;
            self.is_chat_switching = false;
            self.conversation_suggestions.clear();
            self.selected_suggestion = 0;
        }
    }


    fn update_conversation_suggestions(&mut self) {
        if !self.is_searching || !self.is_chat_switching {
            return;
        }

        let matcher = SkimMatcherV2::default();
        let mut suggestions = Vec::new();

        for conversation in &self.conversations {
            // Match against conversation name
            let score = if self.search_query.is_empty() {
                1000 // Show all conversations when no query
            } else {
                matcher.fuzzy_match(&conversation.name, &self.search_query).unwrap_or(0)
            };

            if score > 0 {
                suggestions.push(ConversationSuggestion {
                    conversation: conversation.clone(),
                    score,
                    display_text: conversation.name.clone(),
                });
            }
        }

        // Sort by score descending
        suggestions.sort_by(|a, b| b.score.cmp(&a.score));
        
        // Take top 5 suggestions
        suggestions.truncate(5);
        
        self.conversation_suggestions = suggestions;
        self.selected_suggestion = 0;
    }

    fn accept_suggestion(&mut self) -> Option<String> {
        if !self.is_searching || !self.is_chat_switching {
            return None;
        }

        // Handle conversation switching
        if self.conversation_suggestions.is_empty() {
            return None;
        }

        let suggestion = &self.conversation_suggestions[self.selected_suggestion];
        let conversation_id = suggestion.conversation.id.clone();
        let conversation_name = suggestion.conversation.name.clone();
        
        // Update UI state immediately
        self.active_conversation = Some(conversation_id.clone());
        self.add_message(&format!("📍 Switching to: {}", conversation_name));
        
        // Clear the @ from input text
        self.text_area.delete_line_by_head();
        self.text_area.delete_line_by_end();
        
        let conversation_to_switch = Some(conversation_id);
        
        // Clear search state
        self.is_searching = false;
        self.is_chat_switching = false;
        self.conversation_suggestions.clear();
        self.selected_suggestion = 0;
        
        conversation_to_switch
    }

    fn move_suggestion_up(&mut self) {
        let suggestion_count = self.conversation_suggestions.len();
        
        if suggestion_count > 0 && self.selected_suggestion > 0 {
            self.selected_suggestion -= 1;
        }
    }

    fn move_suggestion_down(&mut self) {
        let suggestion_count = self.conversation_suggestions.len();
        
        if suggestion_count > 0 && self.selected_suggestion < suggestion_count - 1 {
            self.selected_suggestion += 1;
        }
    }

    fn update_placeholder(&mut self) {
        match self.mode {
            AppMode::Normal => self.text_area.set_placeholder_text("Type '/' to start a command"),
            AppMode::CommandInput => self.text_area.set_placeholder_text("Enter command"),
            AppMode::MessageInput => {
                if self.is_searching {
                    if self.is_chat_switching {
                        self.text_area.set_placeholder_text("Type @ and chat name to switch conversations");
                    } else {
                        self.text_area.set_placeholder_text("Type @ and contact name for suggestions");
                    }
                } else {
                    self.text_area.set_placeholder_text("Type message and press Enter to send, or @ to switch chats");
                }
            }
        }
    }
    
    async fn handle_selection_key(&mut self, key: KeyEvent) -> AppResult {
        match key.code {
            KeyCode::Esc => {
                self.selection_mode = SelectionMode::None;
                self.add_message("Selection cancelled");
                return AppResult::Continue;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                match &mut self.selection_mode {
                    SelectionMode::InviteSelection { state, invites } => {
                        if !invites.is_empty() {
                            let i = match state.selected() {
                                Some(i) => {
                                    if i == 0 {
                                        invites.len() - 1
                                    } else {
                                        i - 1
                                    }
                                }
                                None => 0,
                            };
                            state.select(Some(i));
                        }
                    }
                    SelectionMode::ConversationSelection { state } => {
                        if !self.conversations.is_empty() {
                            let i = match state.selected() {
                                Some(i) => {
                                    if i == 0 {
                                        self.conversations.len() - 1
                                    } else {
                                        i - 1
                                    }
                                }
                                None => 0,
                            };
                            state.select(Some(i));
                        }
                    }
                    SelectionMode::ContactSelection { state, selections, .. } => {
                        if !selections.is_empty() {
                            let i = match state.selected() {
                                Some(i) => {
                                    if i == 0 {
                                        selections.len() - 1
                                    } else {
                                        i - 1
                                    }
                                }
                                None => 0,
                            };
                            state.select(Some(i));
                        }
                    }
                    SelectionMode::InviteConfirmation { accept, .. } => {
                        *accept = !*accept; // Toggle between Accept and Reject
                    }
                    _ => {}
                }
                return AppResult::Continue;
            }
            KeyCode::Down | KeyCode::Char('j') => {
                match &mut self.selection_mode {
                    SelectionMode::InviteSelection { state, invites } => {
                        if !invites.is_empty() {
                            let i = match state.selected() {
                                Some(i) => {
                                    if i >= invites.len() - 1 {
                                        0
                                    } else {
                                        i + 1
                                    }
                                }
                                None => 0,
                            };
                            state.select(Some(i));
                        }
                    }
                    SelectionMode::ConversationSelection { state } => {
                        if !self.conversations.is_empty() {
                            let i = match state.selected() {
                                Some(i) => {
                                    if i >= self.conversations.len() - 1 {
                                        0
                                    } else {
                                        i + 1
                                    }
                                }
                                None => 0,
                            };
                            state.select(Some(i));
                        }
                    }
                    SelectionMode::ContactSelection { state, selections, .. } => {
                        if !selections.is_empty() {
                            let i = match state.selected() {
                                Some(i) => {
                                    if i >= selections.len() - 1 {
                                        0
                                    } else {
                                        i + 1
                                    }
                                }
                                None => 0,
                            };
                            state.select(Some(i));
                        }
                    }
                    SelectionMode::InviteConfirmation { accept, .. } => {
                        *accept = !*accept; // Toggle between Accept and Reject
                    }
                    _ => {}
                }
                return AppResult::Continue;
            }
            KeyCode::Char(' ') => {
                // Space toggles selection in ContactSelection mode
                if let SelectionMode::ContactSelection { state, selections, .. } = &mut self.selection_mode {
                    if let Some(i) = state.selected() {
                        if i < selections.len() {
                            selections[i] = !selections[i];
                        }
                    }
                }
                return AppResult::Continue;
            }
            KeyCode::Enter => {
                match &self.selection_mode {
                    SelectionMode::InviteSelection { state, invites } => {
                        if let Some(i) = state.selected() {
                            if i < invites.len() {
                                let invite = invites[i].clone();
                                self.selection_mode = SelectionMode::InviteConfirmation {
                                    invite,
                                    accept: true, // Default to Accept
                                };
                            }
                        }
                    }
                    SelectionMode::ConversationSelection { state } => {
                        if let Some(i) = state.selected() {
                            if i < self.conversations.len() {
                                let conv = self.conversations[i].clone();
                                self.selection_mode = SelectionMode::None;
                                
                                let _ = self.switch_to_conversation(conv.id.clone()).await;
                            }
                        }
                    }
                    SelectionMode::ContactSelection { group_name, selections, .. } => {
                        // Collect selected contacts
                        let selected_contacts: Vec<_> = self.contacts.iter()
                            .zip(selections.iter())
                            .filter(|(_, selected)| **selected)
                            .map(|(contact, _)| contact.pubkey)
                            .collect();
                        
                        if selected_contacts.is_empty() {
                            self.add_message("❌ Please select at least one contact");
                            return AppResult::Continue;
                        }
                        
                        let group_name = group_name.clone();
                        self.selection_mode = SelectionMode::None;
                        
                        // Check if this is an invite operation
                        if group_name == "invite" {
                            if let Some(group_id) = self.active_conversation.clone() {
                                self.add_message(&format!("Inviting {} contact(s) to group...", selected_contacts.len()));
                                
                                // Show which participants we're inviting
                                self.add_message_with_type("📋 Inviting:", MessageType::Info);
                                for pubkey in &selected_contacts {
                                    let name = self.contacts.iter()
                                        .find(|c| c.pubkey == *pubkey)
                                        .map(|c| c.name.as_deref().unwrap_or("Unknown"))
                                        .unwrap_or("Unknown");
                                    self.add_message(&format!("    - {} ({}...{})", 
                                        name,
                                        &pubkey.to_hex()[0..8],
                                        &pubkey.to_hex()[pubkey.to_hex().len()-8..]
                                    ));
                                }
                                
                                let group_id_bytes = hex::decode(&group_id).unwrap_or_else(|_| group_id.as_bytes().to_vec());
                                match self.dialog_lib.add_members_to_group(&group_id_bytes, selected_contacts).await {
                                    Ok(()) => {
                                        self.add_message_with_type("✅ Members invited successfully!", MessageType::Success);
                                        self.refresh_data().await;
                                    }
                                    Err(e) => {
                                        self.add_message(&format!("❌ Error inviting members: {}", e));
                                        if e.to_string().contains("key package") {
                                            self.add_message("");
                                            self.add_message("⚠️  This likely means:");
                                            self.add_message("    - Participant is offline or hasn't published key packages");
                                            self.add_message("    - They need to run /keypackage to publish key packages");
                                        } else if e.to_string().contains("Cross-session") {
                                            self.add_message("");
                                            self.add_message("⚠️  Due to current MLS limitations, members can't be added in the TUI.");
                                            self.add_message("    Please use the CLI to add members:");
                                            self.add_message(&format!("    dialog_cli add-member {} <member_pubkey>", hex::encode(&group_id_bytes)));
                                            self.add_message("");
                                            self.add_message("    This is a known issue that will be fixed when persistent");
                                            self.add_message("    MLS storage is implemented.");
                                        }
                                    }
                                }
                            }
                        } else {
                            // Original group creation logic
                            self.add_message(&format!("Creating group '{}' with {} participant(s)...", group_name, selected_contacts.len()));
                            
                            // Show which participants we're inviting (for observability)
                            self.add_message_with_type("📋 Fetching key packages for:", MessageType::Info);
                            for pubkey in &selected_contacts {
                                let name = self.contacts.iter()
                                    .find(|c| c.pubkey == *pubkey)
                                    .map(|c| c.name.as_deref().unwrap_or("Unknown"))
                                    .unwrap_or("Unknown");
                                self.add_message(&format!("    - {} ({}...{})", 
                                    name,
                                    &pubkey.to_hex()[0..8],
                                    &pubkey.to_hex()[pubkey.to_hex().len()-8..]
                                ));
                            }
                            
                            match self.dialog_lib.create_conversation(&group_name, selected_contacts).await {
                                Ok(group_id) => {
                                    self.add_message_with_type(&format!("✅ Group '{}' created successfully!", group_name), MessageType::Success);
                                    self.add_message(&format!("Group ID: {}", group_id));
                                    self.add_message("");
                                    self.add_message("💡 Use /invite to add members to this group");
                                    self.add_message("");
                                    self.refresh_data().await;
                                    
                                    // Auto-switch to the newly created group
                                    let _ = self.switch_to_conversation(group_id).await;
                                }
                                Err(e) => {
                                    self.add_message(&format!("❌ Error creating group: {}", e));
                                    if e.to_string().contains("key package") {
                                        self.add_message("");
                                        self.add_message("⚠️  This likely means:");
                                        self.add_message("    - Participant is offline or hasn't published key packages");
                                        self.add_message("    - They need to run /keypackage to publish key packages");
                                    }
                                }
                            }
                        }
                    }
                    SelectionMode::InviteConfirmation { invite, accept } => {
                        let invite = invite.clone();
                        let accept = *accept;
                        self.selection_mode = SelectionMode::None;
                        
                        if accept {
                            // Accept the invite
                            let group_id = hex::encode(invite.group_id.as_slice());
                            self.add_message(&format!("Accepting invite for group {}...", invite.group_name));
                            match self.dialog_lib.accept_invite(&group_id).await {
                                Ok(()) => {
                                    self.add_message_with_type("✅ Successfully joined group!", MessageType::Success);
                                    self.add_message("The group should now appear in your conversations.");
                                    
                                    // Close sidebar and reset selection to avoid index issues
                                    self.show_sidebar = false;
                                    self.sidebar_selection = 0;
                                    
                                    // Refresh data to get the new conversation
                                    self.refresh_data().await;
                                    
                                    // Auto-switch to the newly joined group  
                                    let _ = self.switch_to_conversation(group_id).await;
                                }
                                Err(e) => {
                                    self.add_message(&format!("❌ Error accepting invite: {}", e));
                                }
                            }
                        } else {
                            // Reject the invite
                            self.add_message_with_type(&format!("❌ Rejected invite for group: {}", invite.group_name), MessageType::Info);
                            // TODO: Implement actual rejection logic when available in dialog_lib
                        }
                    }
                    _ => {}
                }
                return AppResult::Continue;
            }
            _ => {}
        }
        
        AppResult::Continue
    }

    async fn process_input(&mut self, input: &str) {
        // Add to command history (but don't duplicate consecutive commands)
        if !input.trim().is_empty() {
            if self.command_history.is_empty() || self.command_history.last() != Some(&input.to_string()) {
                self.command_history.push(input.to_string());
                // Limit history size to prevent unbounded growth
                if self.command_history.len() > 100 {
                    self.command_history.remove(0);
                }
            }
        }
        // Reset history index when a new command is entered
        self.history_index = None;
        
        if input.starts_with('/') {
            self.process_command(input).await;
        } else {
            self.process_message(input).await;
        }
    }

    async fn process_command(&mut self, command: &str) {
        let parts: Vec<&str> = command.split_whitespace().collect();
        if parts.is_empty() {
            return;
        }

        match parts[0] {
            "/quit" | "/q" => {
                // Could add confirmation here
                // For now, just exit
            }
            "/clear" => {
                self.messages.clear();
                self.scroll_offset = 0;
                self.add_message_with_type("Screen cleared", MessageType::Info);
            }
            "/help" | "/h" => {
                self.add_message("Available commands:");
                self.add_message("");
                self.add_message("/help - Show this help message");
                self.add_message("/quit - Exit the application");
                self.add_message("/clear - Clear all messages from the screen");
                self.add_message("/status - Show current setup and stats");
                self.add_message("/connect - Toggle connection status");
                self.add_message("/pk - Show your public key");
                self.add_message("");
                self.add_message("Contacts & Groups:");
                self.add_message("/add <pubkey> - Add a new contact");
                self.add_message("/contacts - List all contacts");
                self.add_message("/keypackage - Publish your key package (required for receiving invites)");
                self.add_message("/refresh-keys - Publish fresh key packages (replaces old ones)");
                self.add_message("/create <name> - Create a new group");
                self.add_message("/invite [name/pubkey] - Invite contact to current group (interactive if no arg)");
                self.add_message("/invites - Open sidebar to view and accept pending invitations");
                self.add_message("");
                self.add_message("Conversations:");
                self.add_message("/switch - Switch to a conversation (interactive)");
                self.add_message("/info - Show details about the current conversation");
                self.add_message("/fetch - Fetch and display messages in the active conversation");
                self.add_message("");
                self.add_message("Features:");
                self.add_message("  @ search - Type '@' followed by contact name for fuzzy search");
                self.add_message("  Use Up/Down arrows to navigate suggestions, Enter to select");
                self.add_message("");
                self.add_message("Navigation:");
                self.add_message("  PageUp/PageDown - Scroll through messages");
                self.add_message("  Up/Down arrows - Navigate @ search suggestions or command history");
                self.add_message("  Ctrl+B - Toggle sidebar for conversations/contacts");
                self.add_message("  Ctrl+C - Exit");
                self.add_message("  Esc - Clear input");
                self.add_message("");
            }
            "/add" => {
                if parts.len() > 1 {
                    let contact = parts[1];
                    
                    // Check and warn user about profile loading if not connected
                    match self.dialog_lib.get_connection_status().await {
                        Ok(status) => {
                            if status != ConnectionStatus::Connected {
                                self.add_message("⚠️  Not connected to relay - profile loading disabled");
                                self.add_message("Contact names will show as truncated pubkeys");
                                self.add_message("Use /connect to enable profile loading");
                                self.add_message("");
                            }
                        }
                        _ => {}
                    }
                    
                    match self.dialog_lib.add_contact(contact).await {
                        Ok(()) => {
                            self.add_message_with_type(&format!("✅ Contact added: {}", contact), MessageType::Success);
                            if self.connection_status == ConnectionStatus::Connected {
                                self.add_message("Profile loading attempted from relay");
                            }
                            self.refresh_data().await;
                        }
                        Err(e) => {
                            self.add_message(&format!("❌ Error adding contact: {}", e));
                        }
                    }
                } else {
                    self.add_message("Usage: /add <pubkey|nip05>");
                }
            }
            "/new" => {
                self.add_message("Use /create to create a new group conversation");
            }
            "/create" => {
                if parts.len() > 1 {
                    let group_name = parts[1..].join(" ");
                    
                    // Check if we're connected first
                    if self.connection_status != ConnectionStatus::Connected {
                        self.add_message("❌ Cannot create group - not connected to relay");
                        self.add_message("Use /connect to establish a connection first");
                        return;
                    }
                    
                    self.add_message(&format!("Creating group '{}'...", group_name));
                    
                    // Create group without participants initially
                    match self.dialog_lib.create_conversation(&group_name, vec![]).await {
                        Ok(group_id) => {
                            self.add_message_with_type(&format!("✅ Group '{}' created successfully!", group_name), MessageType::Success);
                            self.add_message(&format!("Group ID: {}", group_id));
                            self.add_message("");
                            self.add_message("💡 Use /invite to add members to this group");
                            self.refresh_data().await;
                            
                            // Auto-switch to the newly created group
                            let _ = self.switch_to_conversation(group_id).await;
                        }
                        Err(e) => {
                            self.add_message(&format!("❌ Error creating group: {}", e));
                        }
                    }
                } else {
                    self.add_message("Usage: /create <group_name>");
                    self.add_message("Example: /create Coffee Chat");
                }
            }
            "/invite" => {
                if let Some(group_id) = self.active_conversation.clone() {
                    if parts.len() > 1 {
                        let invite_target = parts[1..].join(" ");
                        
                        // Check if we're connected first
                        if self.connection_status != ConnectionStatus::Connected {
                            self.add_message("❌ Cannot invite - not connected to relay");
                            self.add_message("Use /connect to establish a connection first");
                            return;
                        }
                        
                        // Try to parse as pubkey first
                        if let Ok(pubkey) = PublicKey::from_str(&invite_target) {
                            self.add_message(&format!("Inviting {} to group...", pubkey.to_bech32().unwrap_or_else(|_| invite_target.clone())));
                            
                            let group_id_bytes = hex::decode(&group_id).unwrap_or_else(|_| group_id.as_bytes().to_vec());
                            match self.dialog_lib.add_members_to_group(&group_id_bytes, vec![pubkey]).await {
                                Ok(()) => {
                                    self.add_message_with_type("✅ Member invited successfully!", MessageType::Success);
                                    self.refresh_data().await;
                                }
                                Err(e) => {
                                    self.add_message(&format!("❌ Error inviting member: {}", e));
                                    if e.to_string().contains("Cross-session") {
                                        self.add_message("");
                                        self.add_message("⚠️  Due to current MLS limitations, members can't be added in the TUI.");
                                        self.add_message("    Please use the CLI to add members:");
                                        self.add_message(&format!("    dialog_cli add-member {} {}", hex::encode(&group_id_bytes), pubkey.to_hex()));
                                        self.add_message("");
                                        self.add_message("    This is a known issue that will be fixed when persistent");
                                        self.add_message("    MLS storage is implemented.");
                                    }
                                }
                            }
                        } else {
                            // Try to find contact by name
                            let matching_contact = self.contacts.iter()
                                .find(|c| c.name.as_ref().map(|n| n.to_lowercase() == invite_target.to_lowercase()).unwrap_or(false))
                                .cloned();
                            
                            if let Some(contact) = matching_contact {
                                let pubkey = contact.pubkey;
                                let name = contact.name.clone().unwrap_or_else(|| "Unknown".to_string());
                                self.add_message(&format!("Inviting {} to group...", name));
                                
                                let group_id_bytes = hex::decode(&group_id).unwrap_or_else(|_| group_id.as_bytes().to_vec());
                            match self.dialog_lib.add_members_to_group(&group_id_bytes, vec![pubkey]).await {
                                    Ok(()) => {
                                        self.add_message_with_type(&format!("✅ {} invited successfully!", name), MessageType::Success);
                                        self.refresh_data().await;
                                    }
                                    Err(e) => {
                                        self.add_message(&format!("❌ Error inviting {}: {}", name, e));
                                        if e.to_string().contains("Cross-session") {
                                            self.add_message("");
                                            self.add_message("⚠️  Due to current MLS limitations, members can't be added in the TUI.");
                                            self.add_message("    Please use the CLI to add members:");
                                            self.add_message(&format!("    dialog_cli add-member {} {}", hex::encode(&group_id_bytes), pubkey.to_hex()));
                                            self.add_message("");
                                            self.add_message("    This is a known issue that will be fixed when persistent");
                                            self.add_message("    MLS storage is implemented.");
                                        }
                                    }
                                }
                            } else {
                                self.add_message(&format!("❌ No contact found with name '{}' and invalid public key", invite_target));
                                self.add_message("Use /contacts to see available contacts");
                            }
                        }
                    } else {
                        // Enter contact selection mode for invite
                        if self.contacts.is_empty() {
                            self.add_message("❌ No contacts available. Add contacts first using /add <pubkey>");
                            return;
                        }
                        
                        let selections = vec![false; self.contacts.len()];
                        let mut state = ListState::default();
                        state.select(Some(0));
                        self.selection_mode = SelectionMode::ContactSelection {
                            group_name: "invite".to_string(), // Using group_name field to indicate invite mode
                            selections,
                            state,
                        };
                        self.add_message("Select contacts to invite. Use arrow keys to navigate, Space to toggle, Enter to invite, Esc to cancel.");
                    }
                } else {
                    self.add_message("❌ No active conversation. Switch to a group first using /switch");
                }
            }
            "/contacts" => {
                self.refresh_data().await;
                if self.contacts.is_empty() {
                    self.add_message("You have no contacts");
                } else {
                    self.add_message(&format!("You have {} contacts:", self.contacts.len()));
                    self.add_message("");
                    
                    // Clone contacts to avoid borrowing issues
                    let contacts = self.contacts.clone();
                    for (i, contact) in contacts.iter().enumerate() {
                        let status = "unknown"; // Online status not tracked in new version
                        let pubkey_display = contact.pubkey.to_bech32().unwrap_or_else(|_| contact.pubkey.to_hex()[..16].to_string());
                        let name = contact.name.as_deref().unwrap_or("Unknown");
                        self.add_message(&format!("  {}: {} ({}) - {}", i + 1, name, status, pubkey_display));
                    }
                    self.add_message("");
                }
            }
            "/invites" => {
                // Check if we're connected first
                if self.connection_status != ConnectionStatus::Connected {
                    self.add_message_with_type("❌ Cannot fetch invites - not connected to relay", MessageType::Error);
                    self.add_message("Use /connect to establish a connection first");
                    return;
                }
                
                self.add_message_with_type("Fetching pending invites...", MessageType::Info);
                match self.dialog_lib.list_pending_invites().await {
                    Ok(result) => {
                        // First show any processing errors
                        // Processing errors are not tracked in the new version
                        
                        // Update the invites list
                        self.pending_invites_list = result.invites;
                        self.pending_invites = self.pending_invites_list.len();
                        
                        if self.pending_invites_list.is_empty() {
                            self.add_message("No pending invites found.");
                        } else {
                            // Open sidebar and select first invite
                            self.show_sidebar = true;
                            // Set selection to the first invite (after conversations and contacts)
                            self.sidebar_selection = self.conversations.len() + self.contacts.len();
                            self.add_message_with_type(&format!("You have {} pending invites. Sidebar opened - use ↑↓ to navigate, Enter to accept.", self.pending_invites), MessageType::Info);
                        }
                    }
                    Err(e) => {
                        self.add_message_with_type(&format!("❌ Error fetching invites: {}", e), MessageType::Error);
                    }
                }
            }
            "/keypackage" => {
                // Check if we're connected first
                if self.connection_status != ConnectionStatus::Connected {
                    self.add_message("❌ Cannot publish key package - not connected to relay");
                    self.add_message("Use /connect to establish a connection first");
                    return;
                }
                
                self.add_message("Publishing key packages to relay...");
                match self.dialog_lib.publish_key_packages(10).await {
                    Ok(event_ids) => {
                        self.add_message_with_type(&format!("✅ Published {} key packages successfully!", event_ids.len()), MessageType::Success);
                        
                        // Show event IDs for observability
                        self.add_message("📋 Key package event IDs:");
                        for (i, event_id) in event_ids.iter().enumerate() {
                            self.add_message(&format!("    {}: {}...{}", 
                                i + 1, 
                                &event_id[0..8], 
                                &event_id[event_id.len()-8..]
                            ));
                        }
                        
                        self.add_message("");
                        self.add_message("Other users can now invite you to groups using these packages.");
                    }
                    Err(e) => {
                        self.add_message(&format!("❌ Error publishing key packages: {}", e));
                    }
                }
            }
            "/refresh-keys" => {
                // Check if we're connected first
                if self.connection_status != ConnectionStatus::Connected {
                    self.add_message("❌ Cannot refresh key packages - not connected to relay");
                    self.add_message("Use /connect to establish a connection first");
                    return;
                }
                
                self.add_message("Refreshing key packages...");
                self.add_message("⚠️  Note: This will publish new key packages. Old packages will remain valid.");
                
                // For now, we'll use the same publish_key_packages method
                // In the future, this could delete old packages first
                match self.dialog_lib.publish_key_packages(10).await {
                    Ok(event_ids) => {
                        self.add_message_with_type(&format!("✅ Published {} fresh key packages!", event_ids.len()), MessageType::Success);
                        
                        // Show event IDs for observability
                        self.add_message("📋 Fresh key package event IDs:");
                        for (i, event_id) in event_ids.iter().enumerate() {
                            self.add_message(&format!("    {}: {}...{}", 
                                i + 1, 
                                &event_id[0..8], 
                                &event_id[event_id.len()-8..]
                            ));
                        }
                        
                        self.add_message("");
                        self.add_message("💡 Tip: Groups created with old key packages may still fail.");
                        self.add_message("    Consider asking contacts to use your latest packages.");
                    }
                    Err(e) => {
                        self.add_message(&format!("❌ Error refreshing key packages: {}", e));
                    }
                }
            }
            "/pk" => {
                match self.dialog_lib.get_own_pubkey().await {
                    Ok(pubkey) => {
                        self.add_message("Your public key:");
                        self.add_message("");
                        match pubkey.to_bech32() {
                            Ok(bech32) => self.add_message(&format!("  Bech32: {}", bech32)),
                            Err(_) => self.add_message("  Bech32: (encoding error)"),
                        }
                        self.add_message(&format!("  Hex: {}", pubkey.to_hex()));
                        self.add_message("");
                    }
                    Err(e) => {
                        self.add_message(&format!("Error getting public key: {}", e));
                    }
                }
            }
            "/status" => {
                self.refresh_data().await;
                self.add_message("Current setup:");
                self.add_message("");
                
                // Add storage mode info
                self.add_message("🔐 PERSISTENT MODE ACTIVE");
                self.add_message("  Storage: LMDB (Persistent storage)");
                self.add_message("  Groups and keys persist across restarts");
                self.add_message("");
                
                self.add_message(&format!("  Working directory: {}", std::env::current_dir().map(|p| p.display().to_string()).unwrap_or_else(|_| "unknown".to_string())));
                
                // Add relay URL
                match self.dialog_lib.get_relay_url().await {
                    Ok(relay_url) => self.add_message(&format!("  Relay URL: {}", relay_url)),
                    Err(_) => self.add_message("  Relay URL: (error)"),
                }
                
                self.add_message(&format!("  Connection status: {:?}", self.connection_status));
                self.add_message(&format!("  Active conversation: {}", self.active_conversation.as_ref().unwrap_or(&"None".to_string())));
                
                // Show active conversation group ID if available
                if let Some(ref active_id) = self.active_conversation {
                    if let Some(conv) = self.conversations.iter().find(|c| c.id == *active_id) {
                        // Group ID is stored as hex in conv.id
                        self.add_message(&format!("  Active group ID: {}", &conv.id));
                    }
                }
                
                self.add_message(&format!("  Contacts: {}", self.contacts.len()));
                self.add_message(&format!("  Conversations: {}", self.conversations.len()));
                self.add_message(&format!("  Pending invites: {}", self.pending_invites));
                self.add_message(&format!("  Total messages: {}", self.messages.len()));
                
                // Add pubkey information
                match self.dialog_lib.get_own_pubkey().await {
                    Ok(pubkey) => {
                        match pubkey.to_bech32() {
                            Ok(bech32) => self.add_message(&format!("  Public key: {}", bech32)),
                            Err(_) => self.add_message(&format!("  Public key: {}", pubkey.to_hex()[..16].to_string())),
                        }
                    }
                    Err(_) => {
                        self.add_message("  Public key: (error)");
                    }
                }
                
                self.add_message("");
            }
            "/connect" => {
                match self.dialog_lib.toggle_connection().await {
                    Ok(status) => {
                        self.connection_status = status;
                        self.add_message(&format!("Connection status changed to: {:?}", self.connection_status));
                        
                        // If we just connected, start the subscription for real-time messages
                        if status == ConnectionStatus::Connected {
                            // Create new channel for UI updates
                            let (ui_update_tx, ui_update_rx) = mpsc::channel(100);
                            self.ui_update_rx = Some(ui_update_rx);
                            
                            // Start subscription
                            if let Err(e) = self.dialog_lib.subscribe_to_groups(ui_update_tx).await {
                                self.add_message(&format!("⚠️  Failed to start real-time message subscription: {}", e));
                            } else {
                                self.add_message_with_type("✅ Real-time message updates enabled", MessageType::Success);
                            }
                        }
                    }
                    Err(e) => {
                        self.add_message(&format!("Connection failed: {}", e));
                        // Update to show current status
                        if let Ok(status) = self.dialog_lib.get_connection_status().await {
                            self.connection_status = status;
                        }
                    }
                }
            }
            "/switch" => {
                if self.conversations.is_empty() {
                    self.add_message("No conversations available. Create or join a group first.");
                } else {
                    // Open sidebar instead of modal
                    self.show_sidebar = true;
                    self.sidebar_selection = 0; // Start at first conversation
                    self.add_message_with_type("Sidebar opened - use ↑↓ to navigate, Enter to switch to a conversation.", MessageType::Info);
                }
            }
            "/dangerously_publish_profile" => {
                if parts.len() > 1 {
                    let name = parts[1..].join(" "); // Join all parts after the command as the name
                    
                    // Check if we're connected first
                    if self.connection_status != ConnectionStatus::Connected {
                        self.add_message("❌ Cannot publish profile - not connected to relay");
                        self.add_message("Use /connect to establish a connection first");
                        return;
                    }
                    
                    self.add_message_with_type("⚠️  WARNING: This will publish your profile to the relay, making it publicly visible!", MessageType::Warning);
                    self.add_message(&format!("Publishing profile with name: '{}'", name));
                    
                    match self.dialog_lib.publish_simple_profile(&name).await {
                        Ok(()) => {
                            self.add_message_with_type("✅ Profile published successfully!", MessageType::Success);
                            self.add_message("Your name is now visible to other users when they add you as a contact.");
                        }
                        Err(e) => {
                            self.add_message(&format!("❌ Error publishing profile: {}", e));
                            self.add_message("This could be due to:");
                            self.add_message("  - Relay connection issues");
                            self.add_message("  - Network problems");
                            self.add_message("  - Relay not accepting events");
                        }
                    }
                } else {
                    self.add_message("Usage: /dangerously_publish_profile <your_name>");
                    self.add_message("Example: /dangerously_publish_profile Alice");
                    self.add_message_with_type("⚠️  WARNING: This makes your name publicly visible on the relay!", MessageType::Warning);
                }
            }
            "/info" => {
                if let Some(ref active_id) = self.active_conversation {
                    if let Some(conv) = self.conversations.iter().find(|c| c.id == *active_id).cloned() {
                        self.add_message_with_type("═══ Group Information ═══", MessageType::Info);
                        self.add_message(&format!("Name: {}", conv.name));
                        self.add_message(&format!("Group ID: {}", conv.id)); // Show full Nostr group ID
                        self.add_message(&format!("Type: Group Chat")); // All conversations are group chats in MLS
                        self.add_message(&format!("Participants: {} members", conv.participants.len()));
                        
                        // Show participant names if we have them in contacts
                        if !conv.participants.is_empty() {
                            self.add_message("");
                            self.add_message("Members:");
                            for participant in &conv.participants {
                                if let Some(contact) = self.contacts.iter().find(|c| &c.pubkey == participant) {
                                    let name = contact.name.as_deref().unwrap_or("Unknown");
                                self.add_message(&format!("  • {} ({}...)", name, &participant.to_hex()[0..8]));
                                } else {
                                    self.add_message(&format!("  • {}...", &participant.to_hex()[0..8]));
                                }
                            }
                        }
                        
                        if let Some(ref last_msg) = conv.last_message {
                            self.add_message("");
                            self.add_message(&format!("Last message preview: {}", 
                                if last_msg.len() > 50 { 
                                    format!("{}...", &last_msg[0..50]) 
                                } else { 
                                    last_msg.clone() 
                                }
                            ));
                        }
                        self.add_message("═══════════════════════");
                    } else {
                        self.add_message_with_type("Error: Active conversation not found in list", MessageType::Error);
                    }
                } else {
                    self.add_message_with_type("No active conversation. Use /switch to select one.", MessageType::Warning);
                }
            }
            "/fetch" => {
                self.add_message("Fetching new messages...");
                if let Err(e) = self.fetch_new_messages_for_active_conversation().await {
                    self.add_message_with_type(&format!("❌ {}", e), MessageType::Error);
                } else {
                    self.add_message("✅ Fetch complete");
                }
            }
            _ => {
                self.add_message(&format!("Unknown command: {}", parts[0]));
            }
        }
    }

    async fn process_message(&mut self, message: &str) {
        if let Some(ref active_id) = self.active_conversation {
            if let Some(conv) = self.conversations.iter().find(|c| c.id == *active_id).cloned() {
                // Show user message immediately with timestamp
                self.add_message(&format!("{} You: {}", format_timestamp(), message));
                
                // Send the message via the dialog library
                if let Ok(group_id_bytes) = hex::decode(&conv.id) {
                    // Handle both MLS group ID (16 bytes) and Nostr group ID (32 bytes)
                    let mls_group_id = if group_id_bytes.len() == 32 {
                        // This is a Nostr group ID, need to find the corresponding MLS group
                        match self.mls_service.load_group_by_nostr_id(&group_id_bytes).await {
                            Ok(Some(group_state)) => group_state.group_id,
                            Ok(None) => {
                                self.add_message(&format!("Error sending message: Group not found by Nostr ID"));
                                return;
                            },
                            Err(e) => {
                                self.add_message(&format!("Error sending message: {}", e));
                                return;
                            }
                        }
                    } else {
                        // This is an MLS group ID
                        group_id_bytes
                    };
                    
                    match self.dialog_lib.send_message(&mls_group_id, message).await {
                        Ok(()) => {
                            // Message sent successfully - no need to display confirmation
                        }
                        Err(e) => {
                            self.add_message(&format!("Error sending message: {}", e));
                        }
                    }
                } else {
                    self.add_message_with_type("Error: Invalid conversation ID format", MessageType::Error);
                }
            } else {
                self.add_message_with_type("Error: Active conversation not found.", MessageType::Error);
            }
        } else {
            self.add_message("No active conversation. Use /switch to see available conversations or /create to start one.");
        }
    }

    pub fn add_message(&mut self, message: &str) {
        self.add_message_with_type(message, MessageType::Normal);
    }
    
    /// Switch to a conversation with proper message handling
    pub async fn switch_to_conversation(&mut self, conversation_id: String) -> Result<(), String> {
        // Don't switch if already active
        if self.active_conversation.as_ref() == Some(&conversation_id) {
            return Ok(());
        }
        
        // Update dialog_lib state
        if let Err(e) = self.dialog_lib.switch_conversation(&conversation_id).await {
            return Err(format!("Failed to switch conversation: {}", e));
        }
        
        self.active_conversation = Some(conversation_id.clone());
        
        // Find conversation name for display
        let conv_name = self.conversations.iter()
            .find(|c| c.id == conversation_id)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| conversation_id.clone());
        
        // Add system message about switching
        self.add_message_with_type(&format!("📍 Switched to: {}", conv_name), MessageType::Info);
        
        // Load initial message history for this conversation
        match self.load_conversation_messages(&conversation_id).await {
            Ok(messages) => {
                // Store messages for this conversation
                self.conversation_messages.insert(conversation_id.clone(), messages.clone());
                
                // Display messages
                if messages.is_empty() {
                    self.add_message("No messages in this conversation yet.");
                } else {
                    self.add_message(&format!("Loaded {} messages:", messages.len()));
                    self.display_conversation_messages(&conversation_id);
                }
            }
            Err(e) => {
                self.add_message_with_type(&format!("❌ Failed to load messages: {}", e), MessageType::Error);
            }
        }
        
        Ok(())
    }
    
    /// Load messages for a specific conversation  
    async fn load_conversation_messages(&mut self, conversation_id: &str) -> Result<Vec<Message>, String> {
        if let Ok(group_id_bytes) = hex::decode(conversation_id) {
            // Handle both MLS group ID (16 bytes) and Nostr group ID (32 bytes)
            let mls_group_id = if group_id_bytes.len() == 32 {
                // This is a Nostr group ID, need to find the corresponding MLS group
                match self.mls_service.load_group_by_nostr_id(&group_id_bytes).await {
                    Ok(Some(group_state)) => group_state.group_id,
                    Ok(None) => {
                        return Err("Group not found by Nostr ID".to_string());
                    },
                    Err(e) => {
                        return Err(format!("MLS operation failed: {}", e));
                    }
                }
            } else {
                // This is an MLS group ID
                group_id_bytes
            };
            
            match self.dialog_lib.fetch_all_messages(&mls_group_id).await {
                Ok(result) => Ok(result.messages),
                Err(e) => Err(format!("Failed to fetch messages: {}", e))
            }
        } else {
            Err("Invalid conversation ID format".to_string())
        }
    }
    
    /// Display messages for the active conversation
    fn display_conversation_messages(&mut self, conversation_id: &str) {
        if let Some(messages) = self.conversation_messages.get(conversation_id).cloned() {
            for message in messages {
                let sender_name = if let Some(contact) = self.contacts.iter().find(|c| c.pubkey == message.sender) {
                    contact.name.clone().unwrap_or_else(|| format!("{}...", &message.sender.to_hex()[0..8]))
                } else {
                    format!("{}...", &message.sender.to_hex()[0..8])
                };
                
                // Format timestamp
                let timestamp = chrono::DateTime::from_timestamp(message.timestamp, 0)
                    .map(|dt| dt.with_timezone(&chrono::Local).format("[%H:%M]").to_string())
                    .unwrap_or_else(|| "[??:??]".to_string());
                    
                self.add_message(&format!("{} {}: {}", timestamp, sender_name, message.content));
            }
        }
    }
    
    /// Fetch only new messages for the active conversation (incremental update)
    async fn fetch_new_messages_for_active_conversation(&mut self) -> Result<(), String> {
        if let Some(active_id) = self.active_conversation.clone() {
            // Get the latest timestamp from existing messages
            let latest_timestamp = self.conversation_messages.get(&active_id)
                .and_then(|messages| messages.iter().map(|m| m.timestamp).max())
                .unwrap_or(0);
            
            // Fetch all messages (the fetch_all_messages method includes deduplication)
            match self.load_conversation_messages(&active_id).await {
                Ok(all_messages) => {
                    // Filter to only new messages (after our latest timestamp)
                    let new_messages: Vec<Message> = all_messages
                        .into_iter()
                        .filter(|msg| msg.timestamp > latest_timestamp)
                        .collect();
                    
                    if !new_messages.is_empty() {
                        // Add new messages to our stored collection
                        let stored_messages = self.conversation_messages
                            .entry(active_id.clone())
                            .or_insert_with(Vec::new);
                        stored_messages.extend(new_messages.clone());
                        
                        // Sort by timestamp to maintain chronological order
                        stored_messages.sort_by_key(|msg| msg.timestamp);
                        
                        // Display only the new messages
                        for message in new_messages {
                            let sender_name = if let Some(contact) = self.contacts.iter().find(|c| c.pubkey == message.sender) {
                                contact.name.clone().unwrap_or_else(|| format!("{}...", &message.sender.to_hex()[0..8]))
                            } else {
                                format!("{}...", &message.sender.to_hex()[0..8])
                            };
                            
                            // Format timestamp
                            let timestamp = chrono::DateTime::from_timestamp(message.timestamp, 0)
                                .map(|dt| dt.with_timezone(&chrono::Local).format("[%H:%M]").to_string())
                                .unwrap_or_else(|| "[??:??]".to_string());
                                
                            self.add_message(&format!("{} {}: {}", timestamp, sender_name, message.content));
                        }
                    }
                }
                Err(e) => {
                    return Err(e);
                }
            }
        }
        Ok(())
    }
    
    pub fn add_message_with_type(&mut self, message: &str, message_type: MessageType) {
        // Wrap long messages to fit in terminal (leaving some margin for UI elements)
        let max_width = 120; // Conservative width that should work on most terminals
        
        if message.len() <= max_width {
            self.messages.push(StatusMessage {
                content: message.to_string(),
                message_type,
            });
        } else {
            // Split long messages into multiple lines
            let words: Vec<&str> = message.split_whitespace().collect();
            let mut current_line = String::new();
            let mut lines = Vec::new();
            
            for word in words {
                if current_line.is_empty() {
                    current_line = word.to_string();
                } else if current_line.len() + 1 + word.len() <= max_width {
                    current_line.push(' ');
                    current_line.push_str(word);
                } else {
                    lines.push(current_line);
                    current_line = word.to_string();
                }
            }
            
            if !current_line.is_empty() {
                lines.push(current_line);
            }
            
            // Add continuation marker for wrapped lines
            for (i, line) in lines.into_iter().enumerate() {
                if i == 0 {
                    self.messages.push(StatusMessage {
                        content: line,
                        message_type: message_type.clone(),
                    });
                } else {
                    self.messages.push(StatusMessage {
                        content: format!("  {}", line), // Indent continuation lines
                        message_type: message_type.clone(),
                    });
                }
            }
        }
        
        // Auto-scroll to bottom when new message is added
        if self.messages.len() > 0 {
            self.scroll_offset = self.messages.len().saturating_sub(1);
        }
    }


    pub fn scroll_up(&mut self) {
        if self.scroll_offset > 0 {
            self.scroll_offset -= 1;
        }
    }

    pub fn scroll_down(&mut self) {
        if self.scroll_offset < self.messages.len().saturating_sub(1) {
            self.scroll_offset += 1;
        }
    }
    
    pub fn navigate_history_up(&mut self) {
        if self.command_history.is_empty() {
            return;
        }
        
        match self.history_index {
            None => {
                // Start from the most recent command
                self.history_index = Some(self.command_history.len() - 1);
                self.text_area.delete_line_by_head();
                self.text_area.delete_line_by_end();
                self.text_area.insert_str(&self.command_history[self.command_history.len() - 1]);
            }
            Some(idx) if idx > 0 => {
                // Go to older command
                self.history_index = Some(idx - 1);
                self.text_area.delete_line_by_head();
                self.text_area.delete_line_by_end();
                self.text_area.insert_str(&self.command_history[idx - 1]);
            }
            _ => {
                // Already at oldest command, do nothing
            }
        }
    }
    
    pub fn navigate_history_down(&mut self) {
        match self.history_index {
            Some(idx) if idx < self.command_history.len() - 1 => {
                // Go to newer command
                self.history_index = Some(idx + 1);
                self.text_area.delete_line_by_head();
                self.text_area.delete_line_by_end();
                self.text_area.insert_str(&self.command_history[idx + 1]);
            }
            Some(idx) if idx == self.command_history.len() - 1 => {
                // At the newest command, clear to show current input
                self.history_index = None;
                self.text_area.delete_line_by_head();
                self.text_area.delete_line_by_end();
            }
            _ => {
                // No history navigation active, do nothing
            }
        }
    }
    
    
    pub fn sidebar_up(&mut self) {
        let total_items = self.conversations.len() + self.contacts.len() + self.pending_invites_list.len();
        if total_items > 0 && self.sidebar_selection > 0 {
            self.sidebar_selection -= 1;
        }
    }
    
    pub fn sidebar_down(&mut self) {
        let total_items = self.conversations.len() + self.contacts.len() + self.pending_invites_list.len();
        if total_items > 0 && self.sidebar_selection < total_items - 1 {
            self.sidebar_selection += 1;
        }
    }
    
    pub async fn sidebar_select(&mut self) {
        let conv_count = self.conversations.len();
        let contact_count = self.contacts.len();
        
        if self.sidebar_selection < conv_count {
            // Selected a conversation
            if let Some(conv) = self.conversations.get(self.sidebar_selection) {
                self.show_sidebar = false;
                let _ = self.switch_to_conversation(conv.id.clone()).await;
            }
        } else if self.sidebar_selection < conv_count + contact_count {
            // Selected a contact - could implement DM functionality later
            let contact_idx = self.sidebar_selection - conv_count;
            if let Some(contact) = self.contacts.get(contact_idx) {
                let name = contact.name.as_deref().unwrap_or("Unknown");
                self.add_message_with_type(&format!("Direct messages with {} not yet implemented", name), MessageType::Warning);
            }
        } else {
            // Selected an invite - show confirmation modal
            let invite_idx = self.sidebar_selection - conv_count - contact_count;
            if let Some(invite) = self.pending_invites_list.get(invite_idx).cloned() {
                self.show_sidebar = false;
                self.selection_mode = SelectionMode::InviteConfirmation {
                    invite,
                    accept: true, // Default to Accept
                };
            }
        }
    }


    pub async fn check_ui_updates(&mut self) -> bool {
        let mut had_updates = false;
        let mut updates = Vec::new();
        
        if let Some(ref mut rx) = self.ui_update_rx {
            while let Ok(update) = rx.try_recv() {
                updates.push(update);
                had_updates = true;
            }
        }
        
        // Process updates after we're done with the receiver
        for update in updates {
            match update {
                UiUpdate::NewMessage { group_id, message } => {
                    // Check if this message is for the active conversation
                    if let Some(ref active_id) = self.active_conversation {
                        if let Some(conv) = self.conversations.iter().find(|c| c.id == *active_id) {
                            // Group ID is stored as hex in conv.id
                            let conv_group_id = hex::decode(&conv.id).ok();
                            if let Some(ref conv_group_id) = conv_group_id {
                                if conv_group_id == &group_id {
                                    // Get sender name
                                    let own_pubkey = self.dialog_lib.get_own_pubkey().await.ok();
                                    let sender_name = if own_pubkey.as_ref() == Some(&message.sender) {
                                        "You".to_string()
                                    } else if let Some(contact) = self.contacts.iter().find(|c| c.pubkey == message.sender) {
                                        contact.name.clone().unwrap_or_else(|| "Unknown".to_string())
                                    } else {
                                        format!("{}...", &message.sender.to_hex()[0..8])
                                    };
                                    
                                    // Add the message to the display with timestamp
                                    self.add_message(&format!("{} {}: {}", format_timestamp(), sender_name, message.content));
                                }
                            }
                        }
                    }
                }
                UiUpdate::NewInvite(_invite) => {
                    // Update pending invite count
                    if let Ok(count) = self.dialog_lib.get_pending_invites_count().await {
                        self.pending_invites = count;
                        self.add_message("📨 New group invitation received! Use /invites to view.");
                    }
                }
                UiUpdate::ConnectionStatus(status) => {
                    self.connection_status = status;
                }
                UiUpdate::GroupStateChange { .. } => {
                    // Could refresh conversations here if needed
                }
                UiUpdate::GroupHasNewMessages { group_id } => {
                    // Check if this is for the active conversation
                    if let Some(ref active_id) = self.active_conversation {
                        if let Some(conv) = self.conversations.iter().find(|c| c.id == *active_id) {
                            // Group ID is stored as hex in conv.id
                            let conv_group_id = hex::decode(&conv.id).ok();
                            if let Some(ref conv_group_id) = conv_group_id {
                                if conv_group_id == &group_id {
                                    // Fetch new messages incrementally
                                    if let Err(e) = self.fetch_new_messages_for_active_conversation().await {
                                        self.add_message_with_type(&format!("❌ Error fetching new messages: {}", e), MessageType::Error);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        
        had_updates
    }


    pub fn handle_paste(&mut self, text: &str) {
        // Insert the pasted text all at once without character-by-character animation
        self.text_area.insert_str(text);
        
        // Check if we need to update the mode based on the new text
        let current_text = self.text_area.lines().join("");
        if current_text.starts_with('/') && self.mode != AppMode::CommandInput {
            self.mode = AppMode::CommandInput;
            self.update_placeholder();
        } else if !current_text.starts_with('/') && !current_text.is_empty() && self.mode != AppMode::MessageInput {
            self.mode = AppMode::MessageInput;
            self.update_placeholder();
        }
        
        // Check for @ search in message input mode
        if self.mode == AppMode::MessageInput {
            self.detect_at_search(&current_text);
        }
    }

    pub fn get_status_text(&self) -> String {
        let input_context = if self.show_sidebar {
            "Sidebar • ↑↓ Navigate • Enter: Select • Ctrl+B: Close"
        } else {
            match (&self.mode, &self.selection_mode) {
                (_, SelectionMode::InviteSelection { .. }) => "↑↓ Navigate • Enter: Accept • Esc: Cancel",
                (_, SelectionMode::ConversationSelection { .. }) => "↑↓ Navigate • Enter: Switch • Esc: Cancel",
                (_, SelectionMode::ContactSelection { .. }) => "↑↓ Navigate • Space: Toggle • Enter: Create • Esc: Cancel",
                (AppMode::Normal, _) => "Press / for commands, ? for help",
                (AppMode::CommandInput, _) => "Command mode • ↑↓ History • Enter: Execute • Esc: Cancel",
                (AppMode::MessageInput, _) => {
                    if self.is_searching {
                        "@ search • ↑↓ Navigate • Enter: Select • Esc: Cancel"
                    } else {
                        "Message mode • Enter: Send • Esc: Cancel"
                    }
                },
            }
        };

        let conversation_info = match &self.active_conversation {
            Some(active_id) => {
                if let Some(conv) = self.conversations.iter().find(|c| c.id == *active_id) {
                    // All conversations are group chats in MLS
                    if true {
                        format!("Group: {}", conv.name)
                    } else {
                        format!("Talking to {}", conv.name)
                    }
                } else {
                    "Unknown conversation".to_string()
                }
            }
            None => "No active conversation".to_string(),
        };

        let contact_info = format!("{} contacts", self.contact_count);

        let pending_info = if self.pending_invites > 0 {
            format!("{} pending invites", self.pending_invites)
        } else {
            String::new()
        };

        let connection_info = match self.connection_status {
            ConnectionStatus::Connected => "Connected",
            ConnectionStatus::Connecting => "Connecting...",
            ConnectionStatus::Disconnected => "Disconnected",
        };

        let parts: Vec<&str> = vec![
            input_context,
            &conversation_info,
            &contact_info,
            &pending_info,
            connection_info,
        ].into_iter().filter(|s| !s.is_empty()).collect();

        parts.join(" • ")
    }


    // Public getters for the UI

    pub fn get_conversation_suggestions(&self) -> &[ConversationSuggestion] {
        &self.conversation_suggestions
    }

    pub fn is_chat_switching(&self) -> bool {
        self.is_chat_switching
    }

    pub fn get_selected_suggestion(&self) -> usize {
        self.selected_suggestion
    }

    pub fn is_in_search_mode(&self) -> bool {
        self.is_searching
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_at_search_detection() {
        let dialog_lib = DialogLib::new().await.expect("Failed to create DialogLib");
        let mut app = App::new_with_service(dialog_lib).await.expect("Failed to create App");
        app.refresh_data().await;

        // Test @ search detection
        app.detect_at_search("Hello @ali");
        assert!(app.is_searching);
        assert_eq!(app.search_query, "ali");

        // Test no @ should not trigger search
        app.detect_at_search("Hello world");
        assert!(!app.is_searching);

        // Test @ with space should not trigger search
        app.detect_at_search("Hello @ alice");
        assert!(!app.is_searching);

        // Test multiple @ should use the last one
        app.detect_at_search("@bob says hi to @ali");
        assert!(app.is_searching);
        assert_eq!(app.search_query, "ali");
    }



    #[tokio::test]
    async fn test_edge_cases_no_panic() {
        let dialog_lib = DialogLib::new().await.expect("Failed to create DialogLib");
        let mut app = App::new_with_service(dialog_lib).await.expect("Failed to create App");
        app.refresh_data().await;

        // Test @ at end of string
        app.detect_at_search("@");
        // Should not panic

        // Test empty string
        app.detect_at_search("");
        // Should not panic

        // Test single character
        app.detect_at_search("a");
        // Should not panic

        // Test @ with immediate space
        app.detect_at_search("@ ");
        assert!(!app.is_searching);

        // Test successful search then accept suggestion
        app.detect_at_search("@al");
        if !app.conversation_suggestions.is_empty() {
            let _ = app.accept_suggestion();
            // Should not panic
        }
    }
}