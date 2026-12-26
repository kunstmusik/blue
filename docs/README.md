# Maintainer documentation

Use this index when changing Blue. Start with the repository's [agent guidance](../AGENTS.md),
[constitution](../openspec/constitution.md), and [licensing rules](../LICENSING.md).

For a fresh checkout, see [delivery](../openspec/delivery.md), [planned work](../openspec/roadmap.md) and the [Rust ownership map](modularization.md#rust-and-gpui-ownership). Electron guides describe released behavior and help establish parity. Keep new implementations in Rust and GPUI.

For desktop changes, start with [running Blue](../apps/blue-gpui/README.md#run) and [local checks](../apps/blue-gpui/README.md#checks). The [desktop verification index](../openspec/specs/desktop-workbench/evidence.md#desktop-verification-index) links to recent results. For example, compare the [Track editing requirement](../openspec/specs/desktop-workbench/spec.md#requirement-local-track-publication-and-project-command-ownership) with its [draft and shutdown checks](../openspec/specs/desktop-workbench/evidence.md#phase-233-independent-drafts-and-retirement).

| When changing                                                                  | Read                                                                                                             |
| ------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------- |
| Rust models, hosts, WASM and compatibility                                     | [Portable guide](../rust/README.md) and [current contracts](../openspec/specs/)                                  |
| GPUI editor, desktop sessions or playback                                      | [Desktop guide](../apps/blue-gpui/README.md) and [project editing](../openspec/specs/project-editing/spec.md)    |
| Workspace tooling, builds, lint, formatting, or test commands                  | [Electron build](../README.md#build-from-source) and [contributing](../README.md#contributing)                   |
| Module boundaries, project ownership, history, IPC, or asynchronous lifecycles | [Modularization and ownership](modularization.md)                                                                |
| GPUI layout, fonts and parity captures                                         | [GPUI ports](../DESIGN.md#gpui-ports) and [desktop checks](../apps/blue-gpui/README.md#checks)                   |
| Cargo graphs, assets or desktop notices                                        | [Rust dependency and bundle review](../LICENSING.md#rust-dependency-and-bundle-review)                           |
| Electron renderer typography, color, or contrast                               | [Typography](typography.md), [color accessibility](color-accessibility.md), and [design guidance](../DESIGN.md)  |
| Electron confirmation decisions or workbench popups                            | [Confirmation dialogs](confirmation-dialogs.md) and [popout popup conventions](popout-popup-conventions.md)      |
| Electron workbench trees or drag and drop                                      | [Tree drag and drop](tree-drag-and-drop.md)                                                                      |
| Electron audio previews or BlueX7 generation                                   | [Waveform handling](waveform-data-handling.md) and [BlueX7 rendering](blue-x7-modern-renderer.md)                |
| GPUI project playback and Electron shared playback                             | [Blue Engine playback and live edits](blue-engine.md)                                                            |
| Performance tests or acceptance evidence                                       | [Performance testing](performance-testing.md)                                                                    |
| Changelog entries and release notes                                            | [Maintaining the changelog](changelog.md)                                                                        |
| Hosted documentation, editions, or Pages deployment                            | [Documentation site](site/README.md)                                                                             |
| Electron packaging, release and npm dependency licensing                       | [Release guide](release-guide.md) and [production dependency license inventory](dependency-license-inventory.md) |

Keep this directory focused on standing rules, current subsystem contracts, and
repeatable procedures. State who owns the behavior, what contributors must
preserve, and how to verify a change. Update the relevant guide, links, and
machine-readable inventories when their contracts change.

Use [OpenSpec changes](../openspec/changes/) for planned work. Keep current requirements and reusable evidence under `openspec/specs/<capability>/`. The earlier numbered specs remain historical references and contain live audit inputs. Electron-specific developer guides apply to maintenance work.
The [bundled user manual](manual/README.md) has its own Quarto build and license
and lives together under `docs/manual/`.
