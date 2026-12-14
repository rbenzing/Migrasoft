#![forbid(unsafe_code)]
//! Experimental, non-production contracts. No privileged system mutations; restricted current-user preference writes only.
pub mod adapter;
pub mod applications;
pub mod backup;
pub mod crypto;
pub mod discovery;
pub mod framing;
pub mod incremental;
pub mod inventory;
pub mod job;
pub mod peer;
pub mod profile_map;
pub mod profiles;
pub mod repository;
pub mod restore;
pub mod system;
pub mod transfer;

pub mod metadata;
pub mod settings;
pub mod settings_catalog;
#[cfg(windows)]
mod settings_native;

pub mod preference_restore;

pub mod app_migration;
pub mod privilege;

mod compression;
pub mod known_folders;

pub mod permissions;

pub mod install_plan;

pub mod developer;

pub mod installer_trust;
pub mod wsl;

pub mod msi_execution;
pub mod network;
pub mod profile_identity;
pub mod sqlite_snapshot;

pub mod batch_install;
pub mod installer_catalog;

pub mod snapshot_plan;

pub mod docker_archive;
pub mod docker_migration;
pub mod git_migration;
pub mod hyperv;

#[cfg(any(test, all(windows, feature = "vss-broker-transport-lab")))]
mod snapshot_authorization;

#[cfg(all(windows, feature = "vss-broker-transport-lab"))]
pub use snapshot_authorization::{run_vss_fixture_backup_lab, run_vss_path_review_lab};

#[cfg(all(windows, any(test, feature = "vss-broker-transport-lab")))]
mod snapshot_source;
