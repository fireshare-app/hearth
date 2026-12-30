//! Hearth, without its window.
//!
//! A server is run by someone else, and what it sends is never trusted: not its redirects,
//! not the types it says its files have, not its sizes. Device tokens stay in this crate and
//! in the system's credential store; nothing here hands one to the interface.
pub mod address;
pub mod api;
pub mod app;
pub mod capture;
pub mod cards;
mod direct;
pub mod disk;
pub mod download;
pub mod media;
pub mod net;
pub mod pages;
pub mod peer;
pub mod pictures;
pub mod private;
pub mod rooms;
pub mod runtime;
pub mod share;
pub mod store;
pub mod update;
pub mod upload;

/// What went wrong, in words to show.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Error {
    /// For the interface to act on: "signed_out", "offline", "refused", …
    pub code: &'static str,
    pub text: String,
    /// The server's own answer, when it said more than words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<serde_json::Value>,
}

impl Error {
    pub fn new(code: &'static str, text: impl Into<String>) -> Error {
        Error { code, text: text.into(), detail: None }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}
impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;
