## Implementation

Use score/render/launcher.rs for event eligibility, runtime/launcher.rs for revision checks and engine/server/launcher.rs for desktop dispatch.

- [x] 1.1 Add failing startup, Check Playback and single-clip tests in clips_graph.rs. Compare event order, transforms, duration and target routing against TypeScript Score and native/WASM generation. Preserve scripted, Both, Audio, nested and malformed refusals.
- [x] 1.2 Qualify direct clips and test the same data through incremental preparation. Cover rapid edits, undo/redo, save/reload, emptied loop, over-limit events, failed revision, stale result, recovery and unchanged Blue Live gates.
- [x] 1.3 In blue-host/tests/clips_launcher.rs and the GPUI launcher tests measure paced-null PCM across wrap, one-shot completion, another Track, Return, Stop and replay. Verify editor handoff and distinguish typed fixture setup.

- [x] 1.4 Restrict this profile to host-free graphs. Validate before any on_load callback, including when a malformed Machine follows an otherwise authorized scripted bin. Check zero host calls with a PythonProcessor on the Machine, Track or Score. Verify identical preflight in Check Playback and launch.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate builds, simulations, PCM and physical results for macOS, Linux and Windows. Identify unrun checks.
- [x] 2.2 Licensing — Verify provenance, dependency inventories, bundle contents and notices against design.md.
- [x] 2.3 Review — Obtain independent adversarial review of the integrated changes, failure and cancellation, stale work, platform limits and new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/csd-generation/evidence.md`, `openspec/specs/desktop-workbench/evidence.md` and `openspec/electron-parity.md` with results and limitations. Reconcile the roadmap and run `pnpm spec:ready launch-note-text-machine-clips` before sync and archive.
