# mcpui

> [!WARNING]
> This project is a work in progress. It is still being built and is not ready for use.

mcpui is a native workbench for testing MCP servers. Choose a tool, edit its arguments as a form or JSON, and compare the response with the command that produced it. The app uses [mcpc](https://github.com/apify/mcpc) for every server operation. Sessions and OAuth profiles are shared with your terminal.

![The local lab running a temperature conversion in mcpui](assets/workbench.png)

## Install

The [Desktop builds workflow](https://github.com/MaxAnderson95/mcpui/actions/workflows/build.yml) produces archives for macOS on Apple silicon, Windows x64, and Linux x64 and arm64. Download the artifact for your platform from a successful run. Extract the archive, then open `mcpui.app` or run `mcpui` (`mcpui.exe` on Windows). The macOS bundle is ad hoc signed and has no Apple notarization. Linux needs a desktop session and a Vulkan driver.

Install Node.js 22.12 or newer and mcpc. The version used for development is 0.8.0:

```sh
npm install -g @apify/mcpc@0.8.0
mcpc --json
```

On macOS, `brew install mcpc` also works. If a desktop launch can't find mcpc, set `MCPUI_MCPC` to its absolute path. On Windows, mcpui looks for the npm installation under `%APPDATA%\npm` and runs its entry point with `node.exe` directly. `MCPC_HOME_DIR` selects an alternate mcpc data directory.

## Try a request

Choose **Try the local lab**. mcpc starts the bundled practice server with Node.js in a session named `@mcpui-lab`. Select `convert_temperature` and press **Call tool**. The default input of 21 °C returns 69.8 °F. Change the number, switch to JSON, and send again. **History** reopens an earlier request with its response. Try `return_error` to see how a tool failure differs from a failed connection.

The lab stays available in mcpc after you quit. Close it in **Manage mcpc** or run `mcpc close @mcpui-lab`.

## Connect your own server

- **HTTP:** enter the endpoint. For OAuth, choose **Sign in**, authorize in your browser, then connect with the saved profile. Advanced settings include scopes, enterprise sign-in, signing key paths, headers, a protocol pin, a proxy listener and TLS verification.
- **Config file:** choose an MCP config and append `:entry` for a single server, for example `~/.vscode/mcp.json:filesystem`. Leave the name blank to connect a whole file. A named stdio entry runs its command. Only open configs you trust.
- **Discover:** mcpc searches its standard config locations and connects the entries it finds. Bulk stdio requires an explicit opt-in.

**Manage mcpc** restarts and closes sessions, manages profiles and runs cleanup. These operations affect the CLI and other clients using the same mcpc directory. Closing mcpui leaves sessions running.

## Inspect and debug

Use the sidebar to browse tools, prompts, resources, URI templates, skills and tasks. The **…** menu beside Send has related actions, including prompt and template completion, resource subscriptions, and task results or cancellation. Load and save argument objects, export schemas and responses, or copy a command for your shell. The app sends JSON arguments to mcpc on standard input.

**Options** sets the request timeout, diagnostics, schema validation and task execution mode. Use **Detach** to get a task ID without waiting. **Stop** ends the local command; the server may keep working. Cancel a remote task from **Tasks** or **Server**.

**Server** has the complete command list for the selected session, including ping, discovery, search across sessions, logging level and logs. Live logs refresh the selected window of records every 1.5 seconds. Availability depends on the server's capabilities.

The response time includes the CLI process. The byte count measures the formatted JSON. Large responses are paged in 64 KiB chunks; copying or saving includes the full tab or response. The bridge limits stdout to 16 MiB and stderr to 1 MiB. Use a resource's destination file for larger downloads.

History is in memory, up to 40 requests, evicting older entries when their combined output exceeds 16 MiB. Logs, exported files, clipboard contents and request arguments can contain sensitive data. HTTP headers pass through a temporary mcpc config removed after the command exits. For long-lived credentials, use an mcpc profile or a trusted config with environment references.

Use the CLI for experimental x402 payments and wallet changes, bearer-protected proxies, and OAuth grants that require passing a client secret. The app can inspect wallet information and use sessions established in the CLI.

## Shortcuts

Use Command on macOS and Ctrl on Windows or Linux.

| Shortcut | Action |
| --- | --- |
| Command-K | Find a command, session or loaded tool |
| Command-Enter | Send the current request or submit the connection |
| Command-N | New connection |
| Command-F | Filter the current list |
| Command-1 through Command-8 | Switch sidebar sections |
| Command-B | Toggle the sidebar |
| Command-R | Refresh the current list |

## Build

The Rust app pins [Rune](https://github.com/anomalyco/rune) and [Anomaly's Rune UI library](https://github.com/anomalyco/anomaly-rune-ui) together. CI uses Rust 1.99.1. On Linux, install `libwayland-dev`, `libxkbcommon-dev` and `libvulkan1` or your distribution's equivalents.

```sh
cargo build --release --locked
cargo test --locked
cargo test --locked -- --ignored
```

The last command uses a real mcpc installation and creates a temporary, isolated lab session. On macOS, `sh scripts/bundle-mac.sh` packages the release binary as `target/mcpui.app`.

Debug builds include Rune's offscreen tools. Run `cargo run -- --list-scenes` to see the fixtures, or `cargo run -- --snap target/workbench.png --scene workbench --settle` to render one.
