//! `bibx serve`: the JSON API, MCP and shutdown, against a mock arXiv server.

use std::fs;
use std::io::Write;

use bibx_arxiv::testing::{MockServer, Reply};
use serde_json::{Value, json};

const MALDACENA: &str = include_str!("../../bibx-arxiv/tests/fixtures/maldacena.xml");
const EMPTY: &str = include_str!("../../bibx-arxiv/tests/fixtures/empty.xml");
const PDF: &[u8] = b"%PDF-1.5\n\x00\xff binary";

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    enc.write_all(bytes).unwrap();
    enc.finish().unwrap()
}

fn tarball() -> Vec<u8> {
    let mut tar = vec![0; 1024];
    tar[..8].copy_from_slice(b"main.tex");
    tar[257..262].copy_from_slice(b"ustar");
    gzip(&tar)
}

#[test]
// One daemon session covering the JSON API and MCP together.
#[allow(clippy::too_many_lines)]
fn serves_json_and_mcp_from_one_process() {
    let paper = MALDACENA
        .replace("</name>", "</name><arxiv:affiliation xmlns:arxiv=\"http://arxiv.org/schemas/atom\">IAS</arxiv:affiliation>")
        .replace("1997-11-27T22:52:59Z", "1997-11-27T17:52:59-05:00");
    let announcements = r#"<feed xmlns="http://www.w3.org/2005/Atom" xmlns:arxiv="http://arxiv.org/schemas/atom" xmlns:dc="http://purl.org/dc/elements/1.1/">
      <id>urn:feed</id><title>Daily announcements</title><updated>2026-01-20T05:00:00Z</updated>
      <link rel="self" href="https://rss.arxiv.org/atom/cs.LG"/><subtitle>New listings</subtitle>
      <entry><id>oai:arXiv.org:hep-th/9711200v3</id><title>Revised paper</title>
        <published>2026-01-20T00:00:00-05:00</published><updated>2026-01-20T05:01:00Z</updated>
        <summary>Announce Type: replace Abstract: Replacement abstract.</summary>
        <arxiv:announce_type>replace</arxiv:announce_type>
        <link href="https://arxiv.org/abs/hep-th/9711200" type="text/html"/>
        <dc:rights>https://creativecommons.org/licenses/by/4.0/</dc:rights>
        <arxiv:journal_reference>A journal</arxiv:journal_reference><arxiv:DOI>10.0000/example</arxiv:DOI>
      </entry>
    </feed>"#;
    let source = tarball();
    let server = MockServer::start(vec![
        ("/api/query?id_list=hep-th/9711200,hep-th/9711200v3".into(), Reply::atom(paper.clone())),
        ("/api/query?search_query=all%3Agravity&max_results=50&sortBy=relevance&sortOrder=descending&start=2".into(), Reply::atom(paper)),
        ("/atom/cs.LG".into(), Reply::atom(announcements)),
        ("/api/query?id_list=2601.99999".into(), Reply::atom(EMPTY)),
        ("/pdf/hep-th/9711200v3".into(), Reply::bytes(200, "application/pdf", PDF.into())),
        ("/src/hep-th/9711200v3".into(), Reply::bytes(200, "application/gzip", source.clone())),
    ]);
    let dir = tempfile::tempdir().unwrap();
    let runtime = dir.path().join(".server");
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_bibx"))
        .arg("serve")
        .env("RXV_ARXIV_TEST_URL", &server.url)
        .env("BIBX_RUNTIME_DIR", &runtime)
        .spawn()
        .unwrap();

    let result = std::panic::catch_unwind(|| {
        let discovery = runtime.join("server.json");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let endpoint: serde_json::Value = loop {
            if let Ok(bytes) = fs::read(&discovery) {
                break serde_json::from_slice(&bytes).unwrap();
            }
            assert!(
                std::time::Instant::now() < deadline,
                "server failed to publish"
            );
            std::thread::sleep(std::time::Duration::from_millis(25));
        };
        let address = endpoint["address"].as_str().unwrap();
        let token = endpoint["token"].as_str().unwrap();
        let agent = reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .unwrap();
        let get = |path: &str, token: &str| {
            let response = agent
                .get(format!("http://{address}{path}"))
                .bearer_auth(token)
                .send()
                .unwrap();
            let status = response.status().as_u16();
            let json: serde_json::Value = serde_json::from_reader(response).unwrap();
            (status, json)
        };

        assert_eq!(get("/v1/feeds/cs.LG", "incorrect").0, 401);
        assert_eq!(get("/v1/search?q=gravity&limit=0", token).0, 400);
        assert_eq!(get("/v1/search?q=gravity&sortBy=updated", token).0, 400);
        let (status, error) = get("/v1/feeds/%FF", token);
        assert_eq!(status, 400);
        assert_eq!(error["code"], "invalid_input");
        let (status, papers) = get("/v1/papers?ids=hep-th%2F9711200,hep-th%2F9711200v3", token);
        assert_eq!(status, 200);
        assert_eq!(papers[0], papers[1]);
        let paper = &papers[0];
        assert_eq!(paper["id"], "hep-th/9711200v3");
        assert_eq!(
            paper["authors"][0]["affiliations"],
            serde_json::json!(["IAS"])
        );
        assert_eq!(paper["published"], "1997-11-27T17:52:59-05:00");
        assert_eq!(
            paper["categories"][0]["scheme"],
            "http://arxiv.org/schemas/atom"
        );
        assert!(
            paper["links"]
                .as_array()
                .is_some_and(|links| !links.is_empty())
        );

        let (status, search) = get("/v1/search?q=all%3Agravity&start=2", token);
        assert_eq!(status, 200);
        assert_eq!(
            search["pagination"],
            serde_json::json!({
                "total_results": 1, "start_index": 0, "items_per_page": 10
            })
        );
        assert_eq!(search["papers"][0], *paper);

        let (status, feed) = get("/v1/feeds/cs.LG", token);
        assert_eq!(status, 200);
        assert_eq!(
            feed["feed"]["self_link"]["href"],
            "https://rss.arxiv.org/atom/cs.LG"
        );
        let announcement = &feed["announcements"][0];
        assert_eq!(announcement["id"], paper["id"]);
        assert_eq!(announcement["announced_at"], "2026-01-20T00:00:00-05:00");
        assert_eq!(announcement["updated"], "2026-01-20T05:01:00Z");
        assert_eq!(announcement["kind"], "replace");
        assert_eq!(announcement["abstract"], "Replacement abstract.");
        assert_eq!(
            announcement["links"][0]["href"],
            "https://arxiv.org/abs/hep-th/9711200"
        );
        assert_eq!(
            announcement["rights_url"],
            "https://creativecommons.org/licenses/by/4.0/"
        );
        assert_eq!(announcement["journal_ref"], "A journal");
        assert_eq!(announcement["doi"], "10.0000/example");

        let mcp_request = |method: &str, params: Value, token: &str| {
            agent
                .post(format!("http://{address}/mcp"))
                .bearer_auth(token)
                .header("Accept", "application/json, text/event-stream")
                .header("Content-Type", "application/json")
                .header("MCP-Protocol-Version", "2025-11-25")
                .body(
                    json!({"jsonrpc":"2.0", "id":1, "method":method, "params":params}).to_string(),
                )
        };
        let init = json!({
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": {"name": "rxv test", "version": "1"}
        });
        assert_eq!(
            mcp_request("initialize", init.clone(), "incorrect")
                .send()
                .unwrap()
                .status(),
            401
        );
        assert_eq!(
            mcp_request("initialize", init.clone(), token)
                .header("Origin", "https://example.org")
                .send()
                .unwrap()
                .status(),
            403
        );
        let mcp = |method, params| {
            let response = mcp_request(method, params, token)
                .send()
                .unwrap()
                .error_for_status()
                .unwrap();
            let json: Value = serde_json::from_reader(response).unwrap();
            assert!(json.get("result").is_some(), "{json}");
            json["result"].clone()
        };
        assert!(mcp("initialize", init)["capabilities"]["tools"].is_object());
        let tools = mcp("tools/list", json!({}));
        let mut names: Vec<_> = tools["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "get_paper_pdf",
                "get_paper_source",
                "get_papers",
                "list_announcements",
                "search_papers"
            ]
        );

        let call_tool =
            |name, arguments| mcp("tools/call", json!({"name": name, "arguments": arguments}));
        assert_eq!(
            call_tool("list_announcements", json!({"category":"cs.LG"}))["structuredContent"],
            feed
        );
        for (name, path, mime_type, bytes, file) in [
            (
                "get_paper_pdf",
                "pdf",
                "application/pdf",
                PDF,
                "pdf/hep-th_9711200v3.pdf",
            ),
            (
                "get_paper_source",
                "src",
                "application/gzip",
                source.as_slice(),
                "src/hep-th_9711200v3.tar.gz",
            ),
        ] {
            let result = call_tool(name, json!({"id":"https://arxiv.org/abs/hep-th/9711200v3"}));
            let saved = &result["structuredContent"];
            let expected = runtime.join("downloads").join(file);
            assert_eq!(saved["path"], expected.to_str().unwrap(), "{result}");
            assert_eq!(saved["mime_type"], mime_type, "{result}");
            assert_eq!(saved["size_bytes"], bytes.len(), "{result}");
            assert_eq!(
                saved["url"],
                format!("https://arxiv.org/{path}/hep-th/9711200v3"),
                "{result}"
            );
            assert_eq!(fs::read(expected).unwrap(), bytes);
        }
        assert_eq!(
            call_tool("get_paper_pdf", json!({"id":"invalid"}))["isError"],
            true
        );

        let (status, error) = get("/v1/papers?ids=2601.99999", token);
        assert_eq!(status, 404);
        assert_eq!(error["code"], "paper_not_found");
    });
    if result.is_ok() {
        let status = std::process::Command::new("kill")
            .args(["-TERM", &child.id().to_string()])
            .status()
            .unwrap();
        assert!(status.success());
        assert!(child.wait().unwrap().success());
        assert!(!runtime.join("server.json").exists());
    }
    let _ = child.kill();
    let _ = child.wait();
    result.unwrap();
    assert_eq!(
        server
            .requests()
            .iter()
            .filter(|request| request.target == "/atom/cs.LG")
            .count(),
        1
    );
}

#[test]
fn serve_cancels_a_stalled_upstream_on_shutdown() {
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    fn wait_for<T>(mut condition: impl FnMut() -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(value) = condition() {
                return value;
            }
            assert!(Instant::now() < deadline, "timed out waiting for server");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    let upstream = TcpListener::bind("127.0.0.1:0").unwrap();
    upstream.set_nonblocking(true).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let runtime = dir.path().join(".server");
    let mut server = Command::new(env!("CARGO_BIN_EXE_bibx"))
        .arg("serve")
        .env(
            "RXV_ARXIV_TEST_URL",
            format!("http://{}", upstream.local_addr().unwrap()),
        )
        .env("BIBX_RUNTIME_DIR", &runtime)
        .stderr(Stdio::null())
        .spawn()
        .unwrap();

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let discovery = runtime.join("server.json");
        let bytes = wait_for(|| fs::read(&discovery).ok());
        let endpoint: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let request = std::thread::spawn(move || {
            let client = reqwest::blocking::Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(5))
                .build()
                .unwrap();
            let response = client
                .get(format!(
                    "http://{}/v1/feeds/cs.LG",
                    endpoint["address"].as_str().unwrap()
                ))
                .bearer_auth(endpoint["token"].as_str().unwrap())
                .send()
                .unwrap();
            let status = response.status().as_u16();
            let body: serde_json::Value = serde_json::from_reader(response).unwrap();
            (status, body)
        });
        let (mut socket, _) = wait_for(|| upstream.accept().ok());
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(&mut socket);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert!(line.starts_with("GET /atom/cs.LG "));
        while line != "\r\n" {
            line.clear();
            assert_ne!(reader.read_line(&mut line).unwrap(), 0);
        }
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\n<feed>")
            .unwrap();

        assert!(
            Command::new("kill")
                .args(["-TERM", &server.id().to_string()])
                .status()
                .unwrap()
                .success()
        );
        let (status, body) = request.join().unwrap();
        assert_eq!(status, 503);
        assert_eq!(body["code"], "scheduler_stopped");
        assert!(wait_for(|| server.try_wait().unwrap()).success());
        assert!(!discovery.exists());
    }));
    let _ = server.kill();
    let _ = server.wait();
    result.unwrap();
}

mod signals {
    use super::*;
    use std::net::TcpStream;
    use std::path::PathBuf;
    use std::process::{Child, ExitStatus, Stdio};
    use std::time::{Duration, Instant};

    /// A foreground server, killed if a test leaves it running.
    struct Server {
        child: Child,
        discovery: PathBuf,
        address: String,
        _dir: tempfile::TempDir,
    }

    impl Server {
        /// `setup` is shell run before the server takes the shell's place.
        fn start(setup: &str) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let runtime = dir.path().join(".server");
            let child = std::process::Command::new("sh")
                .args(["-c", &format!(r#"{setup} exec "$0" serve"#)])
                .arg(env!("CARGO_BIN_EXE_bibx"))
                .env("BIBX_RUNTIME_DIR", &runtime)
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            let mut server = Self {
                child,
                discovery: runtime.join("server.json"),
                address: String::new(),
                _dir: dir,
            };
            let bytes = wait_for(|| fs::read(&server.discovery).ok());
            let endpoint: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            server.address = endpoint["address"].as_str().unwrap().into();
            server
        }

        fn send(&self, signal: &str) {
            let status = std::process::Command::new("kill")
                .args([format!("-{signal}"), self.child.id().to_string()])
                .status()
                .unwrap();
            assert!(status.success());
        }

        fn wait(&mut self) -> ExitStatus {
            wait_for(|| self.child.try_wait().unwrap())
        }
    }

    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    fn wait_for<T>(mut condition: impl FnMut() -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(value) = condition() {
                return value;
            }
            assert!(Instant::now() < deadline, "timed out waiting for server");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn each_stop_signal_shuts_down_cleanly() {
        for signal in ["INT", "TERM", "HUP"] {
            let mut server = Server::start("");
            server.send(signal);
            assert!(server.wait().success(), "SIG{signal}");
            assert!(!server.discovery.exists(), "SIG{signal}");
        }
    }

    #[test]
    fn an_ignored_hangup_stays_ignored() {
        let mut server = Server::start("trap '' HUP;");
        server.send("HUP");
        std::thread::sleep(Duration::from_millis(300));
        assert!(server.child.try_wait().unwrap().is_none());
        assert!(server.discovery.exists());
        server.send("TERM");
        assert!(server.wait().success());
    }

    #[test]
    fn a_second_signal_does_not_wait_for_open_connections() {
        let mut server = Server::start("");
        let mut stalled = TcpStream::connect(&server.address).unwrap();
        stalled.write_all(b"GET /v1/health HTTP/1.1\r\n").unwrap();
        // Let the server accept the connection and start reading it.
        std::thread::sleep(Duration::from_millis(300));

        server.send("TERM");
        wait_for(|| TcpStream::connect(&server.address).err());
        std::thread::sleep(Duration::from_millis(300));
        assert!(server.child.try_wait().unwrap().is_none());

        server.send("INT");
        assert_eq!(server.wait().code(), Some(1));
        assert!(!server.discovery.exists());
    }

    #[test]
    fn a_second_server_is_refused() {
        let server = Server::start("");
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_bibx"))
            .arg("serve")
            .env("BIBX_RUNTIME_DIR", server.discovery.parent().unwrap())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(
            String::from_utf8(output.stderr).unwrap(),
            format!(
                "error: a server is already running; see {}\n",
                server.discovery.display()
            )
        );
        assert!(server.discovery.exists());
    }
}
