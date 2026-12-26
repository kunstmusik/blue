## Why

Pull request and development packaging still builds Electron. Testers need installers that exercise the Rust desktop with the correct native engine and runtime data.

## What Changes

- Preserve CI and parity coverage in reusable workflows with read-only package jobs.
- Stage Blue, engine and libzmq alongside validated resources and notices on each native target.
- Produce macOS arm64 DMG, Windows x64 per-user installer and Linux x64 AppImage and Debian packages with commit or PR identity.
- Verify negative cases, local staging and workflow wiring. Record separate hosted build and install dispositions.

## Capabilities

### Modified Capabilities

- `rust-development` — Downloadable native Blue desktop test builds.

## Impact

Native package staging, installer generation, sibling resource discovery, read-only pull request and push workflows, packaging smoke checks and contributor instructions.
