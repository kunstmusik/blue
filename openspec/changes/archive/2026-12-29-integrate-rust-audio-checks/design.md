## CI ownership

Keep the existing pull request and push triggers on develop, main and codex/rust-gpui. Both entry points call the same checks, installers and audio jobs independently. Use workflow_call for audio and retain workflow_dispatch for focused reruns. Remove duplicated branch triggers and avoid cancelling pushes through a nested concurrency group. Keep the existing read-only permissions, independent installer scheduling and PR supersession. No new rust.yml.

Use the current native acoustic matrix and reviewed packaging client script on each host. Pass explicit engine, Csound and client paths to two exact, serial Rust loopback tests. Require both names to pass on each host. Keep Windows process checks, Unix test cleanup and Linux private IPC for the legacy engine. Check for runner-specific dependencies and enough time for the additional builds. Preserve the stock native and reference suites. Keep Electron-only Chromium and tag publishing separate.

## Verification and rollback

Exercise negative mutations of workflow triggers, job calls, target selection, loader paths, ordering and result checks. Run local workflow and governance suites. Record actual hosted results separately when available. Revert the workflow and validator changes together to restore standalone audio triggers.

## UI scope

No visible change. Only CI scheduling and verification change.

## Constitution and license review

Original GPL-3.0-or-later tooling under the existing policy. The workflow reuses the pinned Csound environment, Blue Engine, vcpkg client and Rust toolchain. No new dependencies, helpers, native bindings, Node requirements or redistributed files. Preserve license checks and existing release gates. Silent fixtures use no hardware, credentials or project scripts.
