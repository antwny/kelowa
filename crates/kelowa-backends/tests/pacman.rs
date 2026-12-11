#![cfg(unix)]
use kelowa_backends::{CancelToken, PacmanBackend};
use std::os::unix::fs::PermissionsExt;

#[test]
fn install_requests_full_upgrade_through_authorization_helper() {
    // A separate test process isolates PATH from every other test and the user session.
    if let Some(log) = std::env::var_os("KELOWA_MOCK_ARGV") {
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(PacmanBackend.install("editor", &CancelToken::new(), |_| {}))
            .unwrap();
        let arguments = std::fs::read_to_string(log).unwrap();
        assert_eq!(
            arguments.lines().collect::<Vec<_>>(),
            [
                "/usr/bin/pacman",
                "-Syu",
                "--noconfirm",
                "--needed",
                "--",
                "editor"
            ]
        );
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let helper = tmp.path().join("pkexec");
    std::fs::write(
        &helper,
        "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$KELOWA_MOCK_ARGV\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o700)).unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "install_requests_full_upgrade_through_authorization_helper",
        ])
        .env("PATH", tmp.path())
        .env("KELOWA_MOCK_ARGV", tmp.path().join("arguments"))
        .status()
        .unwrap();
    assert!(status.success());
}
