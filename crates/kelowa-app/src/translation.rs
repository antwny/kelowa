//! Automatic on-demand translation of public catalog descriptions into the
//! currently selected Kelowa interface language. Never submit account data,
//! local paths, search queries or entire catalog feeds.
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

const LIMIT: usize = 500; // MyMemory's q parameter is limited in UTF-8 bytes.
const MAX_TRANSLATION_BYTES: usize = 4000;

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
    response_details: Option<String>,
    #[serde(default)]
    quota_finished: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Translation {
    translated_text: String,
}

pub struct TranslationOutput {
    pub text: String,
    pub partial: bool,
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

fn parse(bytes: &[u8], source: &str) -> Result<String, TranslateError> {
    let reply: Reply = serde_json::from_slice(bytes).map_err(|_| TranslateError::Failed)?;
    if reply.quota_finished == Some(true)
        || reply.response_status == 429
        || reply.response_status == "429"
    {
        return Err(TranslateError::Quota);
    }
    if reply
        .response_details
        .as_deref()
        .is_some_and(|details| details.to_ascii_uppercase().contains("DISTINCT LANGUAGES"))
    {
        // MyMemory reports this when auto-detection already matches the target.
        return Ok(source.to_owned());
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

const NAME_TOKEN_PREFIX: &str = "[[KELOWA_NAME_";

struct ProtectedName {
    text: String,
    /// Placeholder and the original spelling found in the catalog text.
    names: Vec<(String, String)>,
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn name_boundary(text: &str, start: usize, end: usize, name: &str) -> bool {
    let starts_word = name.chars().next().is_some_and(is_word_char);
    let ends_word = name.chars().next_back().is_some_and(is_word_char);
    let before_word = text[..start].chars().next_back().is_some_and(is_word_char);
    let after_word = text[end..].chars().next().is_some_and(is_word_char);
    !(starts_word && before_word || ends_word && after_word)
}

/// Replace the store's original application name with neutral placeholders so
/// machine translation cannot rewrite it. ASCII matching is case-insensitive
/// while preserving the catalog's original spelling on restoration.
fn protect_app_name(text: &str, app_name: &str) -> ProtectedName {
    let name = app_name.trim();
    if name.is_empty() || !name.chars().any(char::is_alphanumeric) {
        return ProtectedName {
            text: text.to_owned(),
            names: Vec::new(),
        };
    }
    let lowered_text;
    let lowered_name;
    let (search_text, search_name): (&str, &str) = if name.is_ascii() {
        lowered_text = text.to_ascii_lowercase();
        lowered_name = name.to_ascii_lowercase();
        (&lowered_text, &lowered_name)
    } else {
        (text, name)
    };
    let mut result = String::with_capacity(text.len());
    let mut names = Vec::new();
    let mut cursor = 0;
    while let Some(offset) = search_text[cursor..].find(search_name) {
        let start = cursor + offset;
        let end = start + search_name.len();
        result.push_str(&text[cursor..start]);
        if name_boundary(text, start, end, name) {
            let token = format!("{NAME_TOKEN_PREFIX}{}]]", names.len());
            result.push_str(&token);
            names.push((token, text[start..end].to_owned()));
        } else {
            result.push_str(&text[start..end]);
        }
        cursor = end;
    }
    result.push_str(&text[cursor..]);
    ProtectedName {
        text: result,
        names,
    }
}

fn restore_app_name(
    translated: String,
    names: &[(String, String)],
) -> Result<String, TranslateError> {
    let mut result = translated;
    for (token, original) in names {
        if !result.contains(token.as_str()) {
            return Err(TranslateError::Failed);
        }
        result = result.replace(token, original);
    }
    if result.contains(NAME_TOKEN_PREFIX) {
        return Err(TranslateError::Failed);
    }
    Ok(result)
}

fn safe_cut_end(text: &str, end: usize, min: usize) -> usize {
    let cut = text[..end]
        .rfind(char::is_whitespace)
        .filter(|&i| i > min)
        .unwrap_or(end);
    let prefix = &text[..cut];
    if let Some(open) = prefix.rfind("[[") {
        let tail = &prefix[open..];
        if NAME_TOKEN_PREFIX.starts_with(tail)
            || (tail.starts_with(NAME_TOKEN_PREFIX) && !tail.contains("]]"))
        {
            return open;
        }
    }
    cut
}

fn chunks(mut text: &str) -> Vec<&str> {
    let mut result = Vec::new();
    while text.len() > LIMIT {
        let end = text.floor_char_boundary(LIMIT);
        let cut = safe_cut_end(text, end, LIMIT / 2);
        if cut == 0 {
            // Only reachable for an unclosed placeholder larger than LIMIT.
            break;
        }
        result.push(&text[..cut]);
        text = text[cut..].trim_start();
    }
    if !text.is_empty() {
        result.push(text);
    }
    result
}

/// Protect the original app name first, then truncate only at a safe boundary,
/// so an app name that straddles the limit can never be sent partially.
fn prepare(text: &str, app_name: &str) -> (ProtectedName, bool) {
    let mut protected = protect_app_name(text.trim(), app_name);
    let mut partial = false;
    if protected.text.len() > MAX_TRANSLATION_BYTES {
        let end = protected.text.floor_char_boundary(MAX_TRANSLATION_BYTES);
        let cut = safe_cut_end(&protected.text, end, end / 2);
        if cut > 0 {
            protected.text.truncate(cut);
            let trimmed = protected.text.trim_end().len();
            protected.text.truncate(trimmed);
            protected
                .names
                .retain(|(token, _)| protected.text.contains(token.as_str()));
            partial = true;
        }
    }
    (protected, partial)
}

fn request(text: &str, target: &str) -> Result<String, TranslateError> {
    let response = ureq::get("https://api.mymemory.translated.net/get")
        .query("q", text)
        .query("langpair", format!("Autodetect|{target}"))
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
    parse(&bytes, text)
}

fn valid_tokens(source: &str, value: &str) -> bool {
    let mut rest = value.to_owned();
    for part in source.split(NAME_TOKEN_PREFIX).skip(1) {
        let Some((index, _)) = part.split_once("]]") else {
            return false;
        };
        let token = format!("{NAME_TOKEN_PREFIX}{index}]]");
        if rest.matches(&token).count() != 1 {
            return false;
        }
        rest = rest.replace(&token, "");
    }
    !rest.contains(NAME_TOKEN_PREFIX)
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
        && valid_tokens(text, &value)
    {
        return Ok(value);
    }
    let value = fetch(text)?;
    if !valid_tokens(text, &value) {
        return Err(TranslateError::Failed);
    }
    if std::fs::create_dir_all(dir).is_ok()
        && let Ok(mut tmp) = tempfile::NamedTempFile::new_in(dir)
        && tmp.write_all(value.as_bytes()).is_ok()
    {
        let _ = tmp.persist(path);
    }
    Ok(value)
}

/// Translate `text` into the selected interface language while preserving the
/// store's original application name. Results are cached per target language
/// so Spanish and Brazilian Portuguese never collide.
pub fn translate(
    cache: &Path,
    text: &str,
    language: &str,
    app_name: &str,
) -> Result<TranslationOutput, TranslateError> {
    let target = target_language(language).ok_or(TranslateError::Failed)?;
    let dir = cache.join(format!("translations/mymemory-auto-{target}"));
    let (protected, partial) = prepare(text, app_name);
    let mut translated = Vec::new();
    for part in chunks(&protected.text) {
        translated.push(cached(&dir, part, |part| request(part, target))?);
    }
    Ok(TranslationOutput {
        text: restore_app_name(translated.join(" "), &protected.names)?,
        partial,
    })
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
    fn preserves_original_app_name_case_insensitively() {
        let protected = protect_app_name("Firefox is fast. Use FIREFOX, not Firefoxer.", "firefox");
        assert_eq!(
            protected.text,
            "[[KELOWA_NAME_0]] is fast. Use [[KELOWA_NAME_1]], not Firefoxer."
        );
        let restored = restore_app_name(
            "O [[KELOWA_NAME_0]] é rápido. Use [[KELOWA_NAME_1]], não Firefoxer.".into(),
            &protected.names,
        )
        .unwrap();
        assert_eq!(restored, "O Firefox é rápido. Use FIREFOX, não Firefoxer.");
    }

    #[test]
    fn missing_name_placeholder_fails_instead_of_leaking() {
        let protected = protect_app_name("Firefox is fast", "Firefox");
        assert!(restore_app_name("El zorro es rápido".into(), &protected.names).is_err());
        assert!(restore_app_name("[[KELOWA_NAME_0".into(), &[]).is_err());
        let empty = protect_app_name("Games", "");
        assert_eq!(empty.text, "Games");
        assert!(empty.names.is_empty());
    }

    #[test]
    fn chunks_do_not_split_name_placeholders() {
        let text = format!("{}[[KELOWA_NAME_0]] final", "x".repeat(495));
        let parts = chunks(&text);
        assert_eq!(parts.concat(), text);
        assert!(parts.iter().all(|part| part.len() <= LIMIT));
        assert!(
            parts
                .iter()
                .any(|part| part.starts_with("[[KELOWA_NAME_0]]"))
        );
    }

    #[test]
    fn truncation_happens_after_name_protection() {
        let prefix = format!("{} ", "a".repeat(MAX_TRANSLATION_BYTES - 7));
        let text = format!("{prefix}Firefox is a fast browser.");
        let (prepared, partial) = prepare(&text, "Firefox");
        assert!(partial);
        assert!(prepared.text.len() <= MAX_TRANSLATION_BYTES);
        assert!(!prepared.text.contains("Firefox"));
        assert!(prepared.names.is_empty());
        assert!(
            !prepared.text.contains("[[")
                || prepared
                    .names
                    .iter()
                    .all(|(token, _)| prepared.text.contains(token.as_str()))
        );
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
        assert_eq!(parse(br#"{"responseStatus":"403","responseDetails":"PLEASE SELECT TWO DISTINCT LANGUAGES","quotaFinished":null}"#, "Jogos").unwrap(), "Jogos");
        assert!(!valid_tokens("[[KELOWA_NAME_0]]", "Firefox"));
        assert_eq!(
            parse(
                br#"{"responseStatus":200,"responseData":{"translatedText":"Jogos"}}"#,
                "Games"
            )
            .unwrap(),
            "Jogos"
        );
        assert_eq!(
            parse(br#"{"responseStatus":"429","quotaFinished":true}"#, "Games"),
            Err(TranslateError::Quota)
        );
        assert_eq!(
            parse(br#"{"responseStatus":403}"#, "Games"),
            Err(TranslateError::Failed)
        );
        assert_eq!(
            parse(
                br#"{"responseStatus":"403","responseDetails":"PLEASE SELECT TWO DISTINCT LANGUAGES"}"#,
                "Juegos"
            )
            .unwrap(),
            "Juegos"
        );
    }

    #[test]
    fn cache_is_keyed_by_source_and_target_and_never_stores_failures() {
        let dir = tempfile::tempdir().unwrap();
        let pt = dir.path().join("translations/mymemory-auto-pt-BR");
        let es = dir.path().join("translations/mymemory-auto-es");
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

    #[test]
    #[ignore = "requires MyMemory network access"]
    fn live_translation_preserves_original_app_name() {
        let cache = tempfile::tempdir().unwrap();
        for language in ["pt-BR", "es"] {
            let text = "Firefox is a fast browser. Use Firefox for private browsing.";
            let translated = translate(cache.path(), text, language, "Firefox").unwrap();
            assert!(translated.text.contains("Firefox"));
            assert!(!translated.partial);
            assert!(!translated.text.contains(NAME_TOKEN_PREFIX));
            println!("{language}: {}", translated.text);
        }
    }
}
