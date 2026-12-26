## Context

Phase 231. The installer and seven targeted simulations leave desktop and real-engine integration gaps on Windows.

## Decisions

Keep the existing independent desktop workspace and run its locked Clippy commands and headless tests in addition to the Windows smoke cases. Reuse pinned vcpkg and Csound 7 on the audio runner. Select the reviewed CURVE-enabled 4.3.5 DLL by absolute path and require both existing ignored Rust integration cases to run and pass serially. Require evidence for a Windows result before declaring platform qualification. The active add-windows-engine-transport change owns application, negative client and real device evidence. Existing runner dependencies remain development only.

## UI scope

No visible change. Build and test workflow coverage only. There are no changes to Windows distribution or runtime behavior.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions.
