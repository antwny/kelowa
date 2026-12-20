//! Dynamic Flathub editorial selection and screenshot validation.

use std::collections::{HashMap, HashSet, hash_map::DefaultHasher};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use kelowa_catalog::flathub::TrendingApp;
use kelowa_core::model::{AppEntry, Backend, IconRef};
use kelowa_database::Database;

const HISTORY_KEY: &str = "discover.flathub_featured_history";
const HISTORY_TTL: u64 = 90 * 24 * 60 * 60;
const MAX_HISTORY: usize = 128;
const FEATURED_COUNT: usize = 5;

#[derive(Debug, Clone)]
pub struct FeaturedVisual {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Exposure {
    app_id: String,
    at: u64,
}

#[derive(Default)]
struct Candidate {
    entry: Option<AppEntry>,
    installs: u64,
    trending: bool,
    popular: bool,
}

/// Rank current AppStream entries with Flathub's live collection signals,
/// then choose a category-diverse set while penalizing recent exposure.
pub fn select(
    database: &Database,
    trending: &[TrendingApp],
    popular: &[TrendingApp],
    catalog: Vec<AppEntry>,
) -> Vec<AppEntry> {
    let now = unix_now();
    let history = database
        .get_meta(HISTORY_KEY)
        .ok()
        .flatten()
        .and_then(|json| serde_json::from_str::<Vec<Exposure>>(&json).ok())
        .unwrap_or_default();
    let mut candidates: HashMap<String, Candidate> = HashMap::new();
    for entry in catalog
        .into_iter()
        .filter(|entry| entry.backend == Backend::Flatpak)
    {
        let app_id = entry.app_id.clone();
        candidates.entry(app_id).or_default().entry = Some(entry);
    }
    merge_collection(&mut candidates, trending, true);
    merge_collection(&mut candidates, popular, false);

    let mut history_map: HashMap<&str, Vec<u64>> = HashMap::new();
    for exposure in &history {
        if now.saturating_sub(exposure.at) <= HISTORY_TTL {
            history_map
                .entry(&exposure.app_id)
                .or_default()
                .push(exposure.at);
        }
    }
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    let mut ranked: Vec<(f64, AppEntry)> = candidates
        .into_values()
        .filter_map(|candidate| {
            let entry = candidate.entry?;
            if entry.name.trim().is_empty() || entry.app_id.trim().is_empty() {
                return None;
            }
            let screenshots = entry
                .screenshots
                .iter()
                .filter(|url| kelowa_core::util::is_safe_https_url(url))
                .count();
            let mut score = (candidate.installs as f64 + 1.0).ln() * 0.7
                + if candidate.trending { 13.0 } else { 0.0 }
                + if candidate.popular { 6.0 } else { 0.0 }
                + if screenshots > 0 {
                    16.0 + screenshots.min(3) as f64 * 1.5
                } else {
                    0.0
                }
                + if !entry.summary.trim().is_empty() {
                    4.0
                } else {
                    0.0
                }
                + if !entry.description.trim().is_empty() {
                    2.0
                } else {
                    0.0
                }
                + if !entry.categories.is_empty() {
                    3.0
                } else {
                    0.0
                }
                + if !matches!(entry.icon, IconRef::None) {
                    3.0
                } else {
                    0.0
                };
            if let Some(updated) = entry.updated_at {
                let age = now.saturating_sub(updated);
                if age < 30 * 24 * 60 * 60 {
                    score += 9.0 * (1.0 - age as f64 / (30.0 * 24.0 * 60.0 * 60.0));
                }
            }
            if let Some(exposures) = history_map.get(entry.app_id.as_str())
                && let Some(last) = exposures.iter().max()
            {
                let age = now.saturating_sub(*last);
                score -= if age < 7 * 24 * 60 * 60 {
                    42.0
                } else if age < 21 * 24 * 60 * 60 {
                    24.0
                } else if age < 45 * 24 * 60 * 60 {
                    10.0
                } else {
                    0.0
                };
                score -= exposures.len().saturating_sub(1).min(5) as f64 * 2.0;
            }
            score += jitter(&entry.app_id, seed);
            Some((score, entry))
        })
        .collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));

    let mut selected = Vec::with_capacity(FEATURED_COUNT);
    let mut categories = HashSet::new();
    for distinct_pass in [true, false] {
        for (_, entry) in &ranked {
            if selected.len() == FEATURED_COUNT {
                break;
            }
            if selected
                .iter()
                .any(|picked: &AppEntry| picked.app_id == entry.app_id)
            {
                continue;
            }
            let category = normalized_category(entry);
            if distinct_pass && categories.contains(&category) {
                continue;
            }
            categories.insert(category);
            selected.push(entry.clone());
        }
    }

    if !selected.is_empty() {
        let mut updated: Vec<_> = history
            .into_iter()
            .filter(|item| now.saturating_sub(item.at) <= HISTORY_TTL)
            .collect();
        updated.extend(selected.iter().map(|entry| Exposure {
            app_id: entry.app_id.clone(),
            at: now,
        }));
        if updated.len() > MAX_HISTORY {
            updated.drain(..updated.len() - MAX_HISTORY);
        }
        if let Ok(json) = serde_json::to_string(&updated) {
            let _ = database.set_meta(HISTORY_KEY, &json);
        }
    }
    selected
}

fn merge_collection(
    candidates: &mut HashMap<String, Candidate>,
    collection: &[TrendingApp],
    is_trending: bool,
) {
    for item in collection {
        let candidate = candidates.entry(item.entry.app_id.clone()).or_default();
        if let Some(existing) = candidate.entry.as_mut() {
            merge_collection_metadata(existing, &item.entry);
        } else {
            candidate.entry = Some(item.entry.clone());
        }
        candidate.installs = candidate.installs.max(item.installs_last_month);
        candidate.trending |= is_trending;
        candidate.popular |= !is_trending;
    }
}

fn merge_collection_metadata(target: &mut AppEntry, source: &AppEntry) {
    if !source.name.trim().is_empty() {
        target.name = source.name.clone();
    }
    if !source.summary.trim().is_empty() {
        target.summary = source.summary.clone();
    }
    if !source.description.trim().is_empty() {
        target.description = source.description.clone();
    }
    if target.categories.is_empty() {
        target.categories = source.categories.clone();
    }
    if target.screenshots.is_empty() {
        target.screenshots = source.screenshots.clone();
    }
    if matches!(target.icon, IconRef::None) {
        target.icon = source.icon.clone();
    }
    if target.updated_at.is_none() {
        target.updated_at = source.updated_at;
    }
}

fn normalized_category(entry: &AppEntry) -> String {
    entry
        .primary_category()
        .trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .collect::<String>()
        .chars()
        .take(32)
        .collect::<String>()
        .chars()
        .next()
        .map(|_| entry.primary_category().to_ascii_lowercase())
        .unwrap_or_else(|| format!("unknown:{}", entry.app_id))
}

fn jitter(app_id: &str, seed: u64) -> f64 {
    let mut hasher = DefaultHasher::new();
    seed.hash(&mut hasher);
    app_id.hash(&mut hasher);
    (hasher.finish() % 1000) as f64 / 1000.0 * 5.0
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Reject tiny, malformed, and unusually shaped screenshots before they reach
/// GPUI's image element. Dimensions are read from the header off the UI thread.
pub fn screenshot_quality(path: &Path) -> Option<(f32, u32, u32)> {
    let Ok(reader) = image::ImageReader::open(path) else {
        return None;
    };
    let Ok(reader) = reader.with_guessed_format() else {
        return None;
    };
    let Ok((width, height)) = reader.into_dimensions() else {
        return None;
    };
    if width < 480 || height < 270 || width.max(height) < 800 || width > 12_000 || height > 12_000 {
        return None;
    }
    let ratio = width as f32 / height as f32;
    if !(0.55..=3.3).contains(&ratio) {
        return None;
    }
    let megapixels = (width as f32 * height as f32 / 1_000_000.).min(8.0);
    Some((megapixels - (ratio - 1.65).abs() * 1.4, width, height))
}

pub fn contrast_text(color: u32) -> u32 {
    let r = (color >> 16) & 255;
    let g = (color >> 8) & 255;
    let b = color & 255;
    if r * 299 + g * 587 + b * 114 >= 145_000 {
        0x190D09
    } else {
        0xFFFFFF
    }
}

#[cfg(test)]
mod tests {
    use super::screenshot_quality;

    #[test]
    fn screenshot_validation_accepts_only_usable_raster_dimensions() {
        let directory = tempfile::tempdir().unwrap();
        let valid = directory.path().join("valid.png");
        let vertical = directory.path().join("vertical.png");
        let near_square = directory.path().join("near-square.png");
        let tiny = directory.path().join("tiny.png");
        let small_square = directory.path().join("small-square.png");
        let panorama = directory.path().join("panorama.png");
        let corrupt = directory.path().join("corrupt.png");
        image::RgbImage::new(1280, 720).save(&valid).unwrap();
        image::RgbImage::new(600, 1000).save(&vertical).unwrap();
        image::RgbImage::new(1200, 1026).save(&near_square).unwrap();
        image::RgbImage::new(32, 32).save(&tiny).unwrap();
        image::RgbImage::new(518, 518).save(&small_square).unwrap();
        image::RgbImage::new(1600, 240).save(&panorama).unwrap();
        std::fs::write(&corrupt, b"not an image").unwrap();

        assert!(screenshot_quality(&valid).is_some());
        assert!(screenshot_quality(&vertical).is_some());
        assert!(
            screenshot_quality(&valid).unwrap().0 > screenshot_quality(&near_square).unwrap().0
        );
        assert!(screenshot_quality(&tiny).is_none());
        assert!(screenshot_quality(&small_square).is_none());
        assert!(screenshot_quality(&panorama).is_none());
        assert!(screenshot_quality(&corrupt).is_none());
        assert!(screenshot_quality(&directory.path().join("missing.png")).is_none());
    }
}
