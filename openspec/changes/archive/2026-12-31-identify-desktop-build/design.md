## Context

About currently shows version, debug or release mode, platform and architecture. Testers can run builds of different commits sharing a version.

## Goals / Non-Goals

Present the same revision in both places. Leave versioning, licensing, release channels and project data unchanged.

## Decisions

Resolve the checkout revision at build time, including linked worktrees and detached HEAD. Watch Git metadata so Cargo notices commits without source edits. Validate the identifier, use its first 12 hex digits, and fall back to unknown outside a checkout. Share metadata between About and a single best-effort stderr write after special modes and launch preparation, before GUI startup. Exclude arguments, paths, project data and timestamps. No runtime Git lookup.

## Electron UI reference

At develop 5ad3bbf93, packages/blue-app/src/renderer/components/about/AboutApp.tsx provides a Git hash row. The existing local Electron renderer captured with fixture metadata on macOS at 520 × 460 logical units, 2× display scale, 100% zoom, dark theme, no project, shows the Blue icon and title, checked Build details section, Version, Channel, Build date, Git hash, Licenses, Runtime and Close. The final rows overlap Licenses. Preserve the Rust scrolling content, Build mode and native platform data. Use the existing Body 13/16 metadata row with muted label, right-aligned value and divider. Keep Close, keyboard focus, Escape and existing sizing.

## Risks / Trade-offs

Archives can lack Git. Verify no unrelated parent revision leaks into the app. A short hash identifies the checked-out commit, without describing uncommitted edits. Check Cargo invalidation and redirected output.

## Constitution and license review

Original GPL-3.0-or-later desktop code. Git is optional during compilation. No new Cargo, Node, runtime or packaging dependencies, assets, notices or distribution changes. No new service or project ownership. The renderer reads constants only.
