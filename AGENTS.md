# mcpui

A desktop UI built on the mcpc CLI for browsing and calling MCP servers, written in Rust and Rune.

## Releases

Push an annotated `vMAJOR.MINOR.PATCH` tag whose version matches `Cargo.toml`; only stable versions release. `.github/workflows/release.yaml` rejects lightweight tags through the GitHub API, checks the tag against `Cargo.toml`, and calls `.github/workflows/ci.yaml` with `sign: true` and `app_version` set to the tag's version. It publishes the macOS disk image and the three Linux and Windows archives as `mcpui-<tag>-<os>-<arch>.<ext>` (`mcpui-v0.4.0-macos-arm64.dmg`, `mcpui-v0.4.0-linux-x64.tar.gz`, `mcpui-v0.4.0-linux-arm64.tar.gz`, `mcpui-v0.4.0-windows-x64.zip`) with `SHA256SUMS` covering all four, titled with the tag and with GitHub-generated notes. The macOS leg runs on `macos-26` with Xcode 26.6.

Then it publishes the Sparkle update feed. After stapling the disk image, the macOS leg of `ci.yaml` signs it with Sparkle's `sign_update` (from `scripts/sparkle.sh`, so it matches the linked framework), verifies the signature, and passes `ed_signature`, `length`, `bundle_version`, `minimum_system_version`, and `version` up through the reusable workflow's outputs. The publishing job renders the generated notes to HTML through GitHub's markdown API, writes `appcast.xml` with `scripts/appcast.sh`, attaches it to the release (outside `SHA256SUMS`), and runs `gh workflow run pages.yaml --ref main`. Sparkle compares `CFBundleVersion`, which is why it must keep increasing. Every release is stable, so every release reaches the feed.

`scripts/bundle-mac.sh` stamps the bundle's `CFBundleShortVersionString` from `APP_VERSION` (default: the `Cargo.toml` version) and `CFBundleVersion` with the UTC build time as `YYYYMMDDHHMMSS`; `assets/Info.plist` carries neither key. It is the only step that signs the Mac app. It signs with `CODESIGN_IDENTITY`, or ad hoc when that is unset, always with the hardened runtime, so local and pull request builds need no credentials. In a release, the macOS job imports the Developer ID certificate into a temporary keychain before bundling, then notarizes, staples, and checks the app with `spctl` before packaging it. The bundle ID is `tech.maxanderson.mcpui`.

### Disk image

The disk image is the only macOS asset, for both downloads and Sparkle updates. Its contract: the volume is named `mcpui`, is APFS in the lzfse-compressed `ULFO` format, read-only and unencrypted, and its root holds exactly the signed, notarized and stapled `mcpui.app` and a symlink named `Applications` pointing at `/Applications`, with no background, `.DS_Store` layout, hidden files or license agreement. Stapling the app before packaging lets a copied app pass Gatekeeper offline. `scripts/build-dmg.sh <app> <dmg>` builds this layout from an already-built app with `ditto` and `hdiutil` and does not sign or notarize, so local builds and the release produce the same image:

```sh
cargo build --release
sh scripts/bundle-mac.sh
bash scripts/build-dmg.sh target/mcpui.app target/mcpui.dmg
```

The release order in the macOS leg of `ci.yaml` is: notarize and staple the app, build the disk image, sign it with the Developer ID (`codesign --timestamp`, without the hardened runtime option, which applies only to code), notarize and staple it, check that `spctl -a -t open --context context:primary-signature` reports `Notarized Developer ID`, mount it read-only to check its root and run `codesign --verify --strict --deep` and `spctl` on the mounted app, then sign it with Sparkle's `sign_update`. Stapling changes the file, so the Sparkle signature comes last. Pull request and `main` builds run the same script on the ad hoc app and check the layout and the app's signature, but skip signing the image, notarization and the Gatekeeper checks.

### Sparkle

mcpui updates itself on macOS with Sparkle 2.11.0. `scripts/sparkle.sh` downloads the release tarball once into the gitignored `.cache/sparkle/`, checks its SHA-256, and prints the directory. `build.rs` runs it for macOS targets only and links `Sparkle.framework` with two rpaths: `@executable_path/../Frameworks` for the bundle and the cache for `cargo run` and `cargo test`. Windows and Linux builds skip all of it, and `src/updater.rs` (the `SPUStandardUpdaterController` wrapper, driven through `objc2`) compiles only on macOS. It starts only in a bundle whose Info.plist has `SUFeedURL`, so `cargo run` shows no update controls. Scheduled update alerts use Sparkle's gentle reminders: Sparkle shows its alert only when it can take focus, and otherwise the title bar shows "Update to X.Y.Z". The app menu has Check for Updates…, the command palette has Check for updates, and Manage mcpc has the Updates section with the installed version and the automatic check and install switches.

`bundle-mac.sh` embeds `Sparkle.framework` in `Contents/Frameworks` without its XPC services, which only sandboxed apps use, removes the cache rpath from the bundled executable, and signs Sparkle's `Versions/B/Autoupdate` and `Versions/B/Updater.app`, then the framework, then the app. Do not sign with `--deep`. An ad hoc build signs the app with `assets/ad-hoc.entitlements`, which disables library validation, because the hardened runtime otherwise refuses to load an ad hoc framework; Developer ID builds share one Team ID and do not need it. Sparkle 2.11.0 requires macOS 12, which `LSMinimumSystemVersion` states.

Changing these strands every installed copy on its current version, because each copy polls this feed and verifies updates against this key:

- `SUFeedURL` `https://mcpui.maxanderson.tech/updates/macos/appcast.xml` and `SUPublicEDKey` in `assets/Info.plist`. The private half is the `SPARKLE_ED_PRIVATE_KEY` secret, shared by all of Max's Mac apps.

`site/` is the static site at `https://mcpui.maxanderson.tech`, deployed by `.github/workflows/pages.yaml` on pushes to `site/` on `main` and on dispatch. `/` is a placeholder; `/updates/macos/appcast.xml` is added at deploy time from the latest release. Pages serves only deployments from `main`, so the deploy job skips every other ref and the release dispatches it on `main` instead of calling it.

### Release signing

Signed releases need these repository secrets and variables:

| Kind | Name | Contents |
| --- | --- | --- |
| secret | `DEVELOPER_ID_P12` | Base64 of the `.p12` holding the Developer ID Application identity |
| secret | `DEVELOPER_ID_P12_PASSWORD` | The `.p12` export password |
| secret | `APP_STORE_CONNECT_API_KEY` | The raw text of the App Store Connect API `.p8` key |
| variable | `APP_STORE_CONNECT_API_KEY_ID` | The key's Key ID |
| variable | `APP_STORE_CONNECT_API_ISSUER_ID` | The Issuer ID |
| secret | `SPARKLE_ED_PRIVATE_KEY` | The Sparkle EdDSA private key, as exported by `generate_keys -x` |

`release.yaml` passes the four secrets to `ci.yaml` explicitly. The release fails at its first macOS step if any of the six is missing.
