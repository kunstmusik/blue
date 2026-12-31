# Working on Blue 3

Blue’s main app is the [Rust/GPUI desktop](apps/blue/README.md). Start new product work there. The retired Electron desktop remains available for beta maintenance, compatibility checks and visual reference. Use the [release guide](docs/release-guide.md) for Rust beta tags. Keep npm distribution and stable promotion separate. Consult [the constitution](openspec/constitution.md), [maintainer guides](docs/README.md) and local AGENTS.md files first.

## Start a session

1. Confirm the intended checkout with `git rev-parse --show-toplevel`, `git status --short --branch` and `git log -5 --oneline`. Read the rules from that checkout. A sibling branch may still target Electron. Preserve unrelated changes.
2. Read the scoped guidance below and the relevant [ownership map](docs/modularization.md#rust-and-gpui-ownership). On a fresh checkout, run the [filtered pnpm install](rust/README.md#run-from-the-repository-root) first. Run `pnpm exec openspec list` and read the active change. Check for overlapping work, agree on file ownership and use one writer per generated output directory.
3. Start with the user's requested outcome and an observable acceptance test. For open-ended continuation, consult the [roadmap](openspec/roadmap.md) and unresolved acceptance work. The roadmap grants no permission to start unrelated work, commit, publish or run project scripts.

## Where to work

| Task                                               | Starting point                                                                                                                       |
| -------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| Model, XML, time, CSD, host requests               | `rust/crates/blue-data/`                                                                                                             |
| WASM bindings and the JS consumer                  | `rust/crates/blue-data-wasm/` and `rust/js/`                                                                                         |
| Native script and resource adapters                | `rust/crates/blue-host/`                                                                                                             |
| Differential checks                                | `rust/parity/` and `rust/README.md`                                                                                                  |
| Desktop and project sessions                       | `apps/blue/`                                                                                                                         |
| Playback engine                                    | [GPUI playback](docs/blue-engine.md#gpui-project-playback) and [engine protocol](native/blue-engine/README.md#environment-variables) |
| Electron maintenance and live TypeScript reference | `packages/` and the local guidance for `blue-data` and `blue-app`                                                                    |

Read [Rust guidance](rust/AGENTS.md), [desktop guidance](apps/blue/AGENTS.md) or [package guidance](packages/AGENTS.md) before changing that area.

## Changes and evidence

- Use [OpenSpec delivery](openspec/delivery.md) for material changes. Read `openspec/specs/<capability>/` and `openspec/changes/<change>/`. Keep the proposal, design, requirement deltas and testable tasks together. Recheck the constitution before research and after design. The numbered `specs/` tree is historical evidence.
- Use the repository CLI through `pnpm exec openspec`. Use available project skills for the requested stage. A request for a plan ends at the plan. For explicitly authorized implementation, follow the end-to-end workflow in the delivery guide. Keep durable decisions and measurements with their capability.
- Before coding, read [LICENSING.md](LICENSING.md), [Principle VI](openspec/constitution.md#vi-license-boundaries-and-source-provenance), component licenses, metadata, third-party notices and headers. Check destination and distribution terms for dependencies, assets, examples, tables, snippets, ports and translations. Public source, automated translation and owner approval cannot grant third-party rights. Cite original behavioral references. Record source URL, revision, license, destination, notices and distribution obligations. Preserve notices and update inventories and packaging checks. Block incorporation of unresolved material and continue unaffected work.

## Cross-platform services

Prefer existing abstractions and maintained cross-platform Rust libraries for native services. Before writing platform bindings, compare behavior, safety, maintenance, licensing and distribution across macOS, Linux and Windows. Dependency count alone cannot justify handwritten FFI. Isolate necessary OS integration behind a narrow interface and follow the [platform review](openspec/delivery.md#review-native-services).

## Node.js dependency policy

- Implement new desktop features in Rust. Keep platform services in native hosts. Do not add Node runtime dependencies, Node subprocesses, TypeScript helpers or production imports from Electron or its TypeScript packages.
- Unified Libraries and Blue Share both use native Rust services. Keep the desktop dependency check at zero Node helper sites. The former transitional exception has ended.
- Keep existing pnpm workflows, Electron maintenance, live TypeScript comparisons and WASM tests available. Prefer native build and packaging tools. Before adding any new Node requirement, obtain explicit project-owner approval and record the scope, rationale, approval and removal plan in the [OpenSpec design](openspec/delivery.md#review-dependencies).

## Desktop design

Before choosing or changing UI typography, read [the typography guide](docs/typography.md). Follow its seven roles and the [Rust/GPUI design standard](DESIGN.md#gpui-ports) for new or changed desktop surfaces. Electron supplies the visual baseline. Record departures and matched comparisons in OpenSpec. Update the guides with any rule changes in the same review.

## Shared rules

- For the Rust port, follow the current Electron application when it differs from Java. Start with the relevant source under `packages/` and use live TypeScript in differential tests. For GPUI, inspect rendered Electron screenshots and verify theme, layout and styling against matched GPUI screenshots before delivery. Explain and test intentional differences.
- Preserve [Java compatibility evidence](openspec/constitution.md#parity-references) for legacy semantics, XML and migrations. Compare applicable Java artifacts and record loader and writer revisions.
- Keep `.blue` XML canonical and one `BlueData` per document. Preserve supported fields even without a runtime. Migrate documented forms, diagnose unexpected input precisely and reject unsafe input atomically. Follow the [XML contract](openspec/constitution.md#xml-and-serialized-resources). Opaque XML bags cannot replace typed fields.
- Route durable changes through typed operations and `ProjectHistory`. Verify semantic labels, commit, undo, redo, identity, dirty state and playback reconciliation. Keep selection, previews and drafts separate. Restore cancelled previews. Non-undoable changes require explicit owner approval and rationale.
- Use the [module and lifecycle review](docs/modularization.md) for structural changes, gestures and asynchronous work. Identify one owner, transitions, stale completions, cancellation and cleanup. Use native filesystem paths until conversion at an explicit boundary. Escape embedded Csound paths with forward slashes. Follow the [portability rules](openspec/constitution.md#host-path-portability-and-boundary-forms).
- Prefer functional design in Rust. Give deterministic domain calculations explicit inputs and outputs. Keep mutation local to a clear owner, validate before publication and pass immutable values across components and workers where practical. Hosts own I/O and lifecycle. Start with standard collections. Explain the measured need and licensing impact before adding a dependency.
- Name new modules and tests for behavior. Prefer separate test modules for substantial Rust suites. As suites grow, group related cases by behavior. Keep small, focused tests inline when that makes the code easier to follow. Share fixtures at their owning boundary and keep deterministic work counts in ordinary tests. Keep timing opt-in.
- Reuse contracts at their existing owner. Extract a helper when callers share an invariant and the helper provides a focused test seam. Keep mechanical moves reviewable separately from behavior changes.
- Keep script execution and audio opt-in. Follow [Principle IV](openspec/constitution.md#iv-host-owned-external-runtimes-and-engine-isolation) for project Play on a private Blue Engine server, standalone CSD and independent project grants. Invalidate stale playback on replacement. Desktop JavaScript requires its own trusted-project grant and a bounded cancellable native VM without Node or host services.

## Delivery

1. The primary agent owns the plan, integration and final verification. Delegate implementation in disjoint areas when agents are available and permitted. Give each a scope, files, acceptance checks and expected report. Keep implementation choices independent of any tool provider.
2. Reuse existing tests where they establish the contract. Add focused regression coverage at the lowest practical seam for changed behavior and failure paths. Use [focused checks](openspec/delivery.md#verification-scope) while editing and component suites for broader feedback. At integration run all applicable full checks. For release verify the actual packages and notices on each target. Run `pnpm test` and `pnpm lint` for shared behavior or cross-package changes. Keep performance runs opt-in. Use workspace Vite+ for TypeScript.
3. Before each phase commit, have an independent reviewer examine the integrated work adversarially against the spec, reference behavior, failure paths and licenses. Resolve findings and rerun affected checks. If independent review is unavailable, perform and label a self-review, report the gap and leave the phase commit for independent review.
4. Keep incomplete work open. Preserve evidence and sync completed requirements, then archive through the CLI. Run `pnpm spec:check` and `git diff --check` and inspect new files. When commits are authorized, use logical Conventional Commit batches such as `feat(score): add layer mute` or `test(data): cover undo after reorder`. Stage only the intended paths.
5. Report verified behavior, reference inputs, review outcome, remaining limits, skipped checks, commit IDs if any and the next relevant work. Carry forward unresolved acceptance criteria. Use the host-managed checkout when provided.

The default location for manually chosen worktrees is `<repository-root>/.worktrees/<worktree-name>`. Use a host-managed location when the host provides or requires one.
