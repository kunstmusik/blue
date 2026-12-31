## Implementation

- [x] 1.1 Prepare typed loop updates without opening media. Cover undo, redo, stale and incompatible input.
- [x] 1.2 Pin reader identity, grant and wire revisions across updates and reject altered bindings.
- [x] 1.3 Route edits through the owned worker and verify repeat timing, continuing audio and Stop with paced-null capture.
- [x] 1.4 Verify pending mixed launch, Ready and Stop All reservations, plus Blue Live edits and undo during mixed playback.
- [x] 1.5 Fence all refreshable graphs across pending crossings. Exercise synth From Start, partial cancellation, Ready, Return to Score, an unrelated loop edit, receipt delivery across polls, subsequent refresh and immediate Stop.

## Delivery

- [x] 2.1 Checks — Run focused mixed model, host and desktop refresh cases, paced-null tests, portable and desktop verification, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm existing dependency, source, notice and packaging scope.
- [x] 2.3 Review — Resolve independent adversarial findings on stale work, reader reuse, cancellation and permissions. Rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/csd-generation/evidence.md`, `openspec/specs/host-execution/evidence.md`, `openspec/specs/desktop-workbench/evidence.md` and openspec/electron-parity.md with verified results and remaining gaps.
