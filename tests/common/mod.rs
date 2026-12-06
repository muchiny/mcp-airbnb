//! Helpers shared by the integration tests that talk to the real MCP server
//! over an in-memory duplex transport (`mod common;` in each test file).

#![allow(
    dead_code,
    reason = "compiled into every test binary, each of which uses its own subset; \
              `expect` would be unfulfilled in the binary that uses them all"
)]

use std::sync::Arc;
use std::time::Duration;

use mcp_airbnb::mcp::server::AirbnbMcpServer;
use mcp_airbnb::ports::airbnb_client::AirbnbClient;
use rmcp::model::{CallToolRequestParams, CallToolResult, ClientConfig};
use rmcp::service::RunningService;
use rmcp::{ClientHandler, RoleClient, ServiceExt};
use serde_json::{Value, json};
use tokio::io::{
    AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, Lines, ReadHalf, WriteHalf,
};
use tokio::task::JoinHandle;

/// How long a wire test waits for one answer before it fails.
const WIRE_TIMEOUT: Duration = Duration::from_secs(10);

/// A client that advertises no capabilities; enough to drive the server.
#[derive(Debug, Clone, Default)]
pub struct DummyClient;

impl ClientHandler for DummyClient {
    fn get_info(&self) -> ClientConfig {
        ClientConfig::default()
    }
}

/// A connected rmcp client plus the task that runs the server side.
pub struct Connected {
    pub client: RunningService<RoleClient, DummyClient>,
    server: JoinHandle<anyhow::Result<()>>,
}

impl Connected {
    /// Cancel the client and wait for the server task to finish.
    pub async fn shutdown(self) {
        let _ = self.client.cancel().await;
        let _ = self.server.await;
    }
}

/// Run `AirbnbMcpServer` over `backend` on one end of an in-memory duplex and
/// return the server task with the client end.
fn spawn_server(backend: Arc<dyn AirbnbClient>) -> (JoinHandle<anyhow::Result<()>>, DuplexStream) {
    let (server_transport, client_transport) = tokio::io::duplex(1 << 20);
    let server = AirbnbMcpServer::new(backend);
    let server = tokio::spawn(async move {
        server.serve(server_transport).await?.waiting().await?;
        anyhow::Ok(())
    });
    (server, client_transport)
}

/// Start `AirbnbMcpServer` over `backend` and complete the MCP handshake.
pub async fn connect(backend: Arc<dyn AirbnbClient>) -> Connected {
    let (server, client_transport) = spawn_server(backend);
    let client = DummyClient
        .serve(client_transport)
        .await
        .expect("the MCP initialize handshake should succeed");
    Connected { client, server }
}

/// A raw JSON-RPC connection to the real server: one JSON document per line
/// and no rmcp client in between. A test writes exactly what a client of a
/// given protocol revision would send and reads exactly what the server
/// answers, so it does not depend on which revisions rmcp's own client speaks.
pub struct Wire {
    lines: Lines<BufReader<ReadHalf<DuplexStream>>>,
    writer: WriteHalf<DuplexStream>,
    server: JoinHandle<anyhow::Result<()>>,
    next_id: u64,
}

impl Wire {
    /// Send one request and return the response that carries its id.
    /// Anything else the server writes meanwhile (notifications) is skipped.
    pub async fn request(&mut self, method: &str, params: Option<Value>) -> Value {
        self.next_id += 1;
        let id = json!(self.next_id);
        let mut message = json!({ "jsonrpc": "2.0", "id": id, "method": method });
        if let Some(params) = params {
            message["params"] = params;
        }
        let mut line = message.to_string();
        line.push('\n');
        self.writer
            .write_all(line.as_bytes())
            .await
            .expect("the server should still be reading");
        loop {
            let line = tokio::time::timeout(WIRE_TIMEOUT, self.lines.next_line())
                .await
                .unwrap_or_else(|_| panic!("no answer to {method} within {WIRE_TIMEOUT:?}"))
                .expect("the server output should be readable")
                .unwrap_or_else(|| {
                    panic!("the server closed its output before answering {method}")
                });
            let reply: Value =
                serde_json::from_str(&line).expect("the server should write one JSON per line");
            if reply.get("id") == Some(&id) && reply.get("method").is_none() {
                return reply;
            }
        }
    }

    /// Send one notification; the server answers nothing to it.
    pub async fn notify(&mut self, method: &str) {
        let mut line = json!({ "jsonrpc": "2.0", "method": method }).to_string();
        line.push('\n');
        self.writer
            .write_all(line.as_bytes())
            .await
            .expect("the server should still be reading");
    }

    /// Close the connection and wait for the server task to finish. The task
    /// must end on its own and without a panic. What it returns is not
    /// checked: a server whose connection closes before any session opened
    /// reports that as an error, and it is one.
    pub async fn shutdown(self) {
        let Self {
            lines,
            writer,
            server,
            ..
        } = self;
        drop(writer);
        drop(lines);
        let _served = tokio::time::timeout(WIRE_TIMEOUT, server)
            .await
            .expect("the server task should end when the connection closes")
            .expect("the server task should not panic");
    }
}

/// Start `AirbnbMcpServer` over `backend` and return the raw connection to it.
/// Nothing is sent: the first request of the test opens the conversation.
pub fn connect_wire(backend: Arc<dyn AirbnbClient>) -> Wire {
    let (server, client_transport) = spawn_server(backend);
    let (reader, writer) = tokio::io::split(client_transport);
    Wire {
        lines: BufReader::new(reader).lines(),
        writer,
        server,
        next_id: 0,
    }
}

/// The `_meta` a stateless request carries since 2026-07-28: the protocol
/// revision it speaks, the client capabilities and the client identity.
pub fn request_meta(version: &str) -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": version,
        "io.modelcontextprotocol/clientCapabilities": {},
        "io.modelcontextprotocol/clientInfo": { "name": "wire-test", "version": "0" },
    })
}

/// Build `tools/call` parameters from a JSON object literal.
pub fn tool_call(name: &str, args: serde_json::Value) -> CallToolRequestParams {
    match args {
        serde_json::Value::Object(map) => {
            CallToolRequestParams::new(name.to_string()).with_arguments(map)
        }
        other => panic!("tool arguments must be a JSON object, got {other}"),
    }
}

/// Concatenate every text block of a tool result.
pub fn text_of(result: &CallToolResult) -> String {
    result
        .content
        .iter()
        .filter_map(|content| content.as_text())
        .map(|text| text.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}
