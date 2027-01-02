//! Package backends and process execution.
//!
//! Every backend is independent: it can report availability, enumerate
//! installed packages, find updates and perform changes. The application
//! composes them; none of them knows about the UI.

pub mod appimage;
pub mod apt;
pub mod aur;
pub mod convert;
pub mod detect;
pub mod dnf;
pub mod download;
pub mod flatpak;
pub mod github;
pub mod pacman;
pub mod runner;
pub mod zypper;

pub use appimage::{AppImageRequest, Progress};
pub use apt::{AptBackend, AptPackage, AptPackageInfo};
pub use aur::{AurBackend, AurPackage};
pub use detect::{BackendStatus, SystemInfo, detect};
pub use dnf::{DnfBackend, DnfPackage};
pub use download::{DownloadReport, DownloadRequest, download};
pub use flatpak::{FlatpakBackend, FlatpakRemote};
pub use github::{GitHubClient, Repo};
pub use pacman::{PacmanBackend, PacmanPackage};
pub use runner::{CancelToken, CommandSpec, command_exists};
pub use zypper::{ZypperBackend, ZypperPackage};
pub mod native;
