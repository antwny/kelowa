//! Kelowa Store application entry point.
//!
//! The UI runs on the GPUI main thread. Package management, catalog parsing
//! and network access run on a dedicated Tokio runtime; the two sides only
//! exchange messages over an async channel.

mod app;
mod featured;
mod pages;
mod services;
mod ui;
mod updater;

use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use gpui_kit::*;
use kelowa_backends::github::GitHubClient;
use kelowa_core::{Paths, Settings};
use kelowa_database::Database;

use crate::app::KelowaApp;
use crate::services::{Services, event_channel};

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
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("--version" | "-V") => {
            println!("Kelowa {}", env!("CARGO_PKG_VERSION"));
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
                "Kelowa Store\n\nUsage: kelowa [--version | --update | --uninstall]\n\n--version    Print the installed version\n--update     Download and safely install the latest stable GitHub release\n--uninstall  Remove this user installation (keeps settings and application data)"
            );
            return;
        }
        Some(other) => {
            eprintln!("kelowa: unknown option {other}; use --help");
            std::process::exit(2);
        }
        None => {}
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
    let _instance_lock =
        match acquire_single_instance(&paths.app_config_dir().join("instance.lock")) {
            Ok(Some(lock)) => lock,
            Ok(None) => {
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
    let services = Arc::new(Services::new(
        paths.clone(),
        database,
        settings.clone(),
        runtime(),
        events_tx,
        GitHubClient::from_env().with_cache_dir(paths.app_cache_dir().join("github-api")),
    ));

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
    // Without an asset source GPUI resolves every `IconName` to an empty
    // path, which left navigation, toolbar and status icons blank.
    application()
        .with_assets(gpui_kit::assets::Assets)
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
