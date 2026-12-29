# Maintainer documentation

Use this index when changing Blue. Start with the repository's [agent guidance](../AGENTS.md),
[constitution](../openspec/constitution.md), and [licensing rules](../LICENSING.md).

Blue's main app is the [Rust desktop](../apps/blue-gpui/README.md). Start with
[build and launch instructions](../README.md#build-from-source), the
[ownership map](modularization.md#rust-and-gpui-ownership) and
[delivery checks](../openspec/delivery.md#verification-scope). Compare
[current requirements](../openspec/specs/) and the
[desktop verification index](../openspec/specs/desktop-workbench/evidence.md)
with [planned work](../openspec/roadmap.md).

## Rust desktop and shared components

| When changing                                | Read                                                                                                                                                  |
| -------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| Models, native hosts, WASM and compatibility | [Rust setup and tests](../rust/README.md) and [project XML](../openspec/specs/project-xml/spec.md)                                                    |
| Editors, project sessions and history        | [Desktop checks](../apps/blue-gpui/README.md#checks), [project editing](../openspec/specs/project-editing/spec.md) and [ownership](modularization.md) |
| Layout, controls and input                   | [Design standard](../DESIGN.md#gpui-ports), [typography](typography.md) and [color accessibility](color-accessibility.md)                             |
| Playback and live edits                      | [Blue Engine](blue-engine.md#gpui-project-playback) and [native build](../native/blue-engine/README.md#building)                                      |
| Performance and platform support             | [Performance testing](performance-testing.md) and [platform checks](../openspec/specs/rust-development/platforms.md)                                  |
| Test installers, dependencies and assets     | [Packaging checks](../apps/blue-gpui/packaging/README.md) and [bundle review](../LICENSING.md#rust-dependency-and-bundle-review)                      |
| Release notes and documentation              | [Changelog](changelog.md), [manual](manual/README.md) and [hosted editions](site/README.md)                                                           |

## Electron beta support and reference tools

Use Electron for historical comparisons, beta fixes and existing tagged release
tooling. The [comparison inventory](../openspec/electron-parity.md) records
differences and outstanding checks. Live TypeScript comparisons remain part of
Rust verification.

| When changing                                 | Read                                                                                                                                          |
| --------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| Electron builds, tests and package boundaries | [Package guidance](../packages/AGENTS.md) and [local setup](release-guide.md#local-prerequisites)                                             |
| Confirmation, popups and trees                | [Confirmation dialogs](confirmation-dialogs.md), [popout conventions](popout-popup-conventions.md) and [drag and drop](tree-drag-and-drop.md) |
| Audio previews and generation                 | [Waveforms](waveform-data-handling.md), [BlueX7](blue-x7-modern-renderer.md) and [shared playback](blue-engine.md#electron-shared-playback)   |
| Electron beta and npm distribution            | [Tagged releases](release-guide.md), [npm releases](npm-release-guide.md) and [dependency inventory](dependency-license-inventory.md)         |

## Maintaining these guides

Keep this directory focused on standing rules, current subsystem contracts, and
repeatable procedures. State who owns the behavior, what contributors must
preserve, and how to verify a change. Update the relevant guide, links, and
machine-readable inventories when their contracts change.

Use [OpenSpec changes](../openspec/changes/) for planned work. Keep current requirements and reusable evidence under `openspec/specs/<capability>/`. The earlier numbered specs remain historical references and contain live audit inputs.
