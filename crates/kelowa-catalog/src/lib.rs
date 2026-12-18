//! Catalog ingestion: Flathub AppStream metadata, icon caching and local
//! desktop integration data.

pub mod appimage;
pub mod flathub;
pub mod icons;
pub mod pkgforge;

pub use flathub::{FLATHUB_APPSTREAM_URL, fetch_flathub, parse_flathub};
pub use icons::{cache_icon, icon_path_for};
