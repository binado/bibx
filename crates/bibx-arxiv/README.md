# bibx-arxiv

The arXiv library behind the `bibx` CLI: arXiv identifiers, metadata, category announcements, BibTeX exports, and PDF and source downloads.

Use `Arxiv` to talk directly to arXiv. Use `Scheduler` to share paced, deduplicated arXiv requests among the callers of a long-running service.

The API is not stable: it exists to serve the CLI and may change in any release, so depend on it only with an exact version (`=x.y.z`). The `testing` feature (a mock HTTP server and the `RXV_ARXIV_TEST_URL` override) is for this workspace's own tests and has no compatibility guarantee.

MSRV is Rust 1.88. Licensed under MIT.
