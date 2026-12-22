# Homebase in the macOS Share menu

The provider is a sandboxed macOS Share extension for a web link or plain
text. **Review in Homebase** sends the selected content to the containing app's
local capture review. **Save to Inbox** is a separate action in Homebase.
Files can be picked, dropped, or pasted into the existing Capture form.

## Build and verify

From the repository root, create a fresh macOS app bundle with the Tauri CLI.
Embed the provider before distribution or notarization:

```sh
npm run tauri -- build --bundles app
sh platform/macos/share-extension/embed.sh src-tauri/target/release/bundle/macos/Homebase.app
```

The second command builds for the host bundle's architectures, copies
`HomebaseShare.appex` into `Contents/PlugIns`, signs the extension and re-signs
the containing app. Omit the optional second argument for an ad-hoc test
bundle. For distribution, pass the same configured Developer ID signing identity
for the containing app and extension, then notarize the finished bundle.
The script uses an installed Xcode when available. `DEVELOPER_DIR` overrides
that selection.

To exercise the Swift transport without opening an app or changing system settings,
compile and run `CheckShareHandoff.swift` with `ShareHandoff.swift` using the
installed macOS SDK.

The provider uses the bundle ID of its containing app with a `.share` suffix.
After installing the finished bundle, launch Homebase once and enable Homebase
under macOS Sharing extensions if it is disabled. To check PlugInKit
registration without changing its state, run:

```sh
pluginkit -m -p com.apple.share-services -i app.homebase.desktop.share
```

Try sharing an ordinary webpage and plain text from an app's Share menu. Test
both an already running Homebase and a cold launch. Verify that dismissing the
review creates no entry, saving creates one entry, and unrelated clipboard or
file paths are untouched. Verify Finder drop and a clipboard image in the
existing Capture form using synthetic files.

No valid Developer ID signing identity was available in the development
environment. Share menu discovery and launch in a normally installed,
distribution-signed bundle remain a desktop acceptance test.

## Local handoff

The route is `homebase-capture://review/v1`, with `sender`, and a URL, text, or
both. Each content field is limited to 2,048 UTF-8 bytes. The scheme carries
literal data to the OS's application handler, so the sender is a display hint.
Homebase shows links as text, accepts HTTP and HTTPS URLs without credentials,
and holds up to eight pending reviews in memory until Save, Discard, or Quit.
The Inbox stores approved captures under the existing Quick Capture source.
