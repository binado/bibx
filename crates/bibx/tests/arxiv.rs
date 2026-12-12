//! `search` and `get` against a mock arXiv server.

use std::fmt::Write as _;
use std::fs;
use std::io::Write;
use std::path::Path;

use assert_cmd::Command;
use bibx_arxiv::testing::{MockServer, Reply};

const FIXTURES: &str = "../bibx-arxiv/tests/fixtures";
const PDF: &[u8] = b"%PDF-1.5\n\x00\xff binary";

fn fixture(name: &str) -> String {
    fs::read_to_string(Path::new(FIXTURES).join(name)).unwrap()
}

fn bibx(server: &MockServer, dir: &Path) -> Command {
    let mut cmd = Command::cargo_bin("bibx").unwrap();
    cmd.current_dir(dir)
        .env_clear()
        .env("RXV_ARXIV_TEST_URL", &server.url);
    cmd
}

fn tarball() -> Vec<u8> {
    let mut tar = vec![0; 1024];
    tar[..8].copy_from_slice(b"main.tex");
    tar[257..262].copy_from_slice(b"ustar");
    gzip(&tar)
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    enc.write_all(bytes).unwrap();
    enc.finish().unwrap()
}

fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn source_server() -> MockServer {
    MockServer::start(vec![(
        "/src/2005.12345".into(),
        Reply::bytes(200, "application/gzip", tarball()),
    )])
}

#[test]
fn get_saves_the_pdf_under_the_id() {
    let server = MockServer::start(vec![(
        "/pdf/hep-th/9711200v2".into(),
        Reply::bytes(200, "application/pdf", PDF.into()),
    )]);
    let dir = tempfile::tempdir().unwrap();
    bibx(&server, dir.path())
        .args(["get", "https://arxiv.org/abs/hep-th/9711200v2"])
        .assert()
        .success()
        .stdout("hep-th_9711200v2.pdf\n")
        .stderr("");
    assert_eq!(
        fs::read(dir.path().join("hep-th_9711200v2.pdf")).unwrap(),
        PDF
    );
}

#[test]
fn get_names_source_by_its_format() {
    for (body, name) in [
        (tarball(), "2005.12345.tar.gz"),
        (gzip(b"\\documentclass{article}"), "2005.12345.gz"),
        (PDF.to_vec(), "2005.12345.pdf"),
    ] {
        let server = MockServer::start(vec![(
            "/src/2005.12345".into(),
            Reply::bytes(200, "application/gzip", body.clone()),
        )]);
        let dir = tempfile::tempdir().unwrap();
        bibx(&server, dir.path())
            .args(["get", "eprint:2005.12345", "-t", "source"])
            .assert()
            .success()
            .stdout(format!("{name}\n"));
        assert_eq!(fs::read(dir.path().join(name)).unwrap(), body, "{name}");
        assert_eq!(files(dir.path()), [name]);
    }
}

#[test]
fn get_writes_into_a_directory_a_file_or_stdout() {
    let server = source_server();
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("papers")).unwrap();
    bibx(&server, dir.path())
        .args(["get", "2005.12345", "-t", "source", "-o", "papers"])
        .assert()
        .success()
        .stdout(format!(
            "{}\n",
            Path::new("papers").join("2005.12345.tar.gz").display()
        ));
    bibx(&server, dir.path())
        .args(["get", "2005.12345", "-t", "source", "-o", "papers/src.tgz"])
        .assert()
        .success()
        .stdout("papers/src.tgz\n");
    assert_eq!(
        files(&dir.path().join("papers")),
        ["2005.12345.tar.gz", "src.tgz"]
    );
    bibx(&server, dir.path())
        .args(["get", "2005.12345", "-t", "source", "-o", "-"])
        .assert()
        .success()
        .stdout(tarball());
    assert_eq!(files(dir.path()), ["papers"]);
}

#[test]
fn get_overwrites_only_with_force() {
    let server = source_server();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("2005.12345.tar.gz");
    fs::write(&path, "old").unwrap();
    // The name depends on the format, so the clash shows only after downloading.
    bibx(&server, dir.path())
        .args(["get", "2005.12345", "-t", "source"])
        .assert()
        .code(1)
        .stdout("")
        .stderr("error: 2005.12345.tar.gz already exists; pass --force to overwrite\n");
    assert_eq!(fs::read(&path).unwrap(), b"old");
    assert_eq!(files(dir.path()), ["2005.12345.tar.gz"]);
    bibx(&server, dir.path())
        .args(["get", "2005.12345", "-t", "source", "--force"])
        .assert()
        .success();
    assert_eq!(fs::read(&path).unwrap(), tarball());
}

#[test]
fn get_reports_missing_artifacts_and_leaves_nothing_behind() {
    let server = MockServer::start(vec![]);
    let dir = tempfile::tempdir().unwrap();
    bibx(&server, dir.path())
        .args(["get", "2005.12345"])
        .assert()
        .code(1)
        .stderr("error: arXiv has no paper 2005.12345\n");
    bibx(&server, dir.path())
        .args(["get", "2005.12345", "-t", "source"])
        .assert()
        .code(1)
        .stderr("error: arXiv has no source for 2005.12345\n");
    assert_eq!(files(dir.path()), [] as [String; 0]);
}

#[test]
fn get_info_prints_the_paper() {
    let server = MockServer::start(vec![(
        "/api/query?id_list=hep-th/9711200".into(),
        Reply::atom(fixture("maldacena.xml")),
    )]);
    let dir = tempfile::tempdir().unwrap();
    bibx(&server, dir.path())
        .args(["get", "hep-th/9711200", "-t", "info"])
        .assert()
        .success()
        .stderr("")
        .stdout(
            "The Large N Limit of Superconformal field theories and supergravity\n\
             Juan M. Maldacena\n\
             arXiv:hep-th/9711200v3 [hep-th] 1997-11-27, updated 1998-01-22\n\
             Journal: Adv.Theor.Math.Phys.2:231-252,1998\n\
             DOI: 10.1023/A:1026654312961\n\
             Comments: 20 pages, harvmac, v2: section on AdS_2 corrected, references added, v3: more references added\n\
             \n\
             We show that the large $N$ limit of certain conformal field theories in various \
             dimensions include in their Hilbert space a sector describing supergravity on the \
             product of Anti-deSitter spacetimes, spheres and other compact manifolds.\n",
        );
    let out = bibx(&server, dir.path())
        .args(["get", "hep-th/9711200", "-t", "info", "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let json: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(json["id"], "hep-th/9711200v3");
    assert_eq!(json["authors"], serde_json::json!(["Juan M. Maldacena"]));
    assert_eq!(json["pdf_url"], "https://arxiv.org/pdf/hep-th/9711200v3");
    assert!(json["abstract"].as_str().unwrap().starts_with("We show"));
}

#[test]
fn get_info_abridges_long_author_lists_and_skips_missing_fields() {
    let authors = (1..=12).fold(String::new(), |mut out, i| {
        let _ = write!(out, "<author><name>Author {i}</name></author>");
        out
    });
    let feed = format!(
        r#"<feed xmlns="http://www.w3.org/2005/Atom"><entry>
        <id>http://arxiv.org/abs/1602.03837v1</id>
        <published>2016-02-11T16:22:38Z</published><updated>2016-02-11T16:22:38Z</updated>
        <title>Observation of Gravitational Waves</title><summary>Abstract.</summary>{authors}
        </entry></feed>"#
    );
    let server = MockServer::start(vec![(
        "/api/query?id_list=1602.03837".into(),
        Reply::atom(feed),
    )]);
    let dir = tempfile::tempdir().unwrap();
    bibx(&server, dir.path())
        .args(["get", "1602.03837", "-t", "info"])
        .assert()
        .success()
        .stdout(
            "Observation of Gravitational Waves\n\
             Author 1, Author 2, Author 3 et al. (12 authors)\n\
             arXiv:1602.03837v1 2016-02-11\n\
             \n\
             Abstract.\n",
        );
}

#[test]
fn get_info_reports_a_missing_paper() {
    let server = MockServer::start(vec![(
        "/api/query?id_list=2005.99999".into(),
        Reply::atom(fixture("empty.xml")),
    )]);
    let dir = tempfile::tempdir().unwrap();
    bibx(&server, dir.path())
        .args(["get", "2005.99999", "-t", "info"])
        .assert()
        .code(1)
        .stdout("")
        .stderr("error: arXiv has no paper 2005.99999\n");
}

#[test]
fn search_prints_matching_papers_as_text_or_json() {
    let server = MockServer::start(vec![(
        concat!(
            "/api/query?search_query=cat%3Acs.LG+AND+ti%3Adiffusion&max_results=2",
            "&sortBy=submittedDate&sortOrder=ascending"
        )
        .into(),
        Reply::atom(fixture("search.xml")),
    )]);
    let dir = tempfile::tempdir().unwrap();
    let args = [
        "search",
        "cat:cs.LG AND ti:diffusion",
        "--limit",
        "2",
        "--sort-by",
        "submitted",
        "--sort-order",
        "asc",
    ];
    bibx(&server, dir.path())
        .args(args)
        .assert()
        .success()
        .stderr("")
        .stdout(concat!(
            "2206.02262v4\tDiffusion-GAN: Training GANs with Diffusion\n",
            "2601.13599v2\tDiffusion In Diffusion: Reclaiming Global Coherence in Semi-Autoregressive Diffusion\n"
        ));

    let result = bibx(&server, dir.path())
        .args(args)
        .arg("--json")
        .assert()
        .success()
        .stderr("");
    let papers: Vec<serde_json::Value> =
        serde_json::from_slice(&result.get_output().stdout).unwrap();
    assert_eq!(papers.len(), 2);
    assert_eq!(papers[0]["id"], "2206.02262v4");
    assert_eq!(papers[0]["authors"][0], "Zhendong Wang");
    assert_eq!(papers[1]["id"], "2601.13599v2");
}

#[test]
fn search_succeeds_with_no_matches() {
    let server = MockServer::start(vec![(
        "/api/query?search_query=ti%3A%22A+%26+B%22&max_results=50&sortBy=relevance&sortOrder=descending"
            .into(),
        Reply::atom(fixture("empty.xml")),
    )]);
    let dir = tempfile::tempdir().unwrap();
    for (flags, stdout) in [(&[][..], ""), (&["--json"][..], "[]\n")] {
        bibx(&server, dir.path())
            .args(["search", "ti:\"A & B\""])
            .args(flags)
            .assert()
            .success()
            .stdout(stdout)
            .stderr("");
    }
}

#[test]
fn search_reports_upstream_failures() {
    let server = MockServer::start(vec![(
        "/api/query?search_query=ti%3Adiffusion&max_results=50&sortBy=relevance&sortOrder=descending"
            .into(),
        Reply::status(503, "busy"),
    )]);
    let dir = tempfile::tempdir().unwrap();
    bibx(&server, dir.path())
        .args(["search", "ti:diffusion"])
        .assert()
        .code(1)
        .stdout("")
        .stderr("error: arXiv answered with HTTP 503\n");
}

#[test]
fn search_feed_prints_the_latest_announcements_in_feed_order() {
    let server = MockServer::start(vec![(
        "/atom/cs.LG".into(),
        Reply::atom(fixture("announcements.xml")),
    )]);
    let dir = tempfile::tempdir().unwrap();
    bibx(&server, dir.path())
        .args(["search", "--feed", "cs.LG"])
        .assert()
        .success()
        .stderr("")
        .stdout(concat!(
            "2601.00001v1\tNew paper\tnew\n",
            "2601.00002v1\tCross-listed paper\tcross\n",
            "cs.LG/0701001v3\tRevised paper\treplace\n",
            "2203.01250v3\tCross-listed revision\treplace-cross\n",
        ));
    let result = bibx(&server, dir.path())
        .args(["search", "--feed", "cs.LG", "--json"])
        .assert()
        .success();
    let entries: serde_json::Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
    assert_eq!(
        entries[0],
        serde_json::json!({
            "id": "2601.00001v1",
            "title": "New paper",
            "authors": ["Ada Lovelace", "Charles Babbage"],
            "abstract": "A short abstract.",
            "categories": ["cs.LG", "cs.AI"],
            "kind": "new"
        })
    );
}

#[test]
fn interactive_search_needs_a_terminal() {
    let server = MockServer::start(vec![]);
    let dir = tempfile::tempdir().unwrap();
    bibx(&server, dir.path())
        .args(["search", "ti:diffusion", "-i"])
        .assert()
        .code(1)
        .stderr("error: the interactive browser needs a terminal\n");
    assert!(server.requests().is_empty());
}
