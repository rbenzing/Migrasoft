#![forbid(unsafe_code)]
//! What Migrasoft does, without the window: the backup format, what goes into a
//! backup (profiles, folders, application data, Windows settings), and sending
//! a backup straight to another PC.
pub mod application_settings;
pub mod applications;
pub mod backup;
mod crypto;
pub mod desktop_picture;
mod file_name;
pub mod job;
pub mod network;
pub mod preference_restore;
pub mod profiles;
pub mod settings;
#[cfg(windows)]
mod settings_native;
pub mod transfer;
