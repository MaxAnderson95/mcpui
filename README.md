<p align="center"><img src="assets/mcpui.svg" width="104" alt=""></p>
<h1 align="center">mcpui</h1>

Test MCP servers from your desktop. Fill in a form or edit JSON, run a tool, and inspect the response. You can replay requests from history or copy the equivalent [mcpc](https://github.com/apify/mcpc) command to your terminal.

![mcpui showing a tool’s inputs, response time and JSON result](assets/workbench.png)

## Install

1. Install [Node.js](https://nodejs.org/) 22.12 or newer, then run `npm install -g @apify/mcpc@0.8.0`. On macOS you can also use `brew install mcpc`.
2. Download the [latest release](https://github.com/MaxAnderson95/mcpui/releases/latest) for your computer and extract the archive.

| Download | Run |
| --- | --- |
| [macOS · Apple silicon](https://github.com/MaxAnderson95/mcpui/releases/latest/download/mcpui-macos-arm64.zip) | Drag `mcpui.app` to Applications. |
| [Windows · x64](https://github.com/MaxAnderson95/mcpui/releases/latest/download/mcpui-windows-x64.zip) | Open `mcpui.exe`. |
| [Linux · x64](https://github.com/MaxAnderson95/mcpui/releases/latest/download/mcpui-linux-x64.tar.gz) or [arm64](https://github.com/MaxAnderson95/mcpui/releases/latest/download/mcpui-linux-arm64.tar.gz) | Run `./mcpui` in a desktop session with a Vulkan driver. |

The Mac app is ad hoc signed and not notarized. If macOS blocks it, follow [Apple’s instructions for opening an app you trust](https://support.apple.com/en-us/102445).

## Try it

Choose **Try the local lab**, then **Call tool**. The built-in example converts 21 °C to 69.8 °F. No account needed.

To use your own server, choose **Connect a server** and enter its URL or select a trusted MCP config file. Existing mcpc sessions and sign-ins are shared with the app. Sessions stay open when you quit; close them in **Manage mcpc**.

Press **⌘K** on macOS or **Ctrl+K** on Windows and Linux to find a tool, session or command.
