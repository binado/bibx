pub fn run() -> anyhow::Result<()> {
    rxv_server::serve(|ready| {
        eprintln!(
            "JSON API at http://{0}/v1, MCP at http://{0}/mcp. Discovery file: {1}",
            ready.address,
            ready.discovery.display()
        );
    })
}
