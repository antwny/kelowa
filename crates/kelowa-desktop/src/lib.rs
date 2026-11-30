//! Desktop integration: XDG application entries, icon installation and
//! launching applications the way the desktop would.

pub mod entry;
pub mod launch;
pub mod scan;

pub use entry::{DesktopEntrySpec, write_desktop_entry};
pub use launch::{launch_desktop, open_url};
pub use scan::{DesktopEntry, scan_desktop_entries};
pub mod effects;
