//! What the app and its sharing helper say to each other, and how the helper picks what to
//! capture. The helper is a program of its own so that a crash in OBS or a graphics driver
//! ends a share and nothing else.
#[cfg(windows)]
pub mod about;
pub mod protocol;
pub mod sounds;
