//! User-scoped GitHub release installer and transactional self-updater.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};

const RELEASE_API: &str = "https://api.github.com/repos/antwny/kelowa/releases/latest";
const ARCHIVE_NAME: &str = "kelowa-linux-x86_64.tar.gz";
const MAX_ARCHIVE_BYTES: u64 = 250 * 1024 * 1024;
const MAX_TEXT_BYTES: u64 = 32 * 1024;

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
}

struct ReleaseFiles {
    version: String,
    archive_url: String,
    checksum_url: String,
}

pub fn update_current() -> Result<String, String> {
    update_current_with_progress_and_cancel(|_, _| {}, || false, "en")
}

/// Checks for a newer stable version without downloading or changing files.
pub fn check_current() -> Result<Option<String>, String> {
    ensure_user_install()?;
    if std::env::consts::ARCH != "x86_64" {
        return Err(format!(
            "The published Linux build currently supports x86_64; this system is {}.",
            std::env::consts::ARCH
        ));
    }
    let release = latest_release()?;
    let current = env!("CARGO_PKG_VERSION");
    match (version_tuple(&release.version), version_tuple(current)) {
        (Some(latest), Some(installed)) if latest > installed => Ok(Some(release.version)),
        (Some(_), Some(_)) => Ok(None),
        _ => Err(format!(
            "Release version {} is not a stable numeric version.",
            release.version
        )),
    }
}

pub fn update_current_with_progress_and_cancel(
    mut progress: impl FnMut(f32, String),
    cancelled: impl Fn() -> bool,
    language: &str,
) -> Result<String, String> {
    check_cancelled(&cancelled)?;
    ensure_user_install()?;
    if std::env::consts::ARCH != "x86_64" {
        return Err(format!(
            "The published Linux build currently supports x86_64; this system is {}.",
            std::env::consts::ARCH
        ));
    }

    progress(
        0.0,
        localized(
            language,
            "Checking latest stable release",
            "Buscando la última versión estable",
            "Buscando a versão estável mais recente",
        ),
    );
    let release = latest_release()?;
    check_cancelled(&cancelled)?;
    let current = env!("CARGO_PKG_VERSION");
    match (version_tuple(&release.version), version_tuple(current)) {
        (Some(latest), Some(installed)) if latest <= installed => {
            return Ok(if language == "pt-BR" {
                format!("O Kelowa já está atualizado (v{current}).")
            } else if language == "es" {
                format!("Kelowa ya está actualizado (v{current}).")
            } else {
                format!("Kelowa is already up to date (v{current}).")
            });
        }
        (Some(_), Some(_)) => {}
        _ => {
            return Err(format!(
                "Release version {} is not a stable numeric version.",
                release.version
            ));
        }
    }

    let temp = tempfile::Builder::new()
        .prefix("kelowa-update-")
        .tempdir()
        .map_err(|e| format!("Cannot create an update staging directory: {e}"))?;
    let checksum_path = temp.path().join("release.sha256");
    let archive_path = temp.path().join(ARCHIVE_NAME);
    progress(
        0.0,
        localized(
            language,
            "Downloading and checking release checksum",
            "Descargando y comprobando la suma del release",
            "Baixando e conferindo a soma de verificação da versão",
        ),
    );
    download_bounded(&release.checksum_url, &checksum_path, MAX_TEXT_BYTES)?;
    check_cancelled(&cancelled)?;
    let checksum_text = fs::read_to_string(&checksum_path)
        .map_err(|e| format!("Cannot read the release checksum: {e}"))?;
    let expected = parse_checksum(&checksum_text, ARCHIVE_NAME)
        .ok_or_else(|| "The release checksum does not match the expected archive.".to_string())?;
    let actual = download_and_hash(
        &release.archive_url,
        &archive_path,
        &cancelled,
        language,
        &mut |fraction, message| {
            progress(fraction * 0.85, message);
        },
    )?;
    if actual != expected {
        return Err(format!(
            "SHA-256 verification failed (expected {expected}, received {actual})."
        ));
    }
    check_cancelled(&cancelled)?;

    let extract_dir = temp.path().join("unpacked");
    progress(
        0.92,
        localized(
            language,
            "Verifying binary and runtime libraries",
            "Comprobando el ejecutable y sus bibliotecas",
            "Verificando o executável e as bibliotecas necessárias",
        ),
    );
    fs::create_dir(&extract_dir).map_err(|e| format!("Cannot create extraction directory: {e}"))?;
    validate_archive(&archive_path)?;
    extract_archive(&archive_path, &extract_dir)?;
    let declared_version = fs::read_to_string(extract_dir.join("VERSION"))
        .map_err(|e| format!("The release archive has no valid VERSION file: {e}"))?;
    if declared_version.trim() != release.version {
        return Err(format!(
            "Release tag v{} does not match the packaged version {}.",
            release.version,
            declared_version.trim()
        ));
    }
    let candidate = extract_dir.join("kelowa");
    validate_candidate(&candidate, &release.version)?;
    check_cancelled(&cancelled)?;
    progress(
        0.97,
        localized(
            language,
            "Replacing Kelowa safely; previous version is backed up",
            "Sustituyendo Kelowa; se conserva la versión anterior",
            "Substituindo o Kelowa e mantendo uma cópia da versão anterior",
        ),
    );
    replace_current_binary(&candidate)?;
    progress(
        1.0,
        localized(
            language,
            "Update installed; restart Kelowa to use the new version",
            "Actualización instalada; reinicia Kelowa para usarla",
            "Atualização instalada. Reinicie o Kelowa para usar a nova versão",
        ),
    );

    Ok(if language == "pt-BR" {
        format!(
            "Kelowa atualizado para a versão {}. Reinicie o aplicativo para usá-la.",
            release.version
        )
    } else if language == "es" {
        format!(
            "Kelowa se actualizó a v{}. Reinicia la aplicación para usarla.",
            release.version
        )
    } else {
        format!(
            "Kelowa was updated to v{}. Restart the application to use it.",
            release.version
        )
    })
}

fn localized(language: &str, en: &str, es: &str, pt_br: &str) -> String {
    match language {
        "es" => es,
        "pt-BR" => pt_br,
        _ => en,
    }
    .to_owned()
}

fn check_cancelled(cancelled: &impl Fn() -> bool) -> Result<(), String> {
    if cancelled() {
        Err("Operation cancelled".into())
    } else {
        Ok(())
    }
}

fn latest_release() -> Result<ReleaseFiles, String> {
    let response = request(RELEASE_API)?;
    let status = response.status().as_u16();
    if status == 404 {
        return Err("Kelowa has no published stable release yet.".into());
    }
    if !(200..300).contains(&status) {
        return Err(format!(
            "GitHub returned HTTP {status} while checking releases."
        ));
    }
    let mut reader = response.into_body().into_reader().take(MAX_TEXT_BYTES + 1);
    let mut json = Vec::new();
    reader
        .read_to_end(&mut json)
        .map_err(|e| format!("Cannot read GitHub release metadata: {e}"))?;
    if json.len() as u64 > MAX_TEXT_BYTES {
        return Err("GitHub release metadata is unexpectedly large.".into());
    }
    let release: Release = serde_json::from_slice(&json)
        .map_err(|e| format!("GitHub returned invalid release metadata: {e}"))?;
    if release.draft || release.prerelease {
        return Err("GitHub did not return a stable release.".into());
    }
    let version = release
        .tag_name
        .strip_prefix('v')
        .unwrap_or(&release.tag_name)
        .to_string();
    if version_tuple(&version).is_none() {
        return Err(format!(
            "Unsupported stable release tag: {}",
            release.tag_name
        ));
    }
    let archive = release
        .assets
        .iter()
        .find(|asset| asset.name == ARCHIVE_NAME)
        .ok_or_else(|| format!("Release v{version} does not include {ARCHIVE_NAME}."))?;
    let checksum_name = format!("{ARCHIVE_NAME}.sha256");
    let checksum = release
        .assets
        .iter()
        .find(|asset| asset.name == checksum_name)
        .ok_or_else(|| format!("Release v{version} does not include {checksum_name}."))?;
    validate_release_url(&archive.browser_download_url, false)?;
    validate_release_url(&checksum.browser_download_url, false)?;
    Ok(ReleaseFiles {
        version,
        archive_url: archive.browser_download_url.clone(),
        checksum_url: checksum.browser_download_url.clone(),
    })
}

fn request(url: &str) -> Result<ureq::http::Response<ureq::Body>, String> {
    let mut request = ureq::get(url).header("User-Agent", "Kelowa-Updater");
    if url == RELEASE_API {
        request = request.header("Accept", "application/vnd.github+json");
    }
    request
        .config()
        .timeout_global(Some(Duration::from_secs(120)))
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_body(Some(Duration::from_secs(15)))
        .http_status_as_error(false)
        .build()
        .call()
        .map_err(|e| format!("Cannot connect to GitHub: {e}"))
}

fn download_bounded(url: &str, destination: &Path, max_bytes: u64) -> Result<(), String> {
    validate_release_url(url, false)?;
    let response = request(url)?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(format!(
            "GitHub returned HTTP {status} while downloading a checksum."
        ));
    }
    if response
        .body()
        .content_length()
        .is_some_and(|length| length > max_bytes)
    {
        return Err("The checksum file is too large.".into());
    }
    let mut reader = response.into_body().into_reader().take(max_bytes + 1);
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Cannot read checksum: {e}"))?;
    if bytes.len() as u64 > max_bytes {
        return Err("The checksum file is too large.".into());
    }
    fs::write(destination, bytes).map_err(|e| format!("Cannot save checksum: {e}"))
}

fn download_and_hash(
    url: &str,
    destination: &Path,
    cancelled: &impl Fn() -> bool,
    language: &str,
    progress: &mut impl FnMut(f32, String),
) -> Result<String, String> {
    check_cancelled(cancelled)?;
    validate_release_url(url, false)?;
    let response = request(url)?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(format!(
            "GitHub returned HTTP {status} while downloading Kelowa."
        ));
    }
    if response
        .body()
        .content_length()
        .is_some_and(|length| length > MAX_ARCHIVE_BYTES)
    {
        return Err("The release archive exceeds the 250 MiB safety limit.".into());
    }
    let expected_length = response.body().content_length();
    let mut reader = response
        .into_body()
        .into_reader()
        .take(MAX_ARCHIVE_BYTES + 1);
    let mut file =
        File::create(destination).map_err(|e| format!("Cannot stage the update: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut total = 0u64;
    let mut last_update = std::time::Instant::now();
    loop {
        check_cancelled(cancelled)?;
        let count = reader
            .read(&mut buffer)
            .map_err(|e| format!("Download failed: {e}"))?;
        if count == 0 {
            break;
        }
        total += count as u64;
        if total > MAX_ARCHIVE_BYTES {
            return Err("The release archive exceeds the 250 MiB safety limit.".into());
        }
        hasher.update(&buffer[..count]);
        file.write_all(&buffer[..count])
            .map_err(|e| format!("Cannot save the update: {e}"))?;
        if last_update.elapsed() >= Duration::from_millis(120) {
            if let Some(length) = expected_length.filter(|length| *length > 0) {
                progress(
                    (total as f32 / length as f32).clamp(0.0, 1.0),
                    if matches!(language, "es" | "pt-BR") {
                        format!("{total} de {length} bytes")
                    } else {
                        format!("{total} of {length} bytes")
                    },
                );
            }
            last_update = std::time::Instant::now();
        }
    }
    if total == 0 {
        return Err("GitHub returned an empty release archive.".into());
    }
    file.sync_all()
        .map_err(|e| format!("Cannot flush the update archive: {e}"))?;
    progress(
        1.0,
        localized(
            language,
            "Download complete; verifying SHA-256",
            "Descarga completa; comprobando SHA-256",
            "Download concluído. Verificando SHA-256",
        ),
    );
    Ok(format!("{:x}", hasher.finalize()))
}

fn parse_checksum(text: &str, expected_name: &str) -> Option<String> {
    let mut fields = text.split_whitespace();
    let digest = fields.next()?;
    let file_name = fields.next()?.trim_start_matches('*');
    if file_name != expected_name
        || digest.len() != 64
        || !digest.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return None;
    }
    Some(digest.to_ascii_lowercase())
}

fn validate_release_url(url: &str, allow_api: bool) -> Result<(), String> {
    let parsed = ureq::http::Uri::try_from(url).map_err(|e| format!("Invalid GitHub URL: {e}"))?;
    if parsed.scheme_str() != Some("https") {
        return Err("Refusing to download updates without HTTPS.".into());
    }
    let host = parsed.host().unwrap_or_default().to_ascii_lowercase();
    if host == "github.com"
        || host.ends_with(".githubusercontent.com")
        || (allow_api && host == "api.github.com")
    {
        Ok(())
    } else {
        Err(format!("Refusing an update from untrusted host {host}."))
    }
}

fn validate_archive(archive: &Path) -> Result<(), String> {
    let listing = Command::new("tar")
        .args(["-tzf"])
        .arg(archive)
        .output()
        .map_err(|e| format!("The system needs tar to unpack the update: {e}"))?;
    if !listing.status.success() {
        return Err("The downloaded release archive is invalid.".into());
    }
    let allowed = [
        "kelowa",
        "VERSION",
        "io.github.antwny.Kelowa.svg",
        "io.github.antwny.Kelowa.desktop",
        "io.github.antwny.Kelowa.metainfo.xml",
        "io.github.antwny.Kelowa.xml",
    ];
    let names = String::from_utf8_lossy(&listing.stdout);
    let mut found_binary = false;
    let mut found_version = false;
    for name in names.lines() {
        if !allowed.contains(&name) {
            return Err(format!(
                "The release archive contains an unexpected file: {name}"
            ));
        }
        found_binary |= name == "kelowa";
        found_version |= name == "VERSION";
    }
    let details = Command::new("tar")
        .args(["-tvzf"])
        .arg(archive)
        .output()
        .map_err(|e| format!("Cannot inspect release archive entry types: {e}"))?;
    if !details.status.success()
        || String::from_utf8_lossy(&details.stdout)
            .lines()
            .any(|line| !line.starts_with('-'))
    {
        return Err("The release archive contains a non-regular file.".into());
    }
    if !found_binary || !found_version {
        return Err("The release archive is missing its binary or VERSION file.".into());
    }
    Ok(())
}

fn extract_archive(archive: &Path, destination: &Path) -> Result<(), String> {
    let status = Command::new("tar")
        .args(["--extract", "--gzip", "--file"])
        .arg(archive)
        .args(["--directory"])
        .arg(destination)
        .args(["--no-same-owner", "--no-same-permissions"])
        .status()
        .map_err(|e| format!("Cannot extract the release archive: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("Cannot extract the release archive.".into())
    }
}

fn validate_candidate(binary: &Path, expected_version: &str) -> Result<(), String> {
    let mut file =
        File::open(binary).map_err(|e| format!("The release binary cannot be read: {e}"))?;
    let mut header = [0u8; 20];
    file.read_exact(&mut header)
        .map_err(|e| format!("The release binary has an incomplete ELF header: {e}"))?;
    if &header[..4] != b"\x7fELF" || header[4] != 2 {
        return Err("The release does not contain a 64-bit Linux ELF executable.".into());
    }
    let machine = u16::from_le_bytes([header[18], header[19]]);
    if machine != 62 {
        return Err("The release binary is not built for x86_64.".into());
    }
    let dependencies = Command::new("ldd")
        .arg(binary)
        .output()
        .map_err(|e| format!("Cannot inspect GPUI runtime dependencies (ldd): {e}"))?;
    let dependency_report = String::from_utf8_lossy(&dependencies.stdout);
    if !dependencies.status.success() || dependency_report.contains("not found") {
        return Err(format!(
            "This Linux system is missing a GPUI runtime library:\n{}",
            dependency_report.trim()
        ));
    }
    let version = Command::new(binary)
        .arg("--version")
        .output()
        .map_err(|e| format!("The new Kelowa binary cannot start: {e}"))?;
    if !version.status.success()
        || !String::from_utf8_lossy(&version.stdout).contains(expected_version)
    {
        return Err("The new binary failed its version startup check.".into());
    }
    Ok(())
}

fn replace_current_binary(candidate: &Path) -> Result<(), String> {
    let target = std::env::current_exe()
        .map_err(|e| format!("Cannot find the installed Kelowa binary: {e}"))?;
    replace_binary_at(
        candidate,
        &target,
        |binary| matches!(Command::new(binary).arg("--version").output(), Ok(result) if result.status.success()),
    )
}

fn replace_binary_at(
    candidate: &Path,
    target: &Path,
    verify: impl Fn(&Path) -> bool,
) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| "The installed binary has no parent directory.".to_string())?;
    let backup = parent.join("kelowa.previous");
    let mut staged_binary = tempfile::NamedTempFile::new_in(parent)
        .map_err(|e| format!("Cannot stage the new binary beside the installed app: {e}"))?;
    let mut source =
        File::open(candidate).map_err(|e| format!("Cannot open the verified binary: {e}"))?;
    std::io::copy(&mut source, &mut staged_binary)
        .map_err(|e| format!("Cannot copy the verified binary: {e}"))?;
    staged_binary
        .as_file()
        .sync_all()
        .map_err(|e| format!("Cannot flush the new binary: {e}"))?;
    use std::os::unix::fs::PermissionsExt;
    staged_binary
        .as_file()
        .set_permissions(fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("Cannot mark the new binary executable: {e}"))?;

    let mut staged_backup = tempfile::NamedTempFile::new_in(parent)
        .map_err(|e| format!("Cannot stage a rollback copy: {e}"))?;
    let mut old = File::open(target).map_err(|e| format!("Cannot read the current binary: {e}"))?;
    let old_permissions = old
        .metadata()
        .map_err(|e| format!("Cannot inspect the current binary permissions: {e}"))?
        .permissions();
    std::io::copy(&mut old, &mut staged_backup)
        .map_err(|e| format!("Cannot preserve the previous version: {e}"))?;
    staged_backup
        .as_file()
        .set_permissions(old_permissions.clone())
        .map_err(|e| format!("Cannot preserve the previous version permissions: {e}"))?;
    staged_backup
        .as_file()
        .sync_all()
        .map_err(|e| format!("Cannot flush the rollback copy: {e}"))?;
    if backup.exists() {
        fs::remove_file(&backup).map_err(|e| format!("Cannot rotate the previous backup: {e}"))?;
    }
    staged_backup
        .persist(&backup)
        .map_err(|e| format!("Cannot save rollback copy: {}", e.error))?;
    if let Err(error) = staged_binary.persist(target) {
        return Err(format!(
            "Could not replace Kelowa; the current executable is unchanged: {}",
            error.error
        ));
    }
    if let Ok(directory) = File::open(parent) {
        let _ = directory.sync_all();
    }

    if !verify(target) {
        let rollback = tempfile::NamedTempFile::new_in(parent)
            .map_err(|e| format!("Update verification failed and rollback staging failed: {e}"))?;
        fs::copy(&backup, rollback.path())
            .map_err(|e| format!("Update verification failed and rollback copy failed: {e}"))?;
        rollback
            .as_file()
            .set_permissions(old_permissions)
            .map_err(|e| {
                format!(
                    "Update verification failed and rollback permissions could not be restored: {e}"
                )
            })?;
        rollback.persist(target).map_err(|e| {
            format!(
                "Update verification failed and rollback could not be restored: {}",
                e.error
            )
        })?;
        return Err(
            "The updated executable did not start; the previous version was restored.".into(),
        );
    }
    Ok(())
}

fn version_tuple(version: &str) -> Option<(u64, u64, u64)> {
    let mut parts = version.split('.');
    let result = (
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    );
    if parts.next().is_some() {
        return None;
    }
    Some(result)
}

fn ensure_user_install() -> Result<PathBuf, String> {
    #[cfg(unix)]
    if rustix::process::geteuid().is_root() {
        return Err("Run Kelowa as your desktop user; the self-updater never uses root.".into());
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is not set; user installation cannot be located.".to_string())?
        .canonicalize()
        .map_err(|e| format!("Cannot resolve the home directory: {e}"))?;
    let binary = std::env::current_exe()
        .map_err(|e| format!("Cannot locate Kelowa: {e}"))?
        .canonicalize()
        .map_err(|e| format!("Cannot resolve the installed binary: {e}"))?;
    if !binary.starts_with(&home) {
        return Err(format!(
            "Kelowa is installed outside your home directory ({}). Update it with that package manager, or reinstall with the user installer.",
            binary.display()
        ));
    }
    let metadata = fs::symlink_metadata(&binary)
        .map_err(|e| format!("Cannot inspect the installed binary: {e}"))?;
    if !metadata.file_type().is_file() {
        return Err("Refusing to replace a symlink or non-regular Kelowa executable.".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let uid = rustix::process::geteuid().as_raw();
        let parent = binary.parent().unwrap();
        let parent_metadata = fs::metadata(parent)
            .map_err(|e| format!("Cannot inspect installation directory: {e}"))?;
        if parent_metadata.uid() != uid
            || metadata.uid() != uid
            || parent_metadata.mode() & 0o200 == 0
        {
            return Err("Kelowa's installation directory is not writable and owned by this user. Package-managed installations must update through their package manager.".into());
        }
    }
    Ok(binary)
}

fn uninstall_files(binary: &Path) -> Result<(), String> {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .ok_or_else(|| "Cannot locate the user data directory.".to_string())?;
    let files = [
        binary.to_path_buf(),
        binary.parent().unwrap().join("kelowa.previous"),
        data_home.join("applications/io.github.antwny.Kelowa.desktop"),
        data_home.join("icons/hicolor/scalable/apps/io.github.antwny.Kelowa.svg"),
        data_home.join("metainfo/io.github.antwny.Kelowa.metainfo.xml"),
        data_home.join("mime/packages/io.github.antwny.Kelowa.xml"),
    ];
    for path in files {
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("Cannot remove {}: {error}", path.display())),
        }
    }
    Ok(())
}

pub fn uninstall_current() -> Result<(), String> {
    let binary = ensure_user_install()?;
    uninstall_files(&binary)?;
    println!("Kelowa was removed. Your settings, catalog, downloads and cache were kept.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{parse_checksum, replace_binary_at, version_tuple};
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn checksum_must_name_the_expected_asset() {
        assert!(
            parse_checksum(
                &format!("{}  kelowa-linux-x86_64.tar.gz", "a".repeat(64)),
                "kelowa-linux-x86_64.tar.gz"
            )
            .is_some()
        );
        assert!(
            parse_checksum(
                &format!("{}  other.tar.gz", "a".repeat(64)),
                "kelowa-linux-x86_64.tar.gz"
            )
            .is_none()
        );
    }

    #[test]
    fn only_plain_stable_versions_are_accepted() {
        assert_eq!(version_tuple("0.2.3"), Some((0, 2, 3)));
        assert!(version_tuple("0.2.3-rc1").is_none());
        assert!(version_tuple("0.2").is_none());
    }

    #[test]
    fn failed_update_restores_executable_binary() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("kelowa");
        let candidate = dir.path().join("candidate");
        std::fs::write(&target, b"previous binary").unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(&candidate, b"bad new binary").unwrap();

        assert!(replace_binary_at(&candidate, &target, |_| false).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"previous binary");
        assert_eq!(
            std::fs::metadata(&target).unwrap().permissions().mode() & 0o777,
            0o755
        );
        assert_eq!(
            std::fs::read(dir.path().join("kelowa.previous")).unwrap(),
            b"previous binary"
        );
        assert_eq!(
            std::fs::metadata(dir.path().join("kelowa.previous"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o755
        );
    }
}
