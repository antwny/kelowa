use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    time::Duration,
};

use crate::{CancelToken, CommandSpec};
use kelowa_core::{Error, Result};

fn unsupported(reason: &str) -> Error {
    Error::Unsupported(reason.into())
}

fn unsafe_path(path: &Path) -> Error {
    Error::UnsafePath(path.display().to_string())
}

fn check(cancel: &CancelToken) -> Result<()> {
    if cancel.is_cancelled() {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

const MAX_EXPANDED_SIZE: u64 = 8 * 1024 * 1024 * 1024;

async fn check_expanded_size(tool: &str, archive: &Path, cancel: &CancelToken) -> Result<()> {
    check(cancel)?;
    let path = archive.to_str().ok_or_else(|| unsafe_path(archive))?;
    let mut total = 0u64;
    let mut valid = true;
    let mut entries = 0u64;
    let listing = CommandSpec::new(tool)
        .env("LC_ALL", "C")
        .args(["--numeric-owner", "-tvf", path])
        .timeout(Duration::from_secs(120))
        .output();
    // Unlike progress streaming, bounded capture rejects incomplete listings.
    let output = tokio::select! {
        result = listing => result?.require_success("bsdtar")?,
        _ = cancel.cancelled() => return Err(Error::Cancelled),
    };
    for line in output.stdout.lines() {
        entries += 1;
        let size = line
            .split_whitespace()
            .nth(4)
            .and_then(|value| value.parse::<u64>().ok());
        match size {
            Some(size) => total = total.saturating_add(size),
            None => valid = false,
        }
    }
    if !valid || entries > 200_000 {
        return Err(unsupported("Could not verify the package contents safely"));
    }
    if total > MAX_EXPANDED_SIZE {
        return Err(Error::Verification(format!(
            "Package would expand beyond the {} limit",
            kelowa_core::util::human_bytes(MAX_EXPANDED_SIZE)
        )));
    }
    Ok(())
}

async fn extract(
    tool: &str,
    source: &Path,
    dir: &Path,
    members: &[&str],
    cancel: &CancelToken,
) -> Result<()> {
    check(cancel)?;
    // Keep libarchive's default traversal and symlink protections (never -P).
    CommandSpec::new(tool)
        .args([
            "-xf",
            source.to_str().ok_or_else(|| unsafe_path(source))?,
            "--no-same-owner",
            "--no-same-permissions",
            "--no-acls",
            "--no-xattrs",
            "--no-fflags",
            "--",
        ])
        .args(members.iter().copied())
        .cwd(dir)
        .timeout(Duration::from_secs(180))
        .stream(cancel, |_| {})
        .await?
        .require_success("bsdtar")?;
    check(cancel)
}

pub(super) async fn prepare(source: &Path, appdir: &Path, cancel: &CancelToken) -> Result<PathBuf> {
    check(cancel)?;
    let root = appdir.canonicalize().map_err(|e| Error::io(appdir, e))?;
    let source = source.canonicalize().map_err(|e| Error::io(source, e))?;
    let tool = super::tool("bsdtar", "libarchive")?;
    let mut magic = [0; 8];
    if !source.is_file() {
        return Err(unsafe_path(&source));
    }
    fs::File::open(&source)
        .and_then(|mut f| f.read_exact(&mut magic))
        .map_err(|e| Error::io(&source, e))?;
    let extension = source
        .extension()
        .and_then(|x| x.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("deb") if &magic == b"!<arch>\n" => {
            // Only unpack the data member; never stage control files or run scripts.
            let tmp = tempfile::tempdir_in(root.parent().ok_or_else(|| unsafe_path(&root))?)
                .map_err(|e| Error::io(&root, e))?;
            extract(&tool, &source, tmp.path(), &["data.tar*"], cancel).await?;
            let members = children(tmp.path())?;
            let [data] = members.as_slice() else {
                return Err(unsupported("Expected one Debian data.tar payload"));
            };
            if !matches!(
                data.file_name().and_then(|s| s.to_str()),
                Some(
                    "data.tar"
                        | "data.tar.gz"
                        | "data.tar.xz"
                        | "data.tar.zst"
                        | "data.tar.bz2"
                        | "data.tar.lzma"
                )
            ) || data.is_symlink()
                || !data.is_file()
            {
                return Err(unsupported("Unsupported Debian data archive"));
            }
            check_expanded_size(&tool, data, cancel).await?;
            extract(&tool, data, &root, &[], cancel).await?;
        }
        Some("rpm") if magic.starts_with(b"\xed\xab\xee\xdb") => {
            check_expanded_size(&tool, &source, cancel).await?;
            extract(&tool, &source, &root, &[], cancel).await?;
        }
        _ => return Err(unsupported("Expected a local .deb or .rpm package")),
    }
    stage(&root, cancel)
}

fn children(dir: &Path) -> Result<Vec<PathBuf>> {
    fs::read_dir(dir)
        .map_err(|e| Error::io(dir, e))?
        .map(|entry| entry.map(|e| e.path()).map_err(|e| Error::io(dir, e)))
        .collect()
}

fn stage(root: &Path, cancel: &CancelToken) -> Result<PathBuf> {
    let mut dirs = vec![root.to_owned()];
    let mut desktops = Vec::new();
    let mut icons = Vec::new();
    let mut expanded = 0u64;
    while let Some(dir) = dirs.pop() {
        for p in children(&dir)? {
            check(cancel)?;
            let meta = p.symlink_metadata().map_err(|e| Error::io(&p, e))?;
            if meta.is_file() {
                expanded = expanded.saturating_add(meta.len());
                if expanded > MAX_EXPANDED_SIZE {
                    return Err(Error::Verification(format!(
                        "Package expands beyond the {} limit",
                        kelowa_core::util::human_bytes(MAX_EXPANDED_SIZE)
                    )));
                }
            }
            if dir == root
                && (p.ends_with("AppRun")
                    || p.ends_with(".DirIcon")
                    || p.extension().is_some_and(|x| x == "desktop"))
            {
                return Err(unsafe_path(&p));
            }
            if meta.is_dir() {
                dirs.push(p);
                continue;
            }
            if meta.is_symlink() {
                if fs::read_link(&p)
                    .map_err(|e| Error::io(&p, e))?
                    .is_absolute()
                    || !p
                        .canonicalize()
                        .is_ok_and(|target| target.starts_with(root))
                {
                    return Err(unsafe_path(&p));
                }
            } else if !meta.is_file() || meta.permissions().mode() & 0o6000 != 0 {
                return Err(unsafe_path(&p));
            }
            match p.extension().and_then(|x| x.to_str()) {
                Some("desktop") if dir == root.join("usr/share/applications") => desktops.push(p),
                Some("png" | "svg") => icons.push(p),
                _ => {}
            }
        }
    }
    let [desktop] = desktops.as_slice() else {
        return Err(unsupported(
            "Expected one launcher in /usr/share/applications",
        ));
    };
    if !desktop.is_file() || desktop.metadata().map_err(|e| Error::io(desktop, e))?.len() > 262144 {
        return Err(unsupported("Invalid desktop launcher"));
    }
    let text = fs::read_to_string(desktop).map_err(|e| Error::io(desktop, e))?;
    let fields: Vec<_> = text
        .lines()
        .map(str::trim)
        .skip_while(|l| *l != "[Desktop Entry]")
        .skip(1)
        .take_while(|l| !l.starts_with('['))
        .filter_map(|l| l.split_once('='))
        .collect();
    let field = |key: &str| {
        let mut values = fields
            .iter()
            .filter(|(k, _)| *k == key)
            .map(|(_, v)| v.trim());
        match (values.next(), values.next()) {
            (Some(v), None) if !v.is_empty() && !v.contains(char::is_control) => Ok(v),
            _ => Err(unsupported(&format!("Expected one desktop {key} value"))),
        }
    };
    if field("Type")? != "Application"
        || fields
            .iter()
            .any(|(k, v)| *k == "Path" || (*k == "Terminal" && *v == "true"))
    {
        return Err(unsupported("Expected a graphical application launcher"));
    }
    let name = field("Name")?;
    let mut args = field("Exec")?.split_ascii_whitespace();
    let cmd = args.next().unwrap_or_default();
    let arg = args.next().unwrap_or("");
    if !matches!(arg, "" | "%u" | "%U" | "%f" | "%F")
        || args.next().is_some()
        || !simple(cmd)
        || (cmd.contains('/') && !cmd.starts_with("/usr/bin/") && !cmd.starts_with("/opt/"))
    {
        return Err(unsupported(
            "Expected a simple Exec command in /usr/bin or /opt",
        ));
    }
    let bin = if let Some(rel) = cmd.strip_prefix('/') {
        root.join(rel)
    } else {
        root.join("usr/bin").join(cmd)
    };
    let exe = bin.canonicalize().map_err(|e| Error::io(&bin, e))?;
    if !exe.starts_with(root) {
        return Err(unsafe_path(&exe));
    }
    native_elf(&exe)?;

    let icon = field("Icon")?;
    if !simple(icon) {
        return Err(unsupported("Unsupported icon path"));
    }
    icons.sort();
    let image = icons
        .iter()
        .filter(|p| {
            if let Some(rel) = icon.strip_prefix('/') {
                **p == root.join(rel)
            } else {
                p.file_name().is_some_and(|x| x == icon) || p.file_stem().is_some_and(|x| x == icon)
            }
        })
        .filter_map(|p| {
            p.metadata()
                .ok()
                .filter(|m| m.is_file() && (1..=4 * 1024 * 1024).contains(&m.len()))
                .map(|m| (p, m.len()))
        })
        .max_by_key(|(p, len)| (p.extension().is_some_and(|x| x == "svg"), *len))
        .map(|(p, _)| p)
        .ok_or_else(|| unsupported("No matching PNG or SVG application icon"))?;
    let id = desktop
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| simple(s) && !s.starts_with(['.', '-']))
        .ok_or_else(|| unsupported("Invalid desktop file name"))?;
    let target = PathBuf::from(format!(
        "{id}.{}",
        image.extension().unwrap().to_string_lossy()
    ));
    let mut output = fs::File::create_new(root.join(&target)).map_err(|e| Error::io(&target, e))?;
    std::io::copy(
        &mut fs::File::open(image).map_err(|e| Error::io(image, e))?,
        &mut output,
    )
    .map_err(|e| Error::io(&target, e))?;
    symlink(&target, root.join(".DirIcon")).map_err(|e| Error::io(root, e))?;
    let launcher = root.join(format!("{id}.desktop"));
    fs::File::create_new(&launcher).and_then(|mut f| writeln!(f,
        "[Desktop Entry]\nType=Application\nName={name}\nExec={}\nIcon={id}\nCategories=Utility;\nTerminal=false",
        format!("AppRun {arg}").trim_end())).map_err(|e| Error::io(&launcher,e))?;
    if matches!(arg, "%u" | "%U")
        && let Ok(mime) = field("MimeType")
        && let Some(handler) = kelowa_desktop::entry::LoginHandler::declared(name, mime)
    {
        let mut file = fs::OpenOptions::new()
            .append(true)
            .open(&launcher)
            .map_err(|e| Error::io(&launcher, e))?;
        writeln!(file, "MimeType={};", handler.mime()).map_err(|e| Error::io(&launcher, e))?;
    }
    check(cancel)?;
    Ok(exe)
}

fn simple(s: &str) -> bool {
    s.strip_prefix('/').unwrap_or(s).split('/').all(|part| {
        !matches!(part, "" | "." | "..")
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.+-".contains(&b))
    })
}

fn native_elf(path: &Path) -> Result<()> {
    let mut host = [0; 20];
    fs::File::open("/proc/self/exe")
        .and_then(|mut f| f.read_exact(&mut host))
        .map_err(|e| Error::io("/proc/self/exe", e))?;
    let mut h = [0; 52];
    let meta = path.metadata().map_err(|e| Error::io(path, e))?;
    if !meta.is_file()
        || meta.permissions().mode() & 0o111 == 0
        || fs::File::open(path)
            .and_then(|mut f| f.read_exact(&mut h))
            .is_err()
        || h[..7] != host[..7]
        || h[18..20] != host[18..20]
        || !matches!(u16::from_ne_bytes([h[16], h[17]]), 2 | 3)
        || h[24..24 + size_of::<usize>()].iter().all(|b| *b == 0)
    {
        return Err(unsupported(
            "Launcher must point to a native executable ELF binary",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn rejects_oversized_or_incomplete_listings() {
        let tmp = tempfile::tempdir().unwrap();
        let tool = tmp.path().join("listing");
        for line in ["-rw-r--r-- 0 0 0 8589934593 Dec 1 00:00 file", "invalid"] {
            fs::write(&tool, format!("#!/bin/sh\necho '{line}'\n")).unwrap();
            fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
            assert!(
                check_expanded_size(tool.to_str().unwrap(), tmp.path(), &CancelToken::new())
                    .await
                    .is_err()
            );
        }
    }

    #[test]
    fn normalizes_launcher_and_resolves_internal_link() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        for dir in ["usr/share/applications", "usr/bin", "opt/demo"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        let exe = root.join("opt/demo/app");
        fs::copy("/bin/true", &exe).unwrap();
        symlink("../../opt/demo/app", root.join("usr/bin/demo")).unwrap();
        fs::write(root.join("opt/demo/demo.svg"), "<svg/>").unwrap();
        fs::write(
            root.join("usr/share/applications/demo.desktop"),
            "[Desktop Entry]\nType=Application\nName=Claude\nExec=/usr/bin/demo %U\nIcon=demo\nMimeType=x-scheme-handler/claude;x-scheme-handler/https;\n",
        )
        .unwrap();
        assert_eq!(stage(&root, &CancelToken::new()).unwrap(), exe);
        assert_eq!(fs::read_to_string(root.join(".DirIcon")).unwrap(), "<svg/>");
        assert!(
            fs::read_to_string(root.join("demo.desktop"))
                .unwrap()
                .contains("Exec=AppRun %U\n")
        );
        assert!(!root.join("AppRun").exists());
        let text = fs::read_to_string(root.join("demo.desktop")).unwrap();
        assert!(text.contains("MimeType=x-scheme-handler/claude;\n"));
        assert!(!text.contains("https"));
    }

    #[test]
    fn rejects_escaping_links_and_special_files() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("link");
        symlink("..", &path).unwrap();
        assert!(matches!(
            stage(tmp.path(), &CancelToken::new()),
            Err(Error::UnsafePath(_))
        ));
        fs::remove_file(&path).unwrap();
        let _socket = std::os::unix::net::UnixListener::bind(path).unwrap();
        assert!(matches!(
            stage(tmp.path(), &CancelToken::new()),
            Err(Error::UnsafePath(_))
        ));
    }

    #[test]
    fn rejects_foreign_machine() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("foreign");
        let mut bytes = fs::read("/bin/true").unwrap();
        bytes[18] ^= 1;
        fs::write(&path, bytes).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(native_elf(&path).is_err());
    }
}
