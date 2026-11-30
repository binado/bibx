use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use anyhow::Context;
use bibx_core::provider::inspire::Inspire;
use url::Url;

/// The limit for each helper and record lookup. Keys are not read while a helper runs.
const TIMEOUT: Duration = Duration::from_secs(5);

pub(super) trait Actions {
    fn copy(&mut self, text: &str) -> anyhow::Result<()>;
    fn open(&mut self, url: &str) -> anyhow::Result<()>;
    /// Starts resolving the INSPIRE record URL without waiting for the answer.
    fn inspire_record_url(&mut self, arxiv_id: &str) -> anyhow::Result<RecordUrl>;
}

/// Receives the single answer of a record lookup.
pub(super) type RecordUrl = mpsc::Receiver<anyhow::Result<Url>>;

pub(super) struct Desktop;

impl Actions for Desktop {
    fn copy(&mut self, text: &str) -> anyhow::Result<()> {
        copy_text(text)
    }

    fn open(&mut self, url: &str) -> anyhow::Result<()> {
        let url = url.to_owned();
        within(TIMEOUT, move || open::that_detached(url))
            .and_then(|opened| Ok(opened?))
            .context("launching the default browser")
    }

    fn inspire_record_url(&mut self, arxiv_id: &str) -> anyhow::Result<RecordUrl> {
        let arxiv_id = arxiv_id.to_owned();
        in_background(move || Ok(Inspire::new().arxiv_record_url(&arxiv_id, TIMEOUT)?))
            .context("starting the record lookup")
    }
}

fn in_background<T: Send + 'static>(
    task: impl FnOnce() -> T + Send + 'static,
) -> std::io::Result<mpsc::Receiver<T>> {
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new().spawn(move || {
        let _ = sender.send(task());
    })?;
    Ok(receiver)
}

/// For calls that hide their child process: on timeout the call is abandoned, not stopped.
fn within<T: Send + 'static>(
    timeout: Duration,
    task: impl FnOnce() -> T + Send + 'static,
) -> anyhow::Result<T> {
    in_background(task)?
        .recv_timeout(timeout)
        .map_err(|err| match err {
            mpsc::RecvTimeoutError::Timeout => anyhow::anyhow!("no response after {timeout:?}"),
            mpsc::RecvTimeoutError::Disconnected => anyhow::anyhow!("stopped unexpectedly"),
        })
}

#[cfg(target_os = "macos")]
fn copy_text(text: &str) -> anyhow::Result<()> {
    pipe_text("pbcopy", &[], text, TIMEOUT)
}

#[cfg(target_os = "linux")]
fn copy_text(text: &str) -> anyhow::Result<()> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        pipe_text("wl-copy", &[], text, TIMEOUT)
            .context("check that wl-clipboard is installed and Wayland is available")
    } else if std::env::var_os("DISPLAY").is_some() {
        pipe_text("xclip", &["-selection", "clipboard"], text, TIMEOUT)
            .context("check that xclip is installed and X11 is available")
    } else {
        anyhow::bail!("connect to a Wayland or X11 desktop clipboard")
    }
}

#[cfg(windows)]
fn copy_text(text: &str) -> anyhow::Result<()> {
    arboard::Clipboard::new()
        .and_then(|mut clipboard| clipboard.set_text(text))
        .context("accessing the Windows clipboard")
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn copy_text(_: &str) -> anyhow::Result<()> {
    anyhow::bail!("clipboard support is available on macOS, Windows, and Linux")
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn pipe_text(program: &str, args: &[&str], text: &str, timeout: Duration) -> anyhow::Result<()> {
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
    let mut stdin = child.stdin.take().expect("piped stdin");
    let bytes = text.as_bytes().to_vec();
    let deadline = Instant::now() + timeout;
    // A write larger than the pipe buffer blocks until the helper reads it.
    let written = in_background(move || stdin.write_all(&bytes));
    let status = loop {
        if let Some(status) = child
            .try_wait()
            .with_context(|| format!("waiting for {program}"))?
        {
            break status;
        }
        if written.is_err() || Instant::now() >= deadline {
            child
                .kill()
                .and_then(|()| child.wait())
                .with_context(|| format!("stopping {program}"))?;
            written.with_context(|| format!("starting to write to {program}"))?;
            anyhow::bail!("{program} did not finish within {timeout:?}");
        }
        thread::sleep(Duration::from_millis(10));
    };
    anyhow::ensure!(status.success(), "{program} exited with {status}");
    written
        .with_context(|| format!("starting to write to {program}"))?
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .with_context(|| format!("{program} left its input unread"))?
        .with_context(|| format!("writing to {program}"))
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
        let err = pipe_text("sleep", &["30"], "key", SHORT).unwrap_err();
        assert_eq!(err.to_string(), "sleep did not finish within 100ms");
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn unread_input_does_not_outlast_the_timeout() {
        let entry = "x".repeat(1 << 20);
        let err = pipe_text("sleep", &["30"], &entry, SHORT).unwrap_err();
        assert_eq!(err.to_string(), "sleep did not finish within 100ms");
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn clipboard_helpers_get_the_exact_key_and_report_failure() {
        let script = r#"test "$(cat; echo .)" = "Exact:Key.""#;
        pipe_text("sh", &["-c", script], "Exact:Key", TIMEOUT).unwrap();
        assert!(pipe_text("false", &[], "key", TIMEOUT).is_err());
    }
}
