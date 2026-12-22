# Homebase M7 release notes

## Included in the Verify build

- Backup restore validates attachment inventory and bytes before replacing the profile. Portable export includes selected tasks, journal entries and financial transactions, with opt-in files and links between selected records.
- Homebase can stay active in the menu bar after closing its window. The app adds skip-to-workspace focus, keyboard navigation improvements, independent sidebar scrolling and a smaller initial asset payload.
- Connect a calendar with a complete ICS snapshot and refresh it by selecting a newer copy. Synced events are read-only in Calendar and Planner.
- Capture web pages through the Chrome extension or send text and links through the macOS Share provider. Homebase opens a review before saving anything to Inbox.
- GitHub resources show repository, issue and pull request shortcuts. Journal rediscovery offers explicitly selected entries by date.
- On supported Macs, opt into Apple Intelligence tag suggestions for this session. Choose and save tags in Inbox through the normal tag editor.

## Release verification

The ad hoc signed verification build passed the combined suite and local packaged checks. Public distribution requires Developer ID signing and notarization. The [acceptance ledger](M7_ACCEPTANCE.md) lists open device and integration checks.

Live calendar polling, provider-account integrations, portable import and broader portable export records are outside this build. The Chrome extension is supplied as an unpacked extension for local installation. The macOS Share provider is embedded in the signed Verify bundle.
