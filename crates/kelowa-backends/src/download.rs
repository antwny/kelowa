//! Verified HTTPS downloads with byte-level progress and cancellation.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use kelowa_core::{Error, Result};
use sha2::{Digest, Sha256};

use crate::runner::CancelToken;

pub const DEFAULT_MAX_SIZE: u64 = 4 * 1024 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct DownloadRequest {
    pub url: String,
    pub destination: PathBuf,
    pub expected_sha256: Option<String>,
    pub max_size: u64,
}

impl DownloadRequest {
    pub fn new(url: impl Into<String>, destination: impl Into<PathBuf>) -> Self {
        Self {
            url: url.into(),
            destination: destination.into(),
            expected_sha256: None,
            max_size: DEFAULT_MAX_SIZE,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DownloadReport {
    pub path: PathBuf,
    pub bytes: u64,
    pub sha256: String,
    /// True only when an expected digest was supplied and matched.
    pub verified: bool,
}

/// Downloads `request.url` into `request.destination`, hashing the bytes as
/// they arrive. The file is written to a sibling `.part` file and only moved
/// into place after the optional digest check succeeds.
pub async fn download(
    request: DownloadRequest,
    cancel: CancelToken,
    progress: impl Fn(u64, Option<u64>) + Send + 'static,
) -> Result<DownloadReport> {
    if !kelowa_core::util::is_safe_https_url(&request.url) {
        return Err(Error::UnsafePath(request.url));
    }
    tokio::task::spawn_blocking(move || download_blocking(request, cancel, progress))
        .await
        .map_err(|e| Error::Other(format!("download task failed: {e}")))?
}

fn download_blocking(
    request: DownloadRequest,
    cancel: CancelToken,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<DownloadReport> {
    if let Some(parent) = request.destination.parent() {
        std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    let response = ureq::get(&request.url)
        .header("User-Agent", "Kelowa/0.1")
        .header("Accept", "application/octet-stream")
        .config()
        .timeout_global(Some(Duration::from_secs(60 * 20)))
        .https_only(true)
        .http_status_as_error(false)
        .build()
        .call()
        .map_err(|e| Error::Network(e.to_string()))?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(Error::Http {
            status,
            url: request.url.clone(),
        });
    }
    let total = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    if let Some(total) = total
        && total > request.max_size
    {
        return Err(Error::Verification(format!(
            "download is larger than the {} limit",
            kelowa_core::util::human_bytes(request.max_size)
        )));
    }
    let parent = request
        .destination
        .parent()
        .unwrap_or_else(|| Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| Error::io(parent, e))?;
    let part = file.path().to_owned();
    let mut body = response.into_body().into_reader();
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut written = 0u64;
    loop {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let read = body
            .read(&mut buffer)
            .map_err(|e| Error::Network(e.to_string()))?;
        if read == 0 {
            break;
        }
        written += read as u64;
        if written > request.max_size {
            return Err(Error::Verification(
                "download exceeded the size limit".into(),
            ));
        }
        hasher.update(&buffer[..read]);
        file.write_all(&buffer[..read])
            .map_err(|e| Error::io(&part, e))?;
        progress(written, total);
    }
    file.as_file().sync_all().map_err(|e| Error::io(&part, e))?;
    if total.is_some_and(|length| length != written) {
        return Err(Error::Verification("Incomplete download".into()));
    }
    let digest = hex::encode(hasher.finalize());
    let verified = match &request.expected_sha256 {
        Some(expected) => {
            if !expected.eq_ignore_ascii_case(&digest) {
                return Err(Error::Verification(format!(
                    "SHA-256 mismatch: expected {expected}, got {digest}"
                )));
            }
            true
        }
        None => false,
    };
    file.persist(&request.destination)
        .map_err(|e| Error::io(&request.destination, e.error))?;
    Ok(DownloadReport {
        path: request.destination,
        bytes: written,
        sha256: digest,
        verified,
    })
}

/// SHA-256 of an existing file, used to re-verify a cached download.
pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file = std::fs::File::open(path).map_err(|e| Error::io(path, e))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|e| Error::io(path, e))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_known_sha256() {
        let temp = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(temp.path(), b"abc").unwrap();
        assert_eq!(
            sha256_file(temp.path()).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn rejects_non_https_urls() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let error = runtime
            .block_on(download(
                DownloadRequest::new("http://example.org/a", "/tmp/kelowa-download-test"),
                CancelToken::new(),
                |_, _| {},
            ))
            .unwrap_err();
        assert!(matches!(error, Error::UnsafePath(_)));
    }
}
