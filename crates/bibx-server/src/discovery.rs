//! The user-private directory where a running server publishes its address and token.

use std::fmt::Write as _;
use std::{
    fs::{self, File, OpenOptions},
    io,
    net::SocketAddrV4,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use serde::Serialize;

/// The contents of `server.json`.
#[derive(Serialize)]
pub(super) struct ServerEndpoint {
    pub(super) address: SocketAddrV4,
    pub(super) token: String,
}

pub(super) fn new_endpoint(address: SocketAddrV4) -> Result<ServerEndpoint> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).context("generating a server token")?;
    let token = bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    });
    Ok(ServerEndpoint { address, token })
}

pub(super) struct Discovery {
    path: PathBuf,
}

impl Discovery {
    /// `server.json` in `BIBX_RUNTIME_DIR`, else in `bibx` under the platform's runtime
    /// or cache directory.
    pub(super) fn new() -> Result<Self> {
        let directory = match std::env::var_os("BIBX_RUNTIME_DIR") {
            Some(directory) => PathBuf::from(directory),
            None => dirs::runtime_dir()
                .or_else(dirs::cache_dir)
                .context("finding a per-user directory for the server")?
                .join("bibx"),
        };
        Ok(Self {
            path: directory.join("server.json"),
        })
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    /// Where MCP downloads are saved, beside the discovery file.
    pub(super) fn downloads_path(&self) -> PathBuf {
        self.path.with_file_name("downloads")
    }

    fn lock_path(&self) -> PathBuf {
        self.path.with_file_name("server.lock")
    }

    fn create_dir(&self) -> Result<()> {
        let dir = self.path.parent().unwrap();
        create_private_dir(dir)
            .with_context(|| format!("creating the server directory {}", dir.display()))
    }

    pub(super) fn claim(&self) -> Result<Option<Lease>> {
        self.create_dir()?;
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.lock_path())
            .context("opening the server lock")?;
        match fs2::FileExt::try_lock_exclusive(&file) {
            Ok(()) => {
                let lease = Lease {
                    _lock: file,
                    path: self.path.clone(),
                };
                let _ = fs::remove_file(&lease.path);
                Ok(Some(lease))
            }
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock
                    || error.raw_os_error() == fs2::lock_contended_error().raw_os_error() =>
            {
                Ok(None)
            }
            Err(error) => Err(error).context("locking the server"),
        }
    }
}

pub(super) struct Lease {
    _lock: File,
    path: PathBuf,
}

impl Lease {
    pub(super) fn publish(&self, endpoint: &ServerEndpoint) -> Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(self.path.parent().unwrap())?;
        serde_json::to_writer(&mut file, endpoint)?;
        file.persist(&self.path)
            .context("publishing the server address")?;
        Ok(())
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn create_private_dir(path: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    if fs::symlink_metadata(path)?.permissions().mode() & 0o077 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "runtime directory must be private",
        ));
    }
    Ok(())
}
