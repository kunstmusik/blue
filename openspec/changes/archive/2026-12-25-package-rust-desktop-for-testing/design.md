## Context

Phase 193. Pull request and development packaging still builds Electron. Testers need installers that exercise the Rust desktop with the correct native engine and runtime data.

## Decisions

Move existing Rust and parity checks to a reusable workflow. Keep PR and development entry points and tagged release protection separate. Build on native runners, verify the pinned dynamic ZeroMQ client and the matching engine before assembly, verify each installer and upload direct files. Keep Csound 7 and the optional JRE external. Prefer platform packaging commands for precise layout and extraction checks. Fail closed on missing inputs or digest mismatch. Compare cargo-packager and tauri-bundler in packaging documentation.

## UI scope

No visible change. Native package staging, installer generation, sibling resource discovery, read-only pull request and push workflows, packaging smoke checks and contributor instructions.

## Constitution and license review

Original Blue work under the existing project terms. Reuse the existing licensed assets and package the native runtime and notices described in the [packaging guide](../../../../apps/blue-gpui/packaging/README.md). Use existing Node-based engine verification and governance tooling only. Desktop runtime does not require Node. Native test packaging uses Bash, Python 3, the existing vcpkg pin, macOS hdiutil and ad hoc signing, NSIS, dpkg-deb and the checksum-pinned AppImage tooling. Include the MIT type2 runtime notice, original Blue art, existing GPL, MPL, sodium and font notices, Java distribution and manual notices. See packaging documentation for source URLs, revisions and platform limits. No new project execution capability. Preserve the release default, project XML, history and execution permissions.
