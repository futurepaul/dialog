use std::sync::Mutex;

/// Debug output handler trait for flexible logging
pub trait DebugHandler: Send + Sync {
    fn log(&self, level: DebugLevel, message: &str);
}

/// Debug message severity levels
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DebugLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

impl std::fmt::Display for DebugLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DebugLevel::Trace => write!(f, "TRACE"),
            DebugLevel::Debug => write!(f, "DEBUG"),
            DebugLevel::Info => write!(f, "INFO"),
            DebugLevel::Warn => write!(f, "WARN"),
            DebugLevel::Error => write!(f, "ERROR"),
        }
    }
}

/// Standard output debug handler (for CLI)
pub struct StdoutDebugHandler {
    enabled: bool,
    min_level: DebugLevel,
}

impl StdoutDebugHandler {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            min_level: DebugLevel::Debug,
        }
    }

    pub fn with_min_level(mut self, level: DebugLevel) -> Self {
        self.min_level = level;
        self
    }
}

impl DebugHandler for StdoutDebugHandler {
    fn log(&self, level: DebugLevel, message: &str) {
        if self.enabled && level >= self.min_level {
            println!("[{}] {}", level, message);
        }
    }
}

/// File-based debug handler (for TUI or background logging)
pub struct FileDebugHandler {
    file_path: std::path::PathBuf,
    min_level: DebugLevel,
}

impl FileDebugHandler {
    pub fn new(file_path: std::path::PathBuf) -> Self {
        Self {
            file_path,
            min_level: DebugLevel::Debug,
        }
    }

    pub fn with_min_level(mut self, level: DebugLevel) -> Self {
        self.min_level = level;
        self
    }
}

impl DebugHandler for FileDebugHandler {
    fn log(&self, level: DebugLevel, message: &str) {
        if level >= self.min_level {
            use std::io::Write;
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.file_path)
            {
                let timestamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
                let _ = writeln!(file, "[{}] [{}] {}", timestamp, level, message);
            }
        }
    }
}

/// No-op debug handler (disables all debug output)
pub struct NullDebugHandler;

impl DebugHandler for NullDebugHandler {
    fn log(&self, _level: DebugLevel, _message: &str) {}
}

/// Global debug handler
static DEBUG_HANDLER: Mutex<Option<Box<dyn DebugHandler>>> = Mutex::new(None);

/// Set the global debug handler
pub fn set_debug_handler(handler: Box<dyn DebugHandler>) {
    if let Ok(mut guard) = DEBUG_HANDLER.lock() {
        *guard = Some(handler);
    }
}

/// Clear the global debug handler
pub fn clear_debug_handler() {
    if let Ok(mut guard) = DEBUG_HANDLER.lock() {
        *guard = None;
    }
}

/// Internal logging function
pub fn log_internal(level: DebugLevel, message: String) {
    if let Ok(guard) = DEBUG_HANDLER.lock() {
        if let Some(handler) = guard.as_ref() {
            handler.log(level, &message);
        }
    }
}

/// Convenience macros for debug logging

#[macro_export]
macro_rules! debug_trace {
    ($($arg:tt)*) => {
        $crate::debug::log_internal($crate::debug::DebugLevel::Trace, format!($($arg)*))
    };
}

#[macro_export]
macro_rules! debug_log {
    ($($arg:tt)*) => {
        $crate::debug::log_internal($crate::debug::DebugLevel::Debug, format!($($arg)*))
    };
}

#[macro_export]
macro_rules! debug_info {
    ($($arg:tt)*) => {
        $crate::debug::log_internal($crate::debug::DebugLevel::Info, format!($($arg)*))
    };
}

#[macro_export]
macro_rules! debug_warn {
    ($($arg:tt)*) => {
        $crate::debug::log_internal($crate::debug::DebugLevel::Warn, format!($($arg)*))
    };
}

#[macro_export]
macro_rules! debug_error {
    ($($arg:tt)*) => {
        $crate::debug::log_internal($crate::debug::DebugLevel::Error, format!($($arg)*))
    };
}

// Re-export for public use
pub use crate::{debug_trace, debug_log, debug_info, debug_warn, debug_error};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_debug_levels() {
        assert!(DebugLevel::Error > DebugLevel::Warn);
        assert!(DebugLevel::Warn > DebugLevel::Info);
        assert!(DebugLevel::Info > DebugLevel::Debug);
        assert!(DebugLevel::Debug > DebugLevel::Trace);
    }

    #[test]
    fn test_stdout_handler() {
        let handler = StdoutDebugHandler::new(true);
        handler.log(DebugLevel::Info, "Test message");
    }
}