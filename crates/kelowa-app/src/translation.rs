//! Automatic on-demand translation of English catalog copy into the currently
//! selected Kelowa interface language. Never submit account data, local paths,
//! search queries or entire catalog feeds.
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

const LIMIT: usize = 500; // MyMemory's q parameter is limited in UTF-8 bytes.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranslateError {
    Failed,
    Quota,
}

impl TranslateError {
    /// English source key for the interface translation tables.
    pub fn message(self) -> &'static str {
        match self {
            Self::Failed => "Could not translate. Try again later.",
            Self::Quota => "MyMemory free limit reached. Try again later.",
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Reply {
    response_status: serde_json::Value,
    response_data: Option<Translation>,
    #[serde(default)]
    quota_finished: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Translation {
    translated_text: String,
}

/// MyMemory language pair target for each non-English language supported by
/// Kelowa. English is the catalog source language and needs no translation.
pub fn target_language(language: &str) -> Option<&'static str> {
    match language {
        "es" => Some("es"),
        "pt-BR" => Some("pt-BR"),
        _ => None,
    }
}

pub fn should_translate(language: &str, text: &str) -> bool {
    target_language(language).is_some() && text.chars().any(char::is_alphabetic)
}

fn parse(bytes: &[u8]) -> Result<String, TranslateError> {
    let reply: Reply = serde_json::from_slice(bytes).map_err(|_| TranslateError::Failed)?;
    if reply.quota_finished || reply.response_status == 429 || reply.response_status == "429" {
        return Err(TranslateError::Quota);
    }
    if reply.response_status != 200 && reply.response_status != "200" {
        return Err(TranslateError::Failed);
    }
    let text = reply
        .response_data
        .ok_or(TranslateError::Failed)?
        .translated_text;
    if text.trim().is_empty() || text.len() > 4096 {
        return Err(TranslateError::Failed);
    }
    Ok(text)
}

fn chunks(mut text: &str) -> Vec<&str> {
    let mut result = Vec::new();
    while text.len() > LIMIT {
        let end = text.floor_char_boundary(LIMIT);
        let cut = text[..end]
            .rfind(char::is_whitespace)
            .filter(|&i| i > LIMIT / 2)
            .unwrap_or(end);
        result.push(&text[..cut]);
        text = text[cut..].trim_start();
    }
    if !text.is_empty() {
        result.push(text);
    }
    result
}

fn request(text: &str, target: &str) -> Result<String, TranslateError> {
    let response = ureq::get("https://api.mymemory.translated.net/get")
        .query("q", text)
        .query("langpair", format!("en|{target}"))
        .config()
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        .build()
        .call()
        .map_err(|_| TranslateError::Failed)?;
    match response.status().as_u16() {
        200 => {}
        429 => return Err(TranslateError::Quota),
        _ => return Err(TranslateError::Failed),
    }
    let mut bytes = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(128 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|_| TranslateError::Failed)?;
    parse(&bytes)
}

fn cached(
    dir: &Path,
    text: &str,
    fetch: impl FnOnce(&str) -> Result<String, TranslateError>,
) -> Result<String, TranslateError> {
    let path = dir.join(format!("{:x}", Sha256::digest(text.as_bytes())));
    if let Ok(meta) = path.symlink_metadata()
        && meta.is_file()
        && meta.len() <= 4096
        && let Ok(value) = std::fs::read_to_string(&path)
        && !value.trim().is_empty()
    {
        return Ok(value);
    }
    let value = fetch(text)?;
    if std::fs::create_dir_all(dir).is_ok()
        && let Ok(mut tmp) = tempfile::NamedTempFile::new_in(dir)
        && tmp.write_all(value.as_bytes()).is_ok()
    {
        let _ = tmp.persist(path);
    }
    Ok(value)
}

/// Translate `text` into the selected interface language. Results are cached
/// per target language so Spanish and Brazilian Portuguese never collide.
pub fn translate(cache: &Path, text: &str, language: &str) -> Result<String, TranslateError> {
    let target = target_language(language).ok_or(TranslateError::Failed)?;
    let dir = cache.join(format!("translations/mymemory-en-{target}"));
    let mut translated = Vec::new();
    for part in chunks(text.trim()) {
        translated.push(cached(&dir, part, |part| request(part, target))?);
    }
    Ok(translated.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_supported_interface_languages() {
        assert_eq!(target_language("es"), Some("es"));
        assert_eq!(target_language("pt-BR"), Some("pt-BR"));
        assert_eq!(target_language("en"), None);
        assert_eq!(target_language("fr"), None);
        assert!(should_translate("pt-BR", "Games"));
        assert!(should_translate("es", "Games"));
        assert!(!should_translate("en", "Games"));
        assert!(!should_translate("es", "123"));
    }

    #[test]
    fn respects_utf8_byte_limit() {
        let text = "🦀".repeat(300);
        let parts = chunks(&text);
        assert!(parts.iter().all(|part| part.len() <= LIMIT));
        assert_eq!(parts.concat(), text);
        assert_eq!(chunks(&"hello world ".repeat(60)).len(), 2);
    }

    #[test]
    fn rejects_quota_and_error_responses() {
        assert_eq!(
            parse(br#"{"responseStatus":200,"responseData":{"translatedText":"Jogos"}}"#).unwrap(),
            "Jogos"
        );
        assert_eq!(
            parse(br#"{"responseStatus":"429","quotaFinished":true}"#),
            Err(TranslateError::Quota)
        );
        assert_eq!(
            parse(br#"{"responseStatus":403}"#),
            Err(TranslateError::Failed)
        );
    }

    #[test]
    fn cache_is_keyed_by_source_and_target_and_never_stores_failures() {
        let dir = tempfile::tempdir().unwrap();
        let pt = dir.path().join("translations/mymemory-en-pt-BR");
        let es = dir.path().join("translations/mymemory-en-es");
        assert!(cached(&pt, "Games", |_| Err(TranslateError::Failed)).is_err());
        cached(&pt, "Games", |_| Ok("Jogos".into())).unwrap();
        assert_eq!(cached(&pt, "Games", |_| panic!()).unwrap(), "Jogos");
        assert!(cached(&pt, "Other", |_| Err(TranslateError::Failed)).is_err());
        cached(&es, "Games", |_| Ok("Juegos".into())).unwrap();
        assert_eq!(cached(&es, "Games", |_| panic!()).unwrap(), "Juegos");
    }

    #[test]
    #[ignore = "requires MyMemory network access"]
    fn live_translations_for_supported_targets() {
        let pt = request("Discover applications", "pt-BR").unwrap();
        let es = request("Discover applications", "es").unwrap();
        assert_ne!(pt, "Discover applications");
        assert_ne!(es, "Discover applications");
        println!("pt-BR: {pt} | es: {es}");
    }
}
