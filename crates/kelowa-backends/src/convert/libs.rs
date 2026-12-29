use std::collections::{BTreeSet, HashSet};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use kelowa_core::{Error, Result};

use crate::{CancelToken, runner::CommandSpec};

const BUNDLE: &str = "usr/lib/kelowa-bundle";

// Match class, byte order and e_machine against the running backend.
fn elf(path: &Path) -> Option<([u8; 4], u16)> {
    let mut h = [0; 20];
    File::open(path).ok()?.read_exact(&mut h).ok()?;
    (&h[..4] == b"\x7fELF").then(|| {
        (
            [h[4], h[5], h[18], h[19]],
            u16::from_ne_bytes([h[16], h[17]]),
        )
    })
}

fn system(name: &str) -> bool {
    matches!(
        name.split(".so").next().unwrap_or_default(),
        "libc"
            | "libm"
            | "libpthread"
            | "libdl"
            | "librt"
            | "libresolv"
            | "libutil"
            | "libanl"
            | "libmvec"
            | "libBrokenLocale"
            | "libthread_db"
            | "libGL"
            | "libGLX"
            | "libGLdispatch"
            | "libOpenGL"
            | "libEGL"
            | "libGLESv1_CM"
            | "libGLESv2"
            | "libvulkan"
            | "libOpenCL"
            | "libcuda"
            | "libgbm"
            | "libdrm"
            | "libva"
            | "libvdpau"
    ) || [
        "ld-",
        "ld64.",
        "libnss_",
        "linux-vdso",
        "libnvidia",
        "libdrm_",
        "libGLX_",
        "libEGL_",
        "libvulkan_",
        "libva-",
    ]
    .iter()
    .any(|p| name.starts_with(p))
}

#[derive(Default)]
struct Dynamic {
    needed: Vec<String>,
    soname: Option<String>,
}

impl Dynamic {
    fn parse(&mut self, line: &str) {
        let mut fields = line.split_whitespace();
        let Some(tag) = fields.nth(1) else { return };
        let Some((_, name)) = line.split_once('[') else {
            return;
        };
        let Some(name) = name.trim_end().strip_suffix(']') else {
            return;
        };
        match tag {
            "(NEEDED)" => self.needed.push(name.into()),
            "(SONAME)" => self.soname = Some(name.into()),
            _ => {}
        }
    }
}

async fn inspect(path: &Path, cancel: &CancelToken) -> Result<Dynamic> {
    let mut info = Dynamic::default();
    CommandSpec::new(super::tool("readelf", "binutils")?)
        .args([
            "-d",
            "--",
            path.to_str()
                .ok_or_else(|| Error::UnsafePath(path.display().to_string()))?,
        ])
        .stream(cancel, |line| info.parse(line))
        .await?
        .require_success("readelf")?;
    Ok(info)
}

fn copy_new(root: &Path, source: &Path, name: &str) -> Result<()> {
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::MetadataExt;

    // Pin each checked directory while creating the next component.
    let mut parent = File::open(root).map_err(|e| Error::io(root, e))?;
    for component in BUNDLE.split('/') {
        let dir = PathBuf::from(format!("/proc/self/fd/{}/{component}", parent.as_raw_fd()));
        match fs::create_dir(&dir) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(Error::io(&dir, e)),
            Ok(()) => {}
        }
        let before = dir.symlink_metadata().map_err(|e| Error::io(&dir, e))?;
        if !before.is_dir() {
            return Err(Error::UnsafePath(root.join(BUNDLE).display().to_string()));
        }
        parent = File::open(&dir).map_err(|e| Error::io(&dir, e))?;
        let after = parent.metadata().map_err(|e| Error::io(&dir, e))?;
        if (before.dev(), before.ino()) != (after.dev(), after.ino()) {
            return Err(Error::UnsafePath(root.join(BUNDLE).display().to_string()));
        }
    }
    let dest = PathBuf::from(format!("/proc/self/fd/{}", parent.as_raw_fd())).join(name);
    let mut input = File::open(source).map_err(|e| Error::io(source, e))?;
    let mut output = File::create_new(&dest).map_err(|e| Error::io(&dest, e))?;
    io::copy(&mut input, &mut output).map_err(|e| Error::io(dest, e))?;
    Ok(())
}

fn brew_dirs() -> Vec<PathBuf> {
    let prefix = super::brew_prefix();
    let mut dirs: Vec<_> =
        std::env::split_paths(&std::env::var_os("KELOWA_APPIMAGE_LIB_DIRS").unwrap_or_default())
            .filter(|dir| dir.is_absolute())
            .collect();
    dirs.push(prefix.join("lib"));
    let opt_start = dirs.len();
    dirs.extend(
        fs::read_dir(prefix.join("opt"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path().join("lib"))
            .filter(|p| p.is_dir()),
    );
    dirs[opt_start..].sort();
    dirs
}

pub(super) async fn bundle(
    appdir: &Path,
    executable: &Path,
    cancel: &CancelToken,
) -> Result<usize> {
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    if appdir.is_symlink() {
        return Err(Error::UnsafePath(appdir.display().to_string()));
    }
    let root = appdir.canonicalize().map_err(|e| Error::io(appdir, e))?;
    let exe = root
        .join(executable.strip_prefix(appdir).unwrap_or(executable))
        .canonicalize()
        .map_err(|e| Error::io(executable, e))?;
    if !exe.starts_with(&root) || !exe.is_file() {
        return Err(Error::UnsafePath(exe.display().to_string()));
    }
    let Some((abi, _)) = elf(&exe) else {
        return Ok(0);
    }; // Script launcher.
    if elf(Path::new("/proc/self/exe")).map(|x| x.0) != Some(abi) {
        return Err(Error::Unsupported(
            "Cannot bundle foreign ELF libraries".into(),
        ));
    }
    let mut pending = inspect(&exe, cancel).await?.needed;
    // dlopen() dependencies are not part of DT_NEEDED. Accept explicit
    // SONAMEs only, using the same checks as for normal dependencies.
    if let Ok(extra) = std::env::var("KELOWA_APPIMAGE_EXTRA_LIBS") {
        pending.extend(
            extra
                .split(':')
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
        );
    }
    let mut seen = HashSet::new();
    let mut missing = BTreeSet::new();
    let mut count = 0;
    let multi = format!("{}-linux-gnu", std::env::consts::ARCH);
    let host = ["/usr/lib", "/lib", "/usr/lib64", "/lib64", "/usr/local/lib"]
        .map(PathBuf::from)
        .into_iter()
        .flat_map(|p| [p.join(&multi), p])
        .collect::<Vec<_>>();
    let mut package = vec![
        root.join(BUNDLE),
        root.join("usr/lib"),
        root.join("usr/lib64"),
        root.join("usr/lib").join(&multi),
        root.join("lib"),
        root.join("lib64"),
    ];
    let visible = package.len();
    let mut walk = vec![root.clone()];
    while let Some(dir) = walk.pop() {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        for entry in fs::read_dir(&dir)
            .map_err(|e| Error::io(&dir, e))?
            .flatten()
        {
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                walk.push(entry.path());
            }
        }
        package.push(dir);
    }
    package[visible..].sort();
    let mut brew = None;
    let compatible = |p: &Path| p.is_file() && elf(p) == Some((abi, 3)); // ET_DYN
    'resolve: while let Some(name) = pending.pop() {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        if Path::new(&name).file_name() != Some(std::ffi::OsStr::new(&name)) || name.contains('/') {
            return Err(Error::UnsafePath(name));
        }
        if system(&name) || !seen.insert(name.clone()) {
            continue;
        }
        for (index, dir) in package.iter().enumerate() {
            let path = dir.join(&name);
            if !path.exists() {
                continue;
            }
            let Ok(real) = path.canonicalize() else {
                continue;
            };
            if !real.starts_with(&root) || !compatible(&real) {
                continue;
            }
            let info = inspect(&real, cancel).await?;
            if info.soname.as_ref().is_some_and(|s| s != &name) {
                continue;
            }
            if index >= visible {
                copy_new(&root, &real, &name)?;
                count += 1;
            }
            pending.extend(info.needed);
            continue 'resolve;
        }
        if host.iter().any(|dir| compatible(&dir.join(&name))) {
            continue;
        }
        for dir in brew.get_or_insert_with(brew_dirs).iter() {
            let path = dir.join(&name);
            if !compatible(&path) {
                continue;
            }
            let info = inspect(&path, cancel).await?;
            if info.soname.as_ref() != Some(&name) {
                continue;
            }
            copy_new(&root, &path, &name)?;
            count += 1;
            pending.extend(info.needed);
            continue 'resolve;
        }
        missing.insert(name);
    }
    if !missing.is_empty() {
        return Err(Error::Verification(format!(
            "Missing shared libraries: {}",
            missing.into_iter().collect::<Vec<_>>().join(", ")
        )));
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dynamic_tags_and_exclusions() {
        let mut info = Dynamic::default();
        info.parse(" 0x001 (NEEDED) Shared library: [libfoo.so.2]");
        info.parse(" 0x00e (SONAME) Library soname: [libbar.so.1]");
        info.parse(" 0x01d (RUNPATH) Library runpath: [/tmp]");
        assert_eq!(info.needed, ["libfoo.so.2"]);
        assert_eq!(info.soname.as_deref(), Some("libbar.so.1"));
        assert!(system("ld-linux-x86-64.so.2") && system("libc.so.6") && system("libGL.so.1"));
        assert!(!system("libcurl.so.4"));
    }

    #[cfg(unix)]
    #[test]
    fn refuses_redirected_or_existing_destinations() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let src = outside.path().join("source");
        fs::write(&src, b"original").unwrap();
        let link = root.path().join("usr");
        std::os::unix::fs::symlink(outside.path(), &link).unwrap();
        assert!(copy_new(root.path(), &src, "foo").is_err());
        assert!(!outside.path().join("lib").exists());
        fs::remove_file(link).unwrap();
        copy_new(root.path(), &src, "foo").unwrap();
        fs::write(&src, b"changed").unwrap();
        assert!(copy_new(root.path(), &src, "foo").is_err());
        assert_eq!(
            fs::read(root.path().join(BUNDLE).join("foo")).unwrap(),
            b"original"
        );
    }
}
