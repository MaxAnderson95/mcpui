# mcpui

A desktop UI built on the mcpc CLI for browsing and calling MCP servers, written in Rust and Rune.

## Releases

Push an annotated `v<version>` tag whose version matches `Cargo.toml` and `CFBundleShortVersionString` in `assets/Info.plist`. `.github/workflows/release.yml` validates the tag, calls `.github/workflows/build.yml` with `sign: true` to build all four desktop archives, and publishes them with `SHA256SUMS`.

`scripts/bundle-mac.sh` is the only step that signs the Mac app. It signs with `CODESIGN_IDENTITY`, or ad hoc when that is unset, always with the hardened runtime, so local and pull request builds need no credentials. In a release, the macOS job imports the Developer ID certificate into a temporary keychain before bundling, then notarizes, staples, and checks the app with `spctl` before zipping it. The bundle ID is `tech.maxanderson.mcpui`.

### Release signing

Signed releases need these repository secrets and variables:

| Kind | Name | Contents |
| --- | --- | --- |
| secret | `DEVELOPER_ID_P12` | Base64 of the `.p12` holding the Developer ID Application identity |
| secret | `DEVELOPER_ID_P12_PASSWORD` | The `.p12` export password |
| secret | `APP_STORE_CONNECT_API_KEY` | The raw text of the App Store Connect API `.p8` key |
| variable | `APP_STORE_CONNECT_API_KEY_ID` | The key's Key ID |
| variable | `APP_STORE_CONNECT_API_ISSUER_ID` | The Issuer ID |

`release.yml` passes the three secrets to `build.yml` explicitly. The release fails at its first macOS step if any of the five is missing.
