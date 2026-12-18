//! Domain model shared by every Kelowa crate.
//!
//! Nothing in this crate depends on a UI toolkit or on a specific package
//! manager. It only describes what the store knows and how it is configured.

pub mod category;
pub mod config;
pub mod error;
pub mod model;
pub mod paths;
pub mod util;

pub use config::Settings;
pub use error::{Error, Result};
pub use model::{
    AppEntry, Asset, Backend, Category, IconRef, InstalledApp, ProgressEvent, Release, Update,
};
pub use paths::Paths;
