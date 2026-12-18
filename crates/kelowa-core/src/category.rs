//! Shared category normalization for catalog results and their counters.
//!
//! Unknown AppStream/curated tags stay discoverable as subcategories. They do
//! not create an `Other` classification when an entry already has a known
//! category.

use std::collections::BTreeSet;

pub fn parent(id: &str) -> Option<&'static str> {
    Some(match id {
        "Utility" | "Utilities" | "Calculator" | "Archiving" | "Compression" | "Filesystem"
        | "FileTools" => "Utility",
        "Game" | "Games" | "ActionGame" | "AdventureGame" | "ArcadeGame" | "BoardGame"
        | "CardGame" | "Emulation" | "Emulator" | "RolePlaying" | "Simulation" | "StrategyGame"
        | "LogicGame" => "Game",
        "Network" | "Internet" | "Networking" | "WebBrowser" | "Chat" | "Email"
        | "InstantMessaging" | "IRCClient" | "Telephony" | "News" => "Network",
        "AudioVideo" | "Multimedia" | "Audio & Video" | "Audio" | "Video" | "AudioVideoEditing"
        | "Music" | "Player" | "Recorder" | "Midi" => "AudioVideo",
        "Office" | "Productivity" | "WordProcessor" | "Spreadsheet" | "Presentation"
        | "ProjectManagement" | "Publishing" => "Office",
        "Development" | "IDE" | "TextEditor" | "Debugger" | "RevisionControl" | "Database"
        | "Building" => "Development",
        "Graphics" | "2DGraphics" | "3DGraphics" | "Photography" | "RasterGraphics"
        | "VectorGraphics" | "Viewer" => "Graphics",
        "Education" => "Education",
        "Science" | "Math" | "Astronomy" | "Physics" => "Science",
        "System" | "Settings" | "Monitor" | "TerminalEmulator" | "Security" => "System",
        "Other" | "Unclassified" => "Other",
        _ => return None,
    })
}

/// Unique top-level groups represented by this app's categories. Unknown tags
/// are ignored when at least one known group exists; otherwise they fall back
/// to `Other` so incomplete metadata can still be explored.
pub fn groups<'a>(categories: impl IntoIterator<Item = &'a str>) -> Vec<&'static str> {
    let mut groups: BTreeSet<&'static str> = categories.into_iter().filter_map(parent).collect();
    if groups.len() > 1 {
        groups.remove("Other");
    }
    if groups.is_empty() {
        groups.insert("Other");
    }
    groups.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::{groups, parent};

    #[test]
    fn known_group_wins_over_unknown_technical_tags() {
        assert_eq!(groups(["Qt", "Utility", "Calculator"]), vec!["Utility"]);
    }

    #[test]
    fn unknown_only_entries_remain_discoverable() {
        assert_eq!(groups(["Qt", "GTK"]), vec!["Other"]);
        assert_eq!(parent("Music"), Some("AudioVideo"));
    }
}
