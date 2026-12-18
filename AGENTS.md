# Working on Blue 3

New development targets Rust and GPUI. Maintain Electron for defects, compatibility, releases and comparison. Keep existing release defaults until an explicit migration decision. Consult [the constitution](openspec/constitution.md), [maintainer guides](docs/README.md) and local AGENTS.md files first.

## Where to work

| Task                                               | Starting point                                                    |
| -------------------------------------------------- | ----------------------------------------------------------------- |
| Model, XML, time, CSD, host requests               | `rust/crates/blue-data/`                                          |
| WASM bindings and the JS consumer                  | `rust/crates/blue-data-wasm/` and `rust/js/`                      |
| Native script and resource adapters                | `rust/crates/blue-host/`                                          |
| Differential checks                                | `rust/parity/` and `rust/README.md`                               |
| Desktop and project sessions                       | `apps/blue-gpui/`                                                 |
| Playback engine                                    | `native/blue-engine/` and `docs/blue-engine.md`                   |
| Electron maintenance and live TypeScript reference | `packages/` and the local guidance for `blue-data` and `blue-app` |

Read [Rust guidance](rust/AGENTS.md), [desktop guidance](apps/blue-gpui/AGENTS.md) or [package guidance](packages/AGENTS.md) before changing that area.

## Changes and evidence

- Use OpenSpec for material work. Read the affected `openspec/specs/<capability>/` and any active `openspec/changes/<change>/`. Use `pnpm exec openspec list` and the project skills in `.agents/skills/`. Run their CLI commands through `pnpm exec openspec` or on the workspace binary path.
- Record the proposal, requirement delta, design and testable tasks in the change. Check the constitution before research and after design. Run `pnpm spec:check`. Keep incomplete work open. Archive completed changes with the CLI and retain current contracts, reference revisions, measurements and known gaps with the capability. The numbered `specs/` tree is historical evidence.
- Before coding, read [LICENSING.md](LICENSING.md) and component licenses, metadata, notices and headers. Check compatibility for code, translations, examples, assets and dependencies in the destination and distribution. Record source URL, revision, scope, attribution and release obligations. Preserve notices. If permission is unclear, avoid the affected material and continue independent work.

## Shared rules

- For the Rust port, follow the current Electron application when it differs from Java. Start with the relevant source under `packages/` and use live TypeScript in differential tests. For GPUI, inspect rendered Electron screenshots and verify theme, layout and styling against matched GPUI screenshots before delivery. Explain and test intentional differences.
- Preserve [Java compatibility evidence](openspec/constitution.md#parity-references) for legacy semantics, XML and migrations. Compare applicable Java artifacts and record loader and writer revisions.
- Keep `.blue` XML canonical and one `BlueData` per document. Preserve supported fields even without a runtime. Migrate documented forms, diagnose unexpected input precisely and reject unsafe input atomically. Follow the [XML contract](openspec/constitution.md#xml-and-serialized-resources). Opaque XML bags cannot replace typed fields.
- Route durable changes through typed operations and `ProjectHistory`. Verify semantic labels, commit, undo, redo, identity, dirty state and playback reconciliation. Keep selection, previews and drafts separate. Restore cancelled previews. Non-undoable changes require explicit owner approval and rationale.
- Use the [module and lifecycle review](docs/modularization.md) for structural changes, gestures and asynchronous work. Identify one owner, transitions, stale completions, cancellation and cleanup. Use native filesystem paths until conversion at an explicit boundary. Escape embedded Csound paths with forward slashes. Follow the [portability rules](openspec/constitution.md#host-path-portability-and-boundary-forms).
- Keep script execution and audio opt-in. Never play a stale result after a failed replacement.

## Delivery

- Choose one observable outcome and its test before editing. Use focused tests during development and the affected checks below before handoff. Keep speed measurements opt-in. Run `git diff --check` and check new files.
- For shared behavior or changes across packages, also run `pnpm test` and `pnpm lint`. Use the workspace Vite+ commands for TypeScript. Keep TypeScript-specific rules with the affected packages.
- For the Rust port, the primary agent coordinates implementation by subagents with separate file ownership, integrates their changes and verifies the result. Before each phase commit, have independent subagents review the integrated work adversarially. Address findings and rerun affected checks.
- Use the host-managed checkout when provided. Otherwise follow the repository worktree convention. Avoid concurrent generation into the same output directory.
- Report the behavior verified, reference inputs, limitations and any checks that could not run. Keep unrelated work intact.

The default location for manually chosen worktrees is `<repository-root>/.worktrees/<worktree-name>`. Use a host-managed location when the host provides or requires one.
