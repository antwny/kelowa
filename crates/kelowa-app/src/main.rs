//! Kelowa Store application entry point.
//!
//! The UI runs on the GPUI main thread. Package management, catalog parsing
//! and network access run on a dedicated Tokio runtime; the two sides only
//! exchange messages over an async channel.

mod app;
mod featured;
mod pages;
mod pt_br;
mod services;
mod translation;
mod ui;
mod updater;

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use gpui_kit::{
    App, AppContext, Bounds, Styled, TitlebarOptions, WindowBackgroundAppearance, WindowBounds,
    WindowDecorations, WindowOptions, application, point, px, size,
};
use kelowa_backends::github::GitHubClient;
use kelowa_core::{Paths, Settings};
use kelowa_database::Database;

use crate::app::KelowaApp;
use crate::services::{AppEvent, Services, event_channel};

#[cfg(unix)]
fn forward_local_files(socket: &Path, files: &[std::path::PathBuf]) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    for file in files {
        let path = file.as_os_str().as_bytes();
        if path.is_empty() || path.len() > 4096 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "file path is too long",
            ));
        }
        let mut stream = std::os::unix::net::UnixStream::connect(socket)?;
        stream.write_all(path)?;
    }
    Ok(())
}

#[cfg(unix)]
fn listen_for_local_files(socket: &Path, tx: async_channel::Sender<AppEvent>) -> io::Result<()> {
    use std::os::unix::ffi::OsStringExt;
    use std::os::unix::fs::{FileTypeExt, PermissionsExt};
    if let Ok(metadata) = std::fs::symlink_metadata(socket) {
        if !metadata.file_type().is_socket() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "instance socket path is occupied",
            ));
        }
        std::fs::remove_file(socket)?;
    }
    let listener = std::os::unix::net::UnixListener::bind(socket)?;
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600))?;
    std::thread::spawn(move || {
        for connection in listener.incoming() {
            let Ok(stream) = connection else { continue };
            let mut bytes = Vec::new();
            if stream.take(4097).read_to_end(&mut bytes).is_err()
                || bytes.is_empty()
                || bytes.len() > 4096
            {
                continue;
            }
            let path = std::path::PathBuf::from(std::ffi::OsString::from_vec(bytes));
            let _ = tx.send_blocking(AppEvent::OpenLocalFile(path));
        }
    });
    Ok(())
}

/// Turns log-out, shutdown and Ctrl+C into a controlled exit: the active
/// package transaction is cancelled (its whole process group is stopped) and
/// the window closes only after it settles.
fn install_shutdown_signals(services: Arc<Services>, tx: async_channel::Sender<AppEvent>) {
    #[cfg(unix)]
    services.runtime.clone().spawn(async move {
        use tokio::signal::unix::{SignalKind, signal};
        let (Ok(mut terminate), Ok(mut hangup), Ok(mut interrupt)) = (
            signal(SignalKind::terminate()),
            signal(SignalKind::hangup()),
            signal(SignalKind::interrupt()),
        ) else {
            return;
        };
        tokio::select! {
            _ = terminate.recv() => {}
            _ = hangup.recv() => {}
            _ = interrupt.recv() => {}
        }
        services.shutdown_operations(Duration::from_secs(15)).await;
        let _ = tx.send(AppEvent::QuitRequested).await;
        // Hard fallback if the UI loop does not exit on its own.
        tokio::time::sleep(Duration::from_secs(5)).await;
        std::process::exit(0);
    });
}

/// The Tokio runtime lives for the whole process. It owns its own worker
/// threads, so blocking package-manager calls never touch the UI thread.
fn runtime() -> tokio::runtime::Handle {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(3)
                .thread_name("kelowa-worker")
                .enable_all()
                .build()
                .expect("create the Kelowa worker runtime")
        })
        .handle()
        .clone()
}

/// Holds an OS advisory lock for the lifetime of the GUI process. The lock
/// file is intentionally persistent; the kernel releases the lock on exit.
fn acquire_single_instance(lock_path: &Path) -> io::Result<Option<File>> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(lock_path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(error)) => Err(error),
    }
}

/// Catches an older Kelowa process that started before it acquired the lock.
/// This matters when replacing the binary while the previous window remains
/// open: its `/proc/<pid>/exe` path points to the deleted old inode.
#[cfg(target_os = "linux")]
fn existing_instance_running(executable: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;

    let uid = rustix::process::geteuid().as_raw();
    let current_pid = std::process::id().to_string();
    let Ok(processes) = std::fs::read_dir("/proc") else {
        return false;
    };
    for process in processes.flatten() {
        let pid = process.file_name();
        let pid = pid.to_string_lossy();
        if pid == current_pid || !pid.chars().all(|ch| ch.is_ascii_digit()) {
            continue;
        }
        let Ok(metadata) = process.metadata() else {
            continue;
        };
        if metadata.uid() != uid {
            continue;
        }
        let Ok(running_executable) = std::fs::read_link(process.path().join("exe")) else {
            continue;
        };
        let running_executable = running_executable.to_string_lossy();
        let Some(running_executable) = running_executable.strip_suffix(" (deleted)") else {
            continue;
        };
        if Path::new(running_executable) == executable {
            return true;
        }
    }
    false
}

#[cfg(not(target_os = "linux"))]
fn existing_instance_running(_executable: &Path) -> bool {
    false
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    let first = args.next();
    let mut local_files = Vec::new();
    match first.as_deref().and_then(std::ffi::OsStr::to_str) {
        Some("--version" | "-V") => {
            println!("Kelowa {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Some("--convert-appimage") => {
            let (Some(source), None) = (args.next(), args.next()) else {
                eprintln!("Usage: kelowa --convert-appimage PACKAGE.deb|PACKAGE.rpm");
                std::process::exit(2);
            };
            let dir = Paths::resolve().downloads_dir();
            match runtime().block_on(kelowa_backends::convert::package(
                Path::new(&source),
                &dir,
                &kelowa_backends::CancelToken::new(),
            )) {
                Ok(output) => println!("{}", output.display()),
                Err(error) => {
                    eprintln!("kelowa: {}", error.user_message());
                    std::process::exit(1);
                }
            }
            return;
        }
        Some("--update") => {
            match updater::update_current() {
                Ok(message) => println!("{message}"),
                Err(error) => {
                    eprintln!("kelowa: {error}");
                    std::process::exit(1);
                }
            }
            return;
        }
        Some("--uninstall") => {
            if let Err(error) = updater::uninstall_current() {
                eprintln!("kelowa: {error}");
                std::process::exit(1);
            }
            return;
        }
        Some("--help" | "-h") => {
            println!(
                "Kelowa Store\n\nUsage: kelowa [--version | --update | --uninstall | --install-file FILE...]\n\n--install-file  Review and install local AppImage, Flatpak, DEB, RPM or Pacman files\n--version       Print the installed version\n--update        Download and safely install the latest stable GitHub release\n--uninstall     Remove this user installation (keeps settings and application data)"
            );
            println!(
                "--convert-appimage FILE  Convert a trusted local DEB or RPM to an AppImage in Kelowa downloads"
            );
            return;
        }
        Some("--install-file") => local_files.extend(args.map(std::path::PathBuf::from)),
        Some(other) if !other.starts_with('-') => {
            local_files.push(std::path::PathBuf::from(other));
            local_files.extend(args.map(std::path::PathBuf::from));
        }
        Some(other) => {
            eprintln!("kelowa: unknown option {other}; use --help");
            std::process::exit(2);
        }
        None if first.is_some() => {
            local_files.push(std::path::PathBuf::from(first.clone().unwrap()));
            local_files.extend(args.map(std::path::PathBuf::from));
        }
        None => {}
    }
    if first.as_deref().and_then(std::ffi::OsStr::to_str) == Some("--install-file")
        && local_files.is_empty()
    {
        eprintln!("kelowa: --install-file needs a file path");
        std::process::exit(2);
    }
    for file in &mut local_files {
        *file = match file.canonicalize() {
            Ok(path) => path,
            Err(error) => {
                eprintln!("kelowa: {}: {error}", file.display());
                std::process::exit(2);
            }
        };
    }
    #[cfg(unix)]
    if rustix::process::geteuid().is_root() {
        eprintln!("Launch Kelowa Store as your desktop user.");
        std::process::exit(1);
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "kelowa_store=info,kelowa_backends=info".into()),
        )
        .with_target(false)
        .init();

    let paths = Paths::resolve();
    if let Err(error) = paths.ensure() {
        eprintln!("kelowa: could not create application directories: {error}");
        std::process::exit(1);
    }
    let socket_path = paths.app_config_dir().join("instance.sock");
    let _instance_lock =
        match acquire_single_instance(&paths.app_config_dir().join("instance.lock")) {
            Ok(Some(lock)) => lock,
            Ok(None) => {
                #[cfg(unix)]
                if !local_files.is_empty() {
                    if let Err(error) = forward_local_files(&socket_path, &local_files) {
                        eprintln!("kelowa: could not send file to the open window: {error}");
                        std::process::exit(1);
                    }
                    return;
                }
                eprintln!("kelowa: another window is already running for this user");
                return;
            }
            Err(error) => {
                eprintln!("kelowa: could not acquire the single-instance lock: {error}");
                std::process::exit(1);
            }
        };
    let executable = std::env::current_exe().unwrap_or_default();
    if existing_instance_running(&executable) {
        eprintln!("kelowa: another window is already running for this user");
        return;
    }

    let settings = Settings::load(&paths);
    ui::set_language(&settings.language);
    let database = match Database::open(&paths.database_file()) {
        Ok(database) => database,
        Err(error) => {
            eprintln!(
                "kelowa: could not open {}: {error}",
                paths.database_file().display()
            );
            std::process::exit(1);
        }
    };

    let (events_tx, events_rx) = event_channel();
    #[cfg(unix)]
    if let Err(error) = listen_for_local_files(&socket_path, events_tx.clone()) {
        eprintln!("kelowa: could not open file handoff socket: {error}");
        std::process::exit(1);
    }
    for file in local_files {
        let _ = events_tx.try_send(AppEvent::OpenLocalFile(file));
    }
    let services = Arc::new(Services::new(
        paths.clone(),
        database,
        settings.clone(),
        runtime(),
        events_tx,
        GitHubClient::from_env().with_cache_dir(paths.app_cache_dir().join("github-api")),
    ));
    services.load_contributors();

    let bounds = Bounds::new(
        point(px(64.), px(48.)),
        size(
            px(settings.window_width.clamp(960.0, 2560.0)),
            px(settings.window_height.clamp(640.0, 1600.0)),
        ),
    );
    let window_options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(760.), px(560.))),
        titlebar: Some(TitlebarOptions {
            title: Some("Kelowa Store".into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        app_owns_titlebar_drag: true,
        window_background: if settings.blur && settings.window_opacity < 100 {
            WindowBackgroundAppearance::Blurred
        } else if settings.window_opacity < 100 {
            WindowBackgroundAppearance::Transparent
        } else {
            WindowBackgroundAppearance::Opaque
        },
        window_decorations: Some(WindowDecorations::Client),
        app_id: Some("io.github.antwny.Kelowa".into()),
        is_resizable: true,
        is_minimizable: true,
        ..Default::default()
    };

    let bootstrap_services = services.clone();
    install_shutdown_signals(services.clone(), services.tx.clone());
    // Without an asset source GPUI resolves every `IconName` to an empty
    // path, which left navigation, toolbar and status icons blank.
    application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx: &mut App| {
            gpui_kit::init(cx);
            kelowa_ui::theme::register_fonts(cx);

            let services = services.clone();
            let initial_settings = settings.clone();
            let result = cx.open_window(window_options, move |window, cx| {
                let view =
                    cx.new(|cx| KelowaApp::new(window, cx, services, events_rx, initial_settings));
                cx.new(|cx| {
                    gpui_kit::base::Root::new(view, window, cx).bg(gpui_kit::transparent_black())
                })
            });

            match result {
                Ok(view) => {
                    let _ = view;
                    bootstrap_services.bootstrap();
                }
                Err(error) => {
                    eprintln!("kelowa: could not open the window: {error}");
                }
            }
        });
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn forwards_a_file_to_the_running_instance() {
        let temp = tempfile::tempdir().unwrap();
        let socket = temp.path().join("instance.sock");
        let (tx, rx) = async_channel::bounded(2);
        listen_for_local_files(&socket, tx).unwrap();
        let path = temp.path().join("My App.AppImage");
        forward_local_files(&socket, std::slice::from_ref(&path)).unwrap();
        match rx.recv_blocking().unwrap() {
            AppEvent::OpenLocalFile(received) => assert_eq!(received, path),
            _ => panic!("unexpected handoff event"),
        }
    }
}
