use anyhow::Context;

pub(super) trait Actions {
    fn copy(&mut self, key: &str) -> anyhow::Result<()>;
    fn open(&mut self, url: &str) -> anyhow::Result<()>;
}

pub(super) struct Desktop;

impl Actions for Desktop {
    fn copy(&mut self, key: &str) -> anyhow::Result<()> {
        copy_key(key)
    }

    fn open(&mut self, url: &str) -> anyhow::Result<()> {
        open::that_detached(url).context("launching the default browser")
    }
}

#[cfg(target_os = "macos")]
fn copy_key(key: &str) -> anyhow::Result<()> {
    pipe_key("pbcopy", &[], key)
}

#[cfg(target_os = "linux")]
fn copy_key(key: &str) -> anyhow::Result<()> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        pipe_key("wl-copy", &[], key)
            .context("check that wl-clipboard is installed and Wayland is available")
    } else if std::env::var_os("DISPLAY").is_some() {
        pipe_key("xclip", &["-selection", "clipboard"], key)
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
fn pipe_key(program: &str, args: &[&str], key: &str) -> anyhow::Result<()> {
    use std::io::Write;
    use std::process::{Command, Stdio};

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
    let status = child
        .wait()
        .with_context(|| format!("waiting for {program}"))?;
    anyhow::ensure!(status.success(), "{program} exited with {status}");
    written.with_context(|| format!("writing to {program}"))
}
