//! Session search (`sqlite_fts`, 2.4.1/2.4.5): an FTS5 index over session titles and message text that SQLite keeps
//! current with triggers, a one-time background build of existing history, and the `aflyx.session.search` and
//! `aflyx.session.read` Code Mode tools.

pub mod build;
pub mod index;
pub mod search;
pub mod tools;

/// The config plugin that starts the build (`aflyx.config.session-search`).
pub const CONFIG_PLUGIN_ID: &str = "aflyx.config.session-search";
