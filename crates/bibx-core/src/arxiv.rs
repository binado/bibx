//! Fetch source bundles from arXiv and select a submitted bibliography.

mod archive;

use std::fs::{self, File};
use std::io::{self, Read, Seek};
use std::path::{Path, PathBuf};

use bibx_arxiv::Artifact;
use directories::ProjectDirs;
use tempfile::NamedTempFile;

pub use bibx_arxiv::ArxivId;

const DOWNLOAD_LIMIT: u64 = 100 * 1024 * 1024;

type Result<T> = std::result::Result<T, PullError>;

/// Parse a bare or `arxiv:` id, an `eprint:` id, or an arxiv.org URL (optionally after `url:`).
pub fn parse_id(input: &str) -> Result<ArxivId> {
    input
        .strip_prefix("eprint:")
        .unwrap_or(input)
        .parse()
        .map_err(|_| PullError::InvalidId)
}

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum PullError {
    #[error("expected an arXiv identifier or a url: prefixed arXiv abstract or PDF link")]
    InvalidId,
    #[error("--path must be a relative archive path with / separators")]
    InvalidMember,
    #[error("source is unavailable for arXiv:{0}")]
    NoSource(String),
    #[error("arXiv source download returned HTTP {0}")]
    Http(u16),
    #[error("could not download arXiv source")]
    Download(#[source] Box<dyn std::error::Error + Send + Sync>),
    #[error("could not prepare a temporary source file")]
    TempFile(#[source] io::Error),
    #[error("unsupported arXiv source format (expected a gzipped tar bundle or TeX file)")]
    UnsupportedSource,
    #[error("invalid arXiv source archive")]
    InvalidArchive(#[source] io::Error),
    #[error("{0} exceeds the limit of {1}")]
    Limit(&'static str, &'static str),
    #[error("several .bib files found, pass --path to choose one:{}", archive::list_paths(.0))]
    Ambiguous(Vec<Vec<u8>>),
    #[error("archive contains more than one .bib member at {0}")]
    DuplicateMember(String),
    #[error("no .bib member matches {0}")]
    NoMember(String),
    #[error("the submission contains a .bbl file but no .bib file")]
    BblOnly,
    #[error("the submission contains no .bib or .bbl file")]
    NoBibliography,
}

pub struct Arxiv {
    client: bibx_arxiv::Arxiv,
    cache: Option<PathBuf>,
}

impl Arxiv {
    pub fn new() -> Self {
        #[cfg(feature = "testing")]
        if let Ok(url) = std::env::var("BIBX_ARXIV_TEST_URL") {
            return Self {
                client: bibx_arxiv::Arxiv::with_base_url(&url),
                cache: std::env::var_os("BIBX_ARXIV_TEST_CACHE").map(PathBuf::from),
            };
        }

        Self {
            client: bibx_arxiv::Arxiv::new(),
            cache: ProjectDirs::from("", "", "bibx")
                .map(|dirs| dirs.cache_dir().join("arxiv").join("source")),
        }
    }

    /// Return the selected member byte for byte. Member paths use archive separators.
    pub fn pull(&self, id: &ArxivId, member: Option<&Path>) -> Result<Vec<u8>> {
        let member = member
            .map(|path| {
                archive::member_path(path.as_os_str().as_encoded_bytes())
                    .ok_or(PullError::InvalidMember)
            })
            .transpose()?;
        let cached = self.cache_path(id);
        if let Some(path) = &cached
            && fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file())
            && let Ok(file) = File::open(path)
            && let Ok(selection) = archive::scan(&file, member)
        {
            return selection.finish(member);
        }

        let mut file = self.download(id, cached.as_deref().and_then(Path::parent))?;
        file.rewind().map_err(PullError::TempFile)?;
        let selection = archive::scan(file.as_file(), member)?;
        if let Some(path) = cached
            && file.path().parent() == path.parent()
        {
            let _ = file.persist(path);
        }
        selection.finish(member)
    }

    fn cache_path(&self, id: &ArxivId) -> Option<PathBuf> {
        id.version()?;
        self.cache.as_ref().map(|dir| dir.join(format!("{id}.gz")))
    }

    fn download(&self, id: &ArxivId, cache_dir: Option<&Path>) -> Result<NamedTempFile> {
        let (length, body) = self
            .client
            .fetch(id, Artifact::Source)
            .map_err(|err| match err {
                bibx_arxiv::Error::NoSource(_) => PullError::NoSource(id.to_string()),
                bibx_arxiv::Error::Http(status) => PullError::Http(status),
                err => PullError::Download(err.into()),
            })?;
        if length.is_some_and(|len| len > DOWNLOAD_LIMIT) {
            return Err(download_limit());
        }

        let cached_file = cache_dir.and_then(|dir| {
            fs::create_dir_all(dir).ok()?;
            NamedTempFile::new_in(dir).ok()
        });
        let mut file = match cached_file {
            Some(file) => file,
            None => NamedTempFile::new().map_err(PullError::TempFile)?,
        };
        let copied = io::copy(&mut body.take(DOWNLOAD_LIMIT + 1), &mut file)
            .map_err(|err| PullError::Download(err.into()))?;
        if copied > DOWNLOAD_LIMIT {
            return Err(download_limit());
        }
        Ok(file)
    }
}

impl Default for Arxiv {
    fn default() -> Self {
        Self::new()
    }
}

fn download_limit() -> PullError {
    PullError::Limit("compressed source", "100 MiB")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_id_accepts_bibx_and_rxv_spellings() {
        for input in [
            "hep-th/9711200v2",
            "arxiv:hep-th/9711200v2",
            "eprint:hep-th/9711200v2",
            "url:https://arxiv.org/pdf/hep-th/9711200v2.pdf",
            "https://arxiv.org/abs/hep-th/9711200v2",
        ] {
            assert_eq!(
                parse_id(input).unwrap().as_str(),
                "hep-th/9711200v2",
                "{input}"
            );
        }
        for input in [
            "",
            "doi:10.1/x",
            "eprint:",
            "url:https://example.org/abs/2005.12345",
        ] {
            assert!(
                matches!(parse_id(input), Err(PullError::InvalidId)),
                "{input}"
            );
        }
    }
}
