//! Process execution primitives shared by every package backend.
//!
//! Rules enforced here:
//! - arguments are always passed as separate argv entries, never a shell;
//! - output is read with `LC_ALL=C` so parsing is locale independent;
//! - every call has a timeout and can be cancelled;
//! - privileged calls go through `pkexec` and never run the UI as root.

use std::collections::VecDeque;
use std::process::{ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kelowa_core::{Error, Result};
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::sync::Notify;

const MAX_CAPTURE_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Default)]
pub struct CancelToken(Arc<CancelInner>);

#[derive(Default)]
struct CancelInner {
    cancelled: AtomicBool,
    notify: Notify,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::SeqCst);
        self.0.notify.notify_waiters();
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::SeqCst)
    }

    async fn cancelled(&self) {
        loop {
            if self.is_cancelled() {
                return;
            }
            let notified = self.0.notify.notified();
            if self.is_cancelled() {
                return;
            }
            notified.await;
        }
    }
}

#[derive(Debug, Clone)]
pub struct CommandOutput {
    pub status: ExitStatus,
    pub stdout: String,
    pub stderr: String,
}

impl CommandOutput {
    pub fn success(&self) -> bool {
        self.status.success()
    }

    pub fn require_success(self, program: &str) -> Result<Self> {
        if self.status.success() {
            Ok(self)
        } else {
            Err(Error::CommandFailed {
                program: program.to_string(),
                status: self.status.to_string(),
                stderr: self.stderr,
            })
        }
    }
}

/// Builder for a single external command.
#[derive(Debug, Clone)]
pub struct CommandSpec {
    program: String,
    args: Vec<String>,
    envs: Vec<(String, String)>,
    timeout: Duration,
    privileged: bool,
    cwd: Option<std::path::PathBuf>,
}

impl CommandSpec {
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            envs: Vec::new(),
            timeout: Duration::from_secs(120),
            privileged: false,
            cwd: None,
        }
    }

    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into());
        self
    }

    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.envs.push((key.into(), value.into()));
        self
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Runs the command through `pkexec` so Polkit asks the user for
    /// authorization. The application itself stays unprivileged.
    pub fn privileged(mut self) -> Self {
        self.privileged = true;
        self
    }

    /// Sets the working directory for the child process.
    pub fn cwd(mut self, dir: impl Into<std::path::PathBuf>) -> Self {
        self.cwd = Some(dir.into());
        self
    }

    pub fn program(&self) -> &str {
        &self.program
    }

    fn build(&self) -> Command {
        let mut command = if self.privileged {
            let mut command = Command::new("pkexec");
            command
                .arg(std::path::Path::new("/usr/bin").join(&self.program))
                .args(&self.args);
            command
        } else {
            let mut command = Command::new(&self.program);
            command.args(&self.args);
            command
        };
        command
            .env("LC_ALL", "C")
            .env("LANG", "C")
            .env("LANGUAGE", "C")
            .env("DEBIAN_FRONTEND", "noninteractive")
            .stdin(Stdio::null())
            .kill_on_drop(true);
        for (key, value) in &self.envs {
            command.env(key, value);
        }
        if let Some(cwd) = &self.cwd {
            command.current_dir(cwd);
        }
        command
    }

    pub async fn output(self) -> Result<CommandOutput> {
        if !self.privileged && !command_exists(&self.program) {
            return Err(Error::CommandMissing(self.program));
        }
        let program = self.program.clone();
        let timeout = self.timeout;
        let mut command = self.build();
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|e| spawn_error(&program, e))?;
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");
        let capture = async {
            tokio::try_join!(read_bounded(stdout), read_bounded(stderr), async {
                child.wait().await.map_err(|e| Error::io(&program, e))
            })
        };
        match tokio::time::timeout(timeout, capture).await {
            Ok(Ok((stdout, stderr, status))) => Ok(CommandOutput {
                status,
                stdout: String::from_utf8_lossy(&stdout).into_owned(),
                stderr: String::from_utf8_lossy(&stderr).into_owned(),
            }),
            result => {
                let _ = child.start_kill();
                let _ = child.wait().await;
                match result {
                    Ok(Err(error)) => Err(error),
                    Err(_) => Err(Error::Timeout(timeout)),
                    Ok(Ok(_)) => unreachable!(),
                }
            }
        }
    }

    /// Runs the command, forwarding every output line to `on_line` while
    /// keeping the last stderr lines for the error message.
    pub async fn stream<F>(self, cancel: &CancelToken, mut on_line: F) -> Result<CommandOutput>
    where
        F: FnMut(&str),
    {
        if !self.privileged && !command_exists(&self.program) {
            return Err(Error::CommandMissing(self.program.clone()));
        }
        let program = self.program.clone();
        let timeout = self.timeout;
        let mut command = self.build();
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|e| spawn_error(&program, e))?;
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");

        let (tx, rx) = async_channel::bounded::<String>(512);
        let stderr_tail = Arc::new(Mutex::new(VecDeque::<String>::with_capacity(40)));
        spawn_reader(stdout, tx.clone(), None);
        spawn_reader(stderr, tx.clone(), Some(stderr_tail.clone()));
        drop(tx);

        let deadline = tokio::time::sleep(timeout);
        tokio::pin!(deadline);
        let mut cancelled = false;
        let mut timed_out = false;
        let mut stdout_bytes = 0usize;
        loop {
            tokio::select! {
                _ = &mut deadline => {
                    timed_out = true;
                    let _ = child.start_kill();
                    break;
                }
                _ = cancel.cancelled() => {
                    cancelled = true;
                    let _ = child.start_kill();
                    break;
                }
                message = rx.recv() => {
                    match message {
                        Ok(line) => {
                            stdout_bytes = stdout_bytes.saturating_add(line.len() + 1);
                            if stdout_bytes > MAX_CAPTURE_BYTES {
                                let _ = child.start_kill();
                                break;
                            }
                            if !line.trim().is_empty() {
                                on_line(&line);
                            }
                        }
                        Err(_) => break,
                    }
                }
            }
        }
        // Drain anything the reader tasks still hold before reaping.
        while let Ok(line) = rx.try_recv() {
            if !line.trim().is_empty() {
                on_line(&line);
            }
        }
        drop(rx);
        let status = child.wait().await.map_err(|e| Error::io(&program, e))?;
        if cancelled {
            return Err(Error::Cancelled);
        }
        if timed_out {
            return Err(Error::Timeout(timeout));
        }
        let stderr = stderr_tail
            .lock()
            .map(|lines| lines.iter().cloned().collect::<Vec<_>>().join("\n"))
            .unwrap_or_default();
        Ok(CommandOutput {
            status,
            stdout: String::new(),
            stderr,
        })
    }
}

async fn read_bounded<R: tokio::io::AsyncRead + Unpin>(reader: R) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .take((MAX_CAPTURE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .await
        .map_err(|error| Error::Other(format!("cannot read command output: {error}")))?;
    if bytes.len() > MAX_CAPTURE_BYTES {
        return Err(Error::Other(
            "command output exceeded the capture limit".into(),
        ));
    }
    Ok(bytes)
}

fn spawn_reader<R>(
    reader: R,
    tx: async_channel::Sender<String>,
    tail: Option<Arc<Mutex<VecDeque<String>>>>,
) where
    R: tokio::io::AsyncRead + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        let mut reader = reader;
        let mut chunk = [0u8; 4096];
        let mut pending = Vec::new();
        loop {
            let count = match reader.read(&mut chunk).await {
                Ok(0) | Err(_) => break,
                Ok(count) => count,
            };
            for byte in &chunk[..count] {
                if *byte == b'\n' || *byte == b'\r' {
                    if pending.is_empty() {
                        continue;
                    }
                    let line = String::from_utf8_lossy(&pending).into_owned();
                    pending.clear();
                    if let Some(tail) = &tail
                        && let Ok(mut tail) = tail.lock()
                    {
                        if tail.len() == 40 {
                            tail.pop_front();
                        }
                        tail.push_back(line.clone());
                    }
                    if tx.send(line).await.is_err() {
                        return;
                    }
                } else if pending.len() < 8192 {
                    pending.push(*byte);
                }
            }
        }
        if !pending.is_empty() {
            let line = String::from_utf8_lossy(&pending).into_owned();
            if let Some(tail) = &tail
                && let Ok(mut tail) = tail.lock()
            {
                if tail.len() == 40 {
                    tail.pop_front();
                }
                tail.push_back(line.clone());
            }
            let _ = tx.send(line).await;
        }
    });
}

fn spawn_error(program: &str, error: std::io::Error) -> Error {
    if error.kind() == std::io::ErrorKind::NotFound {
        Error::CommandMissing(program.to_string())
    } else {
        Error::io(program, error)
    }
}

/// Checks `PATH` for an executable without spawning a process.
pub fn command_exists(program: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|dir| {
        let candidate = dir.join(program);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            candidate
                .metadata()
                .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
                .unwrap_or(false)
        }
        #[cfg(not(unix))]
        {
            candidate.is_file()
        }
    })
}

/// Parses the trailing percentage from a tool's progress line, when present.
pub fn parse_percent(line: &str) -> Option<f32> {
    let percent_index = line.rfind('%')?;
    let prefix = &line[..percent_index];
    let digits: String = prefix
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let value: f32 = digits.parse().ok()?;
    (0.0..=100.0).contains(&value).then_some(value / 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn captures_output_with_c_locale() {
        let output = CommandSpec::new("sh")
            .args(["-c", "printf '%s' \"$LC_ALL\""])
            .output()
            .await
            .unwrap();
        assert!(output.success());
        assert_eq!(output.stdout, "C");
    }

    #[tokio::test]
    async fn missing_command_is_reported() {
        let error = CommandSpec::new("kelowa-command-that-does-not-exist")
            .output()
            .await
            .unwrap_err();
        assert!(matches!(error, Error::CommandMissing(_)));
    }

    #[tokio::test]
    async fn stops_capturing_after_limit() {
        let error = CommandSpec::new("head")
            .args(["-c", "8388609", "/dev/zero"])
            .output()
            .await
            .unwrap_err();
        assert!(error.to_string().contains("capture limit"));
    }

    #[test]
    fn parses_progress_percentages() {
        assert_eq!(parse_percent("  ▓▓░░ 42%"), Some(0.42));
        assert_eq!(parse_percent("no progress"), None);
    }

    #[tokio::test]
    async fn forwards_carriage_return_progress() {
        let mut values = Vec::new();
        let result = CommandSpec::new("printf")
            .arg("%s")
            .arg("10%\r42%\r100%\n")
            .stream(&CancelToken::new(), |line| {
                if let Some(value) = parse_percent(line) {
                    values.push(value);
                }
            })
            .await
            .unwrap();
        assert!(result.success());
        assert_eq!(values, vec![0.1, 0.42, 1.0]);
    }

    #[tokio::test]
    async fn cancellation_kills_the_process() {
        let token = CancelToken::new();
        let cloned = token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(80)).await;
            cloned.cancel();
        });
        let error = CommandSpec::new("sleep")
            .arg("10")
            .stream(&token, |_| {})
            .await
            .unwrap_err();
        assert!(matches!(error, Error::Cancelled));
    }
}
