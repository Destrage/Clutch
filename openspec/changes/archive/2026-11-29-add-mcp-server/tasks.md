# Tasks: add-mcp-server

## 1. Server
- [x] 1.1 `estream-api::mcp`: Streamable HTTP endpoint on 127.0.0.1 with bearer token (Host and Origin checks, sessions, JSON responses)
- [x] 1.2 Queue tool calls to `Mcp::tick` and answer through `Studio` / the command bus
- [x] 1.3 Settings: enable, port, token (new token), allow going live and stopping outputs
- [x] 1.4 `clutch --mcp-stdio` bridge

## 2. Tools
- [x] 2.1 Read tools: status, setups, canvases, scenes, sources, stats, health
- [x] 2.2 Scene/source tools: switch scene, visibility, text, volume, mute
- [x] 2.3 Clip and output tools, with destructive annotations and the allow-outputs gate
- [x] 2.4 No tool returns stream keys, tokens or passwords (test)

## 3. UI
- [x] 3.1 Settings → Remote control → AI assistants (MCP), Copy connection, Copy as command, New token
- [x] 3.2 Status bar indicator while a client is connected; action log lines

## 4. Check
- [x] 4.1 Tests over real HTTP against a headless engine (auth, rebinding, sessions, each kind of tool, permission gate, secrets)
- [x] 4.2 In-app check on Windows: stdio bridge against a running Clutch (initialize, tools/list, status, errors, permission refusal, error when Clutch is closed); settings section and status bar indicator
- [ ] 4.3 Connect a real assistant (Claude Desktop, Claude Code, Cursor) over HTTP and stdio and run each tool
- [ ] 4.4 Check the stdio bridge on Linux and macOS (token storage there is the keyring)
