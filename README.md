<p align="center"><img src="assets/mcpui.svg" width="104" alt=""></p>
<h1 align="center">mcpui</h1>

Test MCP servers from your desktop. Fill in a form or edit JSON, run a tool, and inspect the response. You can replay requests from history or copy the equivalent [mcpc](https://github.com/apify/mcpc) command to your terminal.

![mcpui showing a tool’s inputs, response time and JSON result](assets/workbench.png)

## Install

1. Install [Node.js](https://nodejs.org/) 22.12 or newer, then run `npm install -g @apify/mcpc@0.8.0`. On macOS you can also use `brew install mcpc`.
2. Download the [latest release](https://github.com/MaxAnderson95/mcpui/releases/latest) for your computer.

| Download | Run |
| --- | --- |
| [macOS · Apple silicon](https://github.com/MaxAnderson95/mcpui/releases/latest): `mcpui-v<version>-macos-arm64.dmg` | Open the disk image, drag mcpui onto the Applications folder, then close the window and eject the disk image. |
| [Windows · x64](https://github.com/MaxAnderson95/mcpui/releases/latest): `mcpui-v<version>-windows-x64.zip` | Extract the archive and open `mcpui.exe`. |
| [Linux](https://github.com/MaxAnderson95/mcpui/releases/latest): `mcpui-v<version>-linux-x64.tar.gz` or `mcpui-v<version>-linux-arm64.tar.gz` | Extract the archive and run `./mcpui` in a desktop session with a Vulkan driver. |

The Mac app and its disk image are signed with a Developer ID and notarized by Apple, so they open without a security warning.

On macOS 12 or newer, mcpui updates itself with [Sparkle](https://sparkle-project.org). It checks for a new release once a day and asks before installing one; when an update arrives while you are working elsewhere, the title bar shows "Update to X.Y.Z" instead of interrupting. Choose **mcpui › Check for Updates…** to check now, and find the switches for automatic checks and automatic installs under **Manage mcpc › Updates**. Copies older than the first release with Sparkle do not update themselves, so download that release by hand once. Windows and Linux builds do not update themselves.

## Try it

Choose **Try the local lab**, then **Call tool**. The built-in example converts 21 °C to 69.8 °F. No account needed.

To use your own server, choose **Connect a server** and enter its URL or select a trusted MCP config file. Existing mcpc sessions and sign-ins are shared with the app, which reconnects dropped sessions on its own. Sessions stay open when you quit; close them in **Manage mcpc**.

Press **⌘K** on macOS or **Ctrl+K** on Windows and Linux to find a tool, session or command.
