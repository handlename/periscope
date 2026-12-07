//! The imperative shell of periscope: GPUI views and all I/O.

pub mod app_state;
pub mod claude;
pub mod env;
pub mod git;
pub mod github;
pub mod keychain;
pub mod poller;
pub mod process;
pub mod store;
pub mod theme;
pub mod ui;

rust_i18n::i18n!("locales", fallback = "en");
