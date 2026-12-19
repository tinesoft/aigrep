# rmcp 3.x cheat sheet (verified against rmcp 3.16.0)

Research for `.scratch/mcp-server/spec.md`, checked on 2026-12-18. Everything below was compiled and
run in a throwaway probe crate (server, duplex client tests in both lifecycles, stdio `main`) and read
from the rmcp 3.16.0 and rmcp-macros sources. `crates/aigrep-mcp` is the working example now: read it
for how these pieces fit together. Read this file before you upgrade rmcp or add a tool or prompt.

## Version, MSRV, features

- Latest: **rmcp 3.16.0** (2026-12-17), rmcp-macros pinned to the same exact version.
- `rust-version = "1.88"`: matches the workspace's 1.88, but its dependencies can need more:
  `uuid` 1.29 needs 1.89, so `Cargo.lock` holds 1.26.1. CI's "Minimum Rust version" job checks this.
- Feature names (they exist as the spec writes them): `server`, `macros`, `transport-io`, `schemars`, `client`.
  - `server` already turns on `schemars` and `transport-async-rw`. Listing `schemars` again does no harm.
  - Defaults are `base64, chrono, macros, server, skill-digest`. To leave chrono out (RUSTSEC-2026-0543 is
    mentioned in the README): `default-features = false, features = ["server","macros","transport-io","schemars"]`.
    That set works (`base64` is only needed for binary content).
  - `transport-io` turns on tokio `io-std` + `net`. rmcp itself needs tokio `sync`, `rt`, `macros`, `time`.
- schemars **1.x** (`schemars = "1"`), not 0.8. rmcp re-exports it as `rmcp::schemars`.

```toml
[dependencies]
rmcp = { version = "3.16", features = ["server", "macros", "transport-io", "schemars"] }
tokio = { version = "1", features = ["rt", "macros", "io-std", "sync", "time"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
schemars = "1"
[dev-dependencies]
rmcp = { version = "3.16", features = ["client"] }
tokio = { version = "1", features = ["rt-multi-thread"] }   # only if tests use the default #[tokio::test] multi-thread; plain #[tokio::test] is current_thread and needs only "rt"
```

Without `rt-multi-thread`, `main` must be `#[tokio::main(flavor = "current_thread")]`. `spawn_blocking`
works on a current_thread runtime.

## Server: tools + prompts on one struct

```rust
use rmcp::{
    handler::server::{router::{prompt::PromptRouter, tool::ToolRouter},
                      tool::schema_for_output, wrapper::Parameters},
    model::{CallToolResult, ContentBlock, GetPromptResult, PromptMessage, Role, RequestMetaObject},
    prompt, prompt_handler, prompt_router, service::RequestContext, tool, tool_handler, tool_router,
    ErrorData, RoleServer, ServerHandler,
};

#[derive(Clone)]
pub struct Server { tool_router: ToolRouter<Self>, prompt_router: PromptRouter<Self>, /* Arc state */ }

#[tool_router]
impl Server {
    pub fn new() -> Self { Self { tool_router: Self::tool_router(), prompt_router: Self::prompt_router() } }

    /// Doc comment = tool description (or use description = "...").
    #[tool(
        output_schema = schema_for_output::<EchoOut>(),     // REQUIRED when returning CallToolResult
        annotations(read_only_hint = true, destructive_hint = false,
                    idempotent_hint = true, open_world_hint = false)
    )]
    async fn echo(
        &self,
        Parameters(input): Parameters<EchoIn>,   // input schema comes from this type
        meta: RequestMetaObject,                 // the request's `_meta` (extractor)
        ctx: RequestContext<RoleServer>,         // full context (peer, meta, ct, extensions)
    ) -> Result<CallToolResult, ErrorData> { ... }

    /// A no-arg tool gets `{"type":"object","properties":{}}`.
    #[tool(annotations(read_only_hint = true))]
    async fn list_sources(&self) -> Result<CallToolResult, ErrorData> { ... }
}

#[prompt_router]
impl Server {
    /// Prompt description.
    #[prompt(name = "recall")]
    async fn recall(&self, Parameters(a): Parameters<RecallArgs>) -> Result<GetPromptResult, ErrorData> {
        Ok(GetPromptResult::new(vec![PromptMessage::new_text(Role::User, "...")]).with_description("..."))
    }
}

// Stack both. The auto get_info enables tools + prompts.
#[tool_handler(router = self.tool_router, name = "aigrep-mcp", instructions = "...")]
#[prompt_handler(router = self.prompt_router)]
impl ServerHandler for Server {}
```

- **Set `name = "aigrep-mcp"` on `#[tool_handler]`.** Without it, the generated `get_info` calls
  `Implementation::from_build_env()`, which expands `env!` inside rmcp and reports
  `serverInfo: {name: "rmcp", version: "3.16.0"}`. With `name` set, the version is your crate's `CARGO_PKG_VERSION`.
  You can also write `fn get_info(&self) -> ServerConfig` by hand, and then the macro skips its own.
- The tool name defaults to the fn name (`list_sources`). That gives the spec's snake_case names for free.
- Extractors you can add as extra params, in any order after `&self`: `Parameters<T>`, `RequestMetaObject`,
  `RequestContext<RoleServer>`, `Peer<RoleServer>`, `CancellationToken`, `Extensions`, `Extension<T>`.
- Async tool bodies must be `Send` (the macro boxes them as `Send` futures).
- Tool metadata fn: `Server::echo_tool_attr() -> rmcp::model::Tool` (good for unit tests of annotations).
- Prompt arguments come from the `Parameters<T>` struct: field doc comments become descriptions, and
  `Option<String>` becomes `required: false`. Values are strings on the wire. Output seen:
  `[{"name":"project","description":"…","required":false},{"name":"topic","description":"…","required":true}]`.
  A missing required arg gives a JSON-RPC error -32602 "Failed to parse parameters: missing field `topic`".

## Results: readable text + structuredContent

`Json<T>` puts `serde_json::to_string(T)` in the text block. The spec wants human text, so build the
result yourself. `CallToolResult` is `#[non_exhaustive]`, so use a constructor and then set the pub fields:

```rust
let mut r = CallToolResult::success(vec![ContentBlock::text(text)]);
r.structured_content = Some(serde_json::to_value(&out).map_err(|e| ErrorData::internal_error(e.to_string(), None))?);
Ok(r)
```

- With a plain `CallToolResult` return type you **must** give `output_schema = schema_for_output::<Out>()`.
  The macro infers outputSchema only from `Json<T>` / `Result<Json<T>, E>`.
- `schema_for_output` describes the **serialize** contract: `Option<T>` without `skip_serializing_if`
  becomes `"type": ["T","null"]` and is listed in `required`. Seen:
  `"required":["indexedAt","indexing","echoed","caller"]`. Good for the `{indexedAt: null}` envelope.
- rmcp does **not** validate structuredContent against outputSchema on either side. The tests must
  validate it themselves (e.g. with the `jsonschema` crate as a dev-dep). The Inspector does not check it either.
- Use `#[serde(rename_all = "camelCase")]` on output structs (`indexedAt`, `harnessName`, `hitCount`…).
- Inspector `--strict` prints *warnings* (not errors) for `["T","null"]` types. Exit code stays 0, and the
  summary is "0 errors, 4 warnings". To get rid of them on inputs, use non-Option fields with `#[serde(default)]`.
- Older peers (< 2026-07-28) lose outputSchema/structuredContent when the schema root is not an object.
  Ours are objects, so this doesn't matter here.

## isError results vs protocol errors

```rust
return Ok(CallToolResult::error(vec![ContentBlock::text("Unknown harness `xyz`. Valid: cla, cdx, …")]));
```
- Serializes `"isError": true` with no structuredContent. That is fine: outputSchema validation only applies to
  non-error results.
- Bad argument *types* (serde failure in `Parameters<T>`) also come back as an `isError: true` tool result,
  with text "failed to deserialize parameters: invalid type: integer `5`, expected a string". This was
  verified, so it is not a JSON-RPC error. A serde message can quote the bad *argument* value, but never
  transcript text.
- An unknown tool name gives a JSON-RPC error (-32602 "tool not found").
- The spec's own validation errors (regex, before<after, harness code, session ref) are semantic.
  Validate them in the handler and return `CallToolResult::error`.

## Per-request `_meta` (calling Session exclusion)

```rust
// meta: RequestMetaObject (newtype over MetaObject(JsonObject))
let thread = meta.0 .0.get("threadId").and_then(|v| v.as_str());                 // Codex
let opc    = meta.0 .0.get("ai.opencode/sessionID").and_then(|v| v.as_str());    // opencode
let cpv    = meta.0 .0.get("vscode.conversationId").and_then(|v| v.as_str());    // Copilot VS Code
```
`RequestMetaObject` also derefs to a map (`meta.get("…")`, as its own tests do). `ctx.meta` is the same object.

## Client info (`clientInfo`)

```rust
let client: Option<rmcp::model::Implementation> = ctx.client_info(); // .name, .version
```
**Use `ctx.client_info()`, not only `ctx.peer.peer_info()`.** rmcp 3.x speaks protocol **2026-07-28**,
which has **no `initialize`**: the client sends `server/discover`, then each request carries
`_meta["io.modelcontextprotocol/clientInfo"]`. `client_info()` reads the per-request meta first and falls
back to the legacy initialize peer info. Both lifecycles were checked: a legacy `serve()` client and a
`ClientLifecycleMode::Discover` client both showed up through `ctx.client_info()`. So the spec's "`initialize`'s
`clientInfo`" means "the client info of the request", which can differ per request. Hosts still mostly
use legacy initialize (2025-06-18 / 2025-11-25). Also note `ProtocolVersion::LATEST_WITH_INITIALIZE = 2025-11-25`.

## stdio main + startup hook

```rust
use rmcp::{transport::stdio, ServiceExt};
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // --version / --help handled before this
    let server = Server::new(env, SystemClock);
    let running = server.clone().serve(stdio()).await?;   // returns once initialize (or 1st stateless request) is done
    server.start_background_rescan();                     // don't await it
    running.waiting().await?;
    Ok(())
}
```
- `serve()` waits for the handshake, so code after it runs "once the transport connects". The handshake
  never waits on your rescan. Spawning the rescan *before* `serve()` also works (and wins time).
  `ServerHandler::on_initialized` is the third option, but legacy clients are the only ones that send it.
- `rmcp::transport::stdio_pipes()` is a non-blocking Linux variant. Plain `stdio()` is enough here.
- rmcp logs through `tracing`. Nothing goes to stdout unless you set up a subscriber that writes to stdout. Send logs to stderr.
- Verified raw stdio exchange (legacy init → tools/call with `_meta.threadId`) works.

## In-process tests over `tokio::io::duplex`

```rust
use rmcp::{model::{CallToolRequestParams, ClientCapabilities, ClientConfig, GetPromptRequestParams,
                   Implementation, RequestMetaObject}, ServiceExt};

let (s, c) = tokio::io::duplex(1 << 20);                    // use a big buffer for big results
let server = Server::new(env, clock);
let srv = tokio::spawn(async move { server.serve(s).await.unwrap().waiting().await });
// `ClientInfo` is a deprecated alias of ClientConfig; ClientConfig implements ClientHandler. `()` works too.
let client = ClientConfig::new(ClientCapabilities::default(), Implementation::new("codex-mcp-client", "1.0"))
    .serve(c).await.unwrap();

let tools = client.list_all_tools().await?;                 // Vec<Tool>: name, input_schema, output_schema, annotations
let mut p = CallToolRequestParams::new("search_sessions")
    .with_arguments(serde_json::json!({"text":"retry"}).as_object().unwrap().clone());
let mut meta = RequestMetaObject::new();
meta.0 .0.insert("threadId".into(), serde_json::json!("019a…"));
p.meta = Some(meta);                                         // no with_meta builder on CallToolRequestParams
let r: rmcp::model::CallToolResult = client.call_tool(p).await?; // r.content, r.structured_content, r.is_error
let prompts = client.list_all_prompts().await?;
let g = client.get_prompt(GetPromptRequestParams::new("recall")
    .with_arguments(serde_json::json!({"topic":"x"}).as_object().unwrap().clone())).await?;
client.cancel().await?;
```
- Stateless 2026-07-28 client:
  `cfg.serve_with_lifecycle(c, ClientLifecycleMode::Discover { preferred_versions: vec![ProtocolVersion::V_2026_07_28] })`
  (needs `use rmcp::{ClientLifecycleMode, ClientServiceExt}`).
- Text content: `r.content[0].as_text().unwrap().text`.
- Wire JSON of a result: `serde_json::to_value(&r)` gives `{"content":[…],"structuredContent":{…},"isError":false}`.
  It adds `"resultType":"complete"` on 2026-07-28. Strip it before insta snapshots, or snapshot `structured_content` only.
