# mcpui

A desktop UI built on the mcpc CLI for browsing and calling MCP servers, written in Rust and Rune.

## Releases

Push an annotated `vMAJOR.MINOR.PATCH` tag whose version matches `Cargo.toml`; only stable versions release. `.github/workflows/release.yaml` rejects lightweight tags through the GitHub API, checks the tag against `Cargo.toml`, and calls `.github/workflows/ci.yaml` with `sign: true` and `app_version` set to the tag's version. It publishes the four archives as `mcpui-<tag>-<os>-<arch>.<ext>` (for example `mcpui-v0.2.0-linux-x64.tar.gz`) with `SHA256SUMS`, titled with the tag and with GitHub-generated notes. The macOS leg runs on `macos-26` with Xcode 26.6.

`scripts/bundle-mac.sh` stamps the bundle's `CFBundleShortVersionString` from `APP_VERSION` (default: the `Cargo.toml` version) and `CFBundleVersion` with the UTC build time as `YYYYMMDDHHMMSS`; `assets/Info.plist` carries neither key. It is the only step that signs the Mac app. It signs with `CODESIGN_IDENTITY`, or ad hoc when that is unset, always with the hardened runtime, so local and pull request builds need no credentials. In a release, the macOS job imports the Developer ID certificate into a temporary keychain before bundling, then notarizes, staples, and checks the app with `spctl` before zipping it. The bundle ID is `tech.maxanderson.mcpui`.

### Release signing

Signed releases need these repository secrets and variables:

| Kind | Name | Contents |
| --- | --- | --- |
| secret | `DEVELOPER_ID_P12` | Base64 of the `.p12` holding the Developer ID Application identity |
| secret | `DEVELOPER_ID_P12_PASSWORD` | The `.p12` export password |
| secret | `APP_STORE_CONNECT_API_KEY` | The raw text of the App Store Connect API `.p8` key |
| variable | `APP_STORE_CONNECT_API_KEY_ID` | The key's Key ID |
| variable | `APP_STORE_CONNECT_API_ISSUER_ID` | The Issuer ID |

`release.yaml` passes the three secrets to `ci.yaml` explicitly. The release fails at its first macOS step if any of the five is missing.
