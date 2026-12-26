## Context

At 13d3f609f the staged executable probe checks launch only. Electron's runPackagedProjectVerificationAndExit and runPackagedEngineMismatchVerificationAndExit in packages/blue-app/src/main/main.ts verify a real save and inject an incompatible probe report.

## Goals / Non-Goals

Prove installed resource resolution and desktop session persistence after successful and rejected checks. Leave interactive startup, audio, devices, distribution signing and release policy unchanged.

## Decisions

Dispatch exact single-purpose switches alongside the read-only launch probe, before services. Compare a staged release marker with the package version compiled into Blue and require local resources. Use the existing bundled apps/blue-gpui/samples/Untitled.blue starter project and private temporary files inside a disposable CI profile. Exercise ProjectSession opening, typed title commit, Save As, source preservation and fresh reload. For the negative path decode a valid control report then a changed protocol through RuntimeQuery before editing that same session. Accept no fixture or destination arguments, grant no host access and launch no child from the desktop.

Run against the mounted macOS application, Windows per-user installation on hosted runners, extracted Debian package and both Linux AppImage launchers. Also test downloaded AppImages. Use existing Python and shell tooling with deadlines, isolated working and home directories, and explicit success output. Keep checks independent of the checkout and system profile.

## Risks / Trade-offs

A controlled report proves rejection at the real decoder, without asserting process startup or hardware compatibility. Extracted Linux and mounted macOS payload checks do not establish system installation or interactive GUI behavior. Fail packaging on missing resources, wrong version or workflow errors. Distinguish hosted results from local tests.

## UI scope

No visible change. Verification exits before creating any window.

## Constitution and license review

Original GPL-3.0-or-later desktop and test workflow code, no imported materials or new runtime, build or packaging dependencies. No Node service, script execution, platform binding or bundled third-party asset added. Keep the existing notice checks and project history ownership.
