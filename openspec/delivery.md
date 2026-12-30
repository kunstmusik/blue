# Delivering a change

Read the [root guidance](../AGENTS.md), scoped instructions and [constitution](constitution.md) from the target checkout. Use the repository's pinned CLI from the root. This workflow works with or without assistant integrations.

## Start with the request

- For a review or exploration, inspect and report. For a proposal, prepare a plan and stop there.
- For an authorized implementation, use `pnpm exec openspec list` and inspect existing tasks before creating anything. Read [current contracts](specs/), their evidence and [the roadmap](roadmap.md). Identify the owner and a failing example or measurable outcome. Check licensing before research.
- For a new material change, use `pnpm exec openspec new change <name>`, `pnpm exec openspec status --change <name>` and `pnpm exec openspec instructions <artifact> --change <name>`. Write the proposal, design, scoped spec deltas and testable tasks in dependency order. For a tooling-only change with no requirement deltas, set `skip_specs: true` in the change's `.openspec.yaml` before requesting spec instructions. The pinned CLI then skips the specs artifact. Leave the change's `specs/` absent. Preserve the design as the implementation plan.
- Start implementation from `pnpm exec openspec instructions apply --change <name>`. The optional proposal skill is for planning-only requests. Use the CLI directly for an end-to-end request or when an optional integration is unavailable. Respect the requested scope and actual approval limits.

## Record the baseline

Review [the Rust design contract](../DESIGN.md#gpui-ports) and [typography roles](../docs/typography.md) for all visible changes. Record the chosen roles, control sizes, focus and disabled states, and any exceptions for authored content.

Before a visible port, inspect the running Electron view and its source. In `design.md` use `## Electron UI reference`. Include an exact source path under `packages/blue-app/`, Git revision, screenshot or capture observations, controls in order, dimensions, theme, icons and intended differences. Record the project, interaction state, platform, viewport, display scale and zoom. If Electron has no equivalent behavior, identify the closest existing view for style, explain the gap and follow the [parity reference rules](constitution.md#parity-references). For work with no visible change use `## UI scope` followed by `No visible change.` and a concrete reason instead.

Add `## Constitution and license review` to the design. Recheck the principles after design. Cite provenance, scope and packaging impact as required by [Principle VI](constitution.md#vi-license-boundaries-and-source-provenance). Original work confined to an existing license scope needs only a short statement.

## Review dependencies

For Rust and GPUI changes, list new runtime, build and packaging dependencies in the design's existing constitution and license review. If none change, say so. Trace indirect dependencies through build scripts, helper operations and bundled assets. Apply the [Node.js dependency policy](../AGENTS.md#nodejs-dependency-policy) before implementation. Record the scope, rationale, explicit project-owner approval and removal plan for any exception.

Use the existing Delivery review to compare the design with the actual imports, subprocesses, helper responsibilities and shipped files. Unified Libraries and Blue Share now run natively. Restoring the old Node helper or hiding a new Node service behind another executable requires the same dependency review and approval. Adding fixtures to an existing TypeScript or WASM comparison suite does not introduce a desktop dependency.

## Review native services

For new or materially changed OS integrations, apply the [cross-platform service policy](../AGENTS.md#cross-platform-services). In the design compare the existing abstraction and maintained cross-platform candidates against the required behavior, callback safety, maintenance, licensing, system libraries and packaging. For direct bindings, explain the unmet requirement and identify the adapter that owns handles, callbacks, errors and teardown.

For macOS, Linux and Windows, describe the supported path, fallback or explicit limitation. Use the existing Checks and Review items to verify the relevant paths, including failure and cancellation. In evidence separate source inspection, target builds, runtime tests and physical checks. Record the next check for gaps and update the [desktop platform inventory](specs/rust-development/platforms.md) when coverage changes.

## Implementation and review

Identify file owners and independent checks before parallel work. Integrate before adversarial review. Reviewers should try stale input, failure and cancellation, undo across savepoints, XML retention, platform gaps and any new license obligations. Resolve issues and rerun checks. Record findings and any unavailable checks. A self-review must be labeled and cannot stand in for an independent review before a phase commit.

For Rust and GPUI, include the affected boundaries in the existing Checks and Review items. Use [Rust guidance](../rust/AGENTS.md) for typed rejection, wire compatibility and inverse replay. Use [desktop guidance](../apps/blue/AGENTS.md) for render updates, zoom, input ownership, file ordering and callback failure. Reuse focused tests that exercise the contract. For new behavior, add coverage where a regression would first become observable. Use deterministic competing events or work counts for scheduling and render checks.

Add a final section to `tasks.md` following this example. Keep the labels and em dash, adapt the numbers and commands, and omit Visual only for a nonvisual change. Always name the actual affected evidence file. Check off work as it is verified.

```md
## Delivery

- [ ] 2.1 Checks — Run `pnpm rust:ui:test` and the locked desktop checks.
- [ ] 2.2 Licensing — Verify asset terms and notices against the design.
- [ ] 2.3 Review — Review the integrated change, resolve findings and rerun affected tests.
- [ ] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` with results and limitations.
- [ ] 2.5 Visual — Compare matched screenshots of Electron and GPUI and record the differences.
```

## Verification scope

Choose checks by the affected behavior. A full command can cover an earlier step on the same inputs.

- **Focused.** During editing run a matching case or module, e.g. `pnpm rust:test --test all project4::` or `pnpm rust:ui:test workbench::midi::`. Confirm the intended cases ran and were neither filtered out nor ignored.
- **Component.** Run the affected suite, e.g. `pnpm rust:test` for blue-data, `pnpm rust:ui:test` for headless GPUI or `pnpm rust:libraries:test` for native Libraries and live SQLite interoperability.
- **Full integration.** Before handoff use every applicable row below on the integrated revision. Preserve platform checks and report any unverified paths.
- **Release.** Check the actual optimized packages for each target, including staging, installed runtime and [distribution obligations](../LICENSING.md#release-checks). Keep [test installers](../.github/workflows/desktop-packages.yml) on every covered push and pull request. These downloads confer no release approval.

When comparing verification costs, record revision, machine or runner, toolchains, commands, coverage, cache state and repeated outcomes including failures. Separate clean builds, warm repeats, one-line edits, filtered tests and full runs. Report disk use, wall time and summed CI job time separately. Use existing CI records or explicit opt-in measurements. Timing does not determine correctness.

| Affected area                    | Checks from the repository root                                                                                                                                            |
| -------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Portable model, bindings, parity | Focused [Rust tests](../rust/README.md#development-loop), then `pnpm rust:verify`. Compare native, Node WASM and Chromium with live TypeScript where applicable.           |
| Native Libraries and Blue Share  | `pnpm rust:libraries:test` includes live Electron interoperability beyond `pnpm rust:verify`.                                                                              |
| Project editing                  | Verify commit, undo, redo, branching, identity, pending drafts, failed saves and playback invalidation. Check original, saved and reloaded projects and CSD independently. |
| GPUI                             | `pnpm rust:ui:verify` (includes headless tests, format, Clippy and build) and [manual checks](../apps/blue/README.md#checks). Record matched captures for visible changes. |
| Dependencies and bundles         | `pnpm rust:licenses` and [packaged notice verification](../LICENSING.md#rust-dependency-and-bundle-review).                                                                |
| Workflow and shared code         | `pnpm test:governance` for these checks. For shared behavior or cross-package work also run `pnpm test` and `pnpm lint`.                                                   |
| All changes                      | `pnpm spec:check`, `git diff --check` and inspection of untracked files. Keep performance, device audio and project scripts opt-in.                                        |

## macOS runner delays

The [desktop listener](../.github/workflows/macos-recovery.yml) reports completed Develop pushes and PR checks on Linux once deployed to the default branch. Inspect its job summary for runner assignment, delays and retry decisions. Keep Mac checks on Apple silicon. Preserve every installer and the independent stock Csound job.

From a trusted checkout with Node 24.2+ and authenticated GitHub CLI, use `node scripts/macos-runners.mjs RUN_ID [RUN_ID ...]` for a read-only report. Add `--first` before the IDs to compare first attempts across pushes. Recorded runner seconds sum overlapping job intervals. An unassigned cancellation contributes its wait time and zero runner seconds. Missing timings remain unknown. See [the baseline](specs/rust-development/evidence.md#phase-387-apple-silicon-ci-reliability).

Before the listener is deployed, `node scripts/macos-runners.mjs --watch RUN_ID` can also **request retries** for one desktop run using the caller’s GitHub permission. Use only one watcher. It polls every 30 seconds and stops after the final decision. Check the source run for its actual result. Each push retains its own installer request. A newer PR run on the same commit supersedes its predecessor. Run the watcher only from a trusted checkout.

Only a failed run whose unsuccessful jobs are all known, unassigned Apple silicon targets with no steps and an explicit GitHub acquisition failure qualifies. Wait 60 seconds after attempt one or 120 after attempt two and recheck the current run and open PR head. A manual rerun counts against the same budget. Investigate mixed failures, unexplained cancellations, missing PR metadata or exhausted retries manually. No release workflow, hardware or signing access is required.

## Finish

1. Put results, source revision, checks, decisions and outstanding limits in capability evidence. Keep dated observations historical. Update current guides and the roadmap when their advice changes. Avoid transient phase reports.
2. Run `pnpm spec:check` for strict OpenSpec validation and delivery checks on active and archived changes. A proposal can exist without tasks. Before archiving, also run `pnpm spec:ready <name>` to check required fields and outstanding tasks. OpenSpec counts task lines even inside comments and fenced examples. Only visible prose can satisfy the delivery fields. Reviewers verify that the checks ran and the review was independent.
3. Keep incomplete changes active. For completed work reconcile deltas once with `pnpm exec openspec archive <name>`, or use the archive flag `--skip-specs` only after verifying an already synchronized change. The flag skips updating the main specs for that archive operation. The metadata marker `skip_specs: true` declares that the change has no spec deltas. Check the diff and rerun `pnpm spec:check`. The delivery checker preserves the exact archival set predating Phase 20.5.
4. Follow [commit and handoff guidance](../AGENTS.md#delivery).
