use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use anyhow::Context;
use bibx_core::provider::inspire::Inspire;

/// Keys are not read while a helper runs, so each one gets this long.
const TIMEOUT: Duration = Duration::from_secs(5);

pub(super) trait Actions {
    fn copy(&mut self, key: &str) -> anyhow::Result<()>;
    fn open(&mut self, url: &str) -> anyhow::Result<()>;
    fn inspire_record_url(&mut self, arxiv_id: &str) -> anyhow::Result<String>;
}

pub(super) struct Desktop;

impl Actions for Desktop {
    fn copy(&mut self, key: &str) -> anyhow::Result<()> {
        copy_key(key)
    }

    fn open(&mut self, url: &str) -> anyhow::Result<()> {
        let url = url.to_owned();
        within(TIMEOUT, move || open::that_detached(url))
            .and_then(|opened| Ok(opened?))
            .context("launching the default browser")
    }

    fn inspire_record_url(&mut self, arxiv_id: &str) -> anyhow::Result<String> {
        Ok(Inspire::new().arxiv_record_url(arxiv_id, TIMEOUT)?.into())
    }
}

/// For calls that hide their child process: on timeout the call is abandoned, not stopped.
fn within<T: Send + 'static>(
    timeout: Duration,
    task: impl FnOnce() -> T + Send + 'static,
) -> anyhow::Result<T> {
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new().spawn(move || {
        let _ = sender.send(task());
    })?;
    receiver.recv_timeout(timeout).map_err(|err| match err {
        mpsc::RecvTimeoutError::Timeout => anyhow::anyhow!("no response after {timeout:?}"),
        mpsc::RecvTimeoutError::Disconnected => anyhow::anyhow!("stopped unexpectedly"),
    })
}

#[cfg(target_os = "macos")]
fn copy_key(key: &str) -> anyhow::Result<()> {
    pipe_key("pbcopy", &[], key, TIMEOUT)
}

#[cfg(target_os = "linux")]
fn copy_key(key: &str) -> anyhow::Result<()> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        pipe_key("wl-copy", &[], key, TIMEOUT)
            .context("check that wl-clipboard is installed and Wayland is available")
    } else if std::env::var_os("DISPLAY").is_some() {
        pipe_key("xclip", &["-selection", "clipboard"], key, TIMEOUT)
            .context("check that xclip is installed and X11 is available")
    } else {
        anyhow::bail!("connect to a Wayland or X11 desktop clipboard")
    }
}

#[cfg(windows)]
fn copy_key(key: &str) -> anyhow::Result<()> {
    arboard::Clipboard::new()
        .and_then(|mut clipboard| clipboard.set_text(key))
        .context("accessing the Windows clipboard")
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn copy_key(_: &str) -> anyhow::Result<()> {
    anyhow::bail!("clipboard support is available on macOS, Windows, and Linux")
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn pipe_key(program: &str, args: &[&str], key: &str, timeout: Duration) -> anyhow::Result<()> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    use std::time::Instant;

    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("starting {program}"))?;
    let written = child
        .stdin
        .take()
        .expect("piped stdin")
        .write_all(key.as_bytes());
    let deadline = Instant::now() + timeout;
    let status = loop {
        if let Some(status) = child
            .try_wait()
            .with_context(|| format!("waiting for {program}"))?
        {
            break status;
        }
        if Instant::now() >= deadline {
            child
                .kill()
                .and_then(|()| child.wait())
                .with_context(|| format!("stopping {program}"))?;
            anyhow::bail!("{program} did not finish within {timeout:?}");
        }
        thread::sleep(Duration::from_millis(10));
    };
    anyhow::ensure!(status.success(), "{program} exited with {status}");
    written.with_context(|| format!("writing to {program}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHORT: Duration = Duration::from_millis(100);

    #[test]
    fn abandoned_calls_report_a_timeout() {
        let (release, blocked) = mpsc::channel::<()>();
        let err = within(SHORT, move || blocked.recv()).unwrap_err();
        assert_eq!(err.to_string(), "no response after 100ms");
        drop(release);
        assert_eq!(within(TIMEOUT, || 7).unwrap(), 7);
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn stuck_clipboard_helpers_are_stopped() {
        let err = pipe_key("sleep", &["30"], "key", SHORT).unwrap_err();
        assert_eq!(err.to_string(), "sleep did not finish within 100ms");
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn clipboard_helpers_get_the_exact_key_and_report_failure() {
        let script = r#"test "$(cat; echo .)" = "Exact:Key.""#;
        pipe_key("sh", &["-c", script], "Exact:Key", TIMEOUT).unwrap();
        assert!(pipe_key("false", &[], "key", TIMEOUT).is_err());
    }
}
