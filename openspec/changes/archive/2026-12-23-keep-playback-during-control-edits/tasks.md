## 1. Automation ownership

- [x] 1.1 Create and delete automation definitions on a running ordinary pass in the engine client, with scripted peer tests.
- [x] 1.2 Track confirmed ownership per channel so that removed automation frees its control and enabled automation takes it, including undo, redo, loops and previews.

## 2. Control edits

- [x] 2.1 Classify every control edit in history, separate from whether the pass can take its value.
- [x] 2.2 Continue playback for values that cannot be applied, with a notice, in every playback kind.
- [x] 2.3 Continue after a declined write and send large edits in batches.
- [x] 2.4 Make repeated BlueX7 edits on a held note last, in the shared orchestra and its Rust copy.
- [x] 2.5 Reconcile the committed state against what the pass was handed, so a deferred edit never blocks a later one.
- [x] 2.6 Switch effects and Sends on a running pass and keep playback through every other toggle.

## Delivery

- [x] 3.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test:governance` and the opt-in real-engine tests.
- [x] 3.2 Licensing — Confirm that no dependency, new asset or C++ source changed and that the BlueX7 provenance record matches.
- [x] 3.3 Review — Obtain an independent adversarial review, resolve findings and rerun affected tests.
- [x] 3.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and `openspec/specs/host-execution/evidence.md`.
