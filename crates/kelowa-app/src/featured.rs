//! Dynamic Flathub editorial selection and low-cost artwork color sampling.

use std::collections::{HashMap, HashSet, hash_map::DefaultHasher};
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use kelowa_catalog::flathub::TrendingApp;
use kelowa_core::model::{AppEntry, Backend, IconRef};
use kelowa_database::Database;

const HISTORY_KEY: &str = "discover.flathub_featured_history";
const HISTORY_TTL: u64 = 90 * 24 * 60 * 60;
const MAX_HISTORY: usize = 128;
const FEATURED_COUNT: usize = 5;

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct Palette {
    pub primary: u32,
    pub secondary: Option<u32>,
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

/// Extracts one dominant, non-neutral color from a cached raster or SVG.
/// Decoding is intended for `spawn_blocking` and is limited to the selected
/// hero assets, never the entire catalog.
pub fn dominant_color(path: &Path) -> Option<Palette> {
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"))
    {
        return dominant_svg_color(path);
    }
    let mut reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().ok()?.thumbnail(32, 32).to_rgba8();
    let mut buckets: HashMap<u16, usize> = HashMap::new();
    for pixel in image.pixels() {
        let [mut r, mut g, mut b, alpha] = pixel.0;
        if alpha < 112 {
            continue;
        }
        if alpha < 255 {
            r = (r as u16 * 255 / alpha as u16).min(255) as u8;
            g = (g as u16 * 255 / alpha as u16).min(255) as u8;
            b = (b as u16 * 255 / alpha as u16).min(255) as u8;
        }
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let luminance = (r as u16 * 3 + g as u16 * 6 + b as u16) / 10;
        if max.saturating_sub(min) < 30 || !(24..=238).contains(&luminance) {
            continue;
        }
        let key = ((r as u16 >> 4) << 8) | ((g as u16 >> 4) << 4) | (b as u16 >> 4);
        *buckets.entry(key).or_default() += 1;
    }
    palette_from_buckets(buckets)
}

/// Reject tiny, malformed, and unusually shaped screenshots before they reach
/// GPUI's image element. Dimensions are read from the header off the UI thread.
pub fn screenshot_quality(path: &Path) -> Option<f32> {
    let Ok(reader) = image::ImageReader::open(path) else {
        return None;
    };
    let Ok(reader) = reader.with_guessed_format() else {
        return None;
    };
    let Ok((width, height)) = reader.into_dimensions() else {
        return None;
    };
    if width < 480 || height < 270 || width > 12_000 || height > 12_000 {
        return None;
    }
    let ratio = width as f32 / height as f32;
    if !(0.55..=3.3).contains(&ratio) {
        return None;
    }
    let megapixels = (width as f32 * height as f32 / 1_000_000.).min(8.0);
    Some(megapixels - (ratio - 1.65).abs() * 0.65)
}

fn dominant_svg_color(path: &Path) -> Option<Palette> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() > 4 * 1024 * 1024 {
        return None;
    }
    let tree = resvg::usvg::Tree::from_data(&bytes, &resvg::usvg::Options::default()).ok()?;
    let size = tree.size();
    if size.width() > 8192. || size.height() > 8192. {
        return None;
    }
    let mut pixmap = resvg::tiny_skia::Pixmap::new(32, 32)?;
    let scale = (32. / size.width()).min(32. / size.height());
    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(
        (32. - size.width() * scale) / 2.,
        (32. - size.height() * scale) / 2.,
    );
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let mut buckets = HashMap::new();
    for pixel in pixmap.pixels() {
        let pixel = pixel.demultiply();
        let r = pixel.red();
        let g = pixel.green();
        let b = pixel.blue();
        let alpha = pixel.alpha();
        if alpha < 112 {
            continue;
        }
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let luminance = (r as u16 * 3 + g as u16 * 6 + b as u16) / 10;
        if max.saturating_sub(min) < 30 || !(24..=238).contains(&luminance) {
            continue;
        }
        let key = ((r as u16 >> 4) << 8) | ((g as u16 >> 4) << 4) | (b as u16 >> 4);
        *buckets.entry(key).or_insert(0usize) += 1;
    }
    palette_from_buckets(buckets)
}

fn palette_from_buckets(buckets: HashMap<u16, usize>) -> Option<Palette> {
    let mut ranked: Vec<_> = buckets.into_iter().collect();
    ranked.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    let (primary, _) = *ranked.first()?;
    let primary = bucket_color(primary);
    let secondary = ranked.iter().skip(1).find_map(|(key, _)| {
        let color = bucket_color(*key);
        let distance = color_distance(primary, color);
        (distance >= 72).then_some(color)
    });
    Some(Palette { primary, secondary })
}

fn bucket_color(key: u16) -> u32 {
    let r = ((key >> 8) & 0xf) as u32 * 17;
    let g = ((key >> 4) & 0xf) as u32 * 17;
    let b = (key & 0xf) as u32 * 17;
    (r << 16) | (g << 8) | b
}

fn color_distance(left: u32, right: u32) -> u32 {
    let r = ((left >> 16) & 255).abs_diff((right >> 16) & 255);
    let g = ((left >> 8) & 255).abs_diff((right >> 8) & 255);
    let b = (left & 255).abs_diff(right & 255);
    r + g + b
}

pub fn palette_surface(palette: Palette, dark: bool) -> u32 {
    let target = if dark { 0x191C25 } else { 0xF4F4F1 };
    let amount = if dark { 0.58 } else { 0.78 };
    let blend = |shift: u32| {
        let source = (palette.primary >> shift) & 255;
        let target = (target >> shift) & 255;
        (source as f32 * (1. - amount) + target as f32 * amount).round() as u32
    };
    (blend(16) << 16) | (blend(8) << 8) | blend(0)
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
    use super::{Palette, dominant_color, palette_surface, screenshot_quality};

    #[test]
    fn screenshot_validation_accepts_only_usable_raster_dimensions() {
        let directory = tempfile::tempdir().unwrap();
        let valid = directory.path().join("valid.png");
        let vertical = directory.path().join("vertical.png");
        let tiny = directory.path().join("tiny.png");
        let panorama = directory.path().join("panorama.png");
        let corrupt = directory.path().join("corrupt.png");
        image::RgbImage::new(640, 360).save(&valid).unwrap();
        image::RgbImage::new(600, 1000).save(&vertical).unwrap();
        image::RgbImage::new(32, 32).save(&tiny).unwrap();
        image::RgbImage::new(1600, 240).save(&panorama).unwrap();
        std::fs::write(&corrupt, b"not an image").unwrap();

        assert!(screenshot_quality(&valid).is_some());
        assert!(screenshot_quality(&vertical).is_some());
        assert!(screenshot_quality(&tiny).is_none());
        assert!(screenshot_quality(&panorama).is_none());
        assert!(screenshot_quality(&corrupt).is_none());
        assert!(screenshot_quality(&directory.path().join("missing.png")).is_none());
    }

    #[test]
    fn icon_palette_ignores_transparency_and_neutral_pixels() {
        let directory = tempfile::tempdir().unwrap();
        let icon = directory.path().join("icon.png");
        let mut pixels = image::RgbaImage::from_pixel(32, 32, image::Rgba([255, 255, 255, 0]));
        for y in 4..28 {
            for x in 4..28 {
                pixels.put_pixel(x, y, image::Rgba([72, 112, 224, 255]));
            }
        }
        pixels.save(&icon).unwrap();
        let palette = dominant_color(&icon).unwrap();
        let blue = (palette.primary >> 16) < 130
            && ((palette.primary >> 8) & 255) > 70
            && (palette.primary & 255) > 170;
        assert!(blue, "unexpected palette {palette:?}");
    }

    #[test]
    fn palette_surface_adapts_to_both_themes() {
        let palette = Palette {
            primary: 0x5865F2,
            secondary: Some(0xE6B332),
        };
        assert_ne!(
            palette_surface(palette, true),
            palette_surface(palette, false)
        );
    }
}
