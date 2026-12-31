## Implementation

- [x] 1.1 Compare the Electron Send controls, reconciliation and route binding with the Rust source site and native chain contract. Confirm the fixed tap restriction.
- [x] 1.2 In blue-data `operation/live.rs` and `csd/live_mixer/routing.rs`, qualify single source Send moves and select one active signal. Exercise all three typed move commands, token identity, amount preview, bypass, Undo and rejected topology, including a new sibling after a refused or acknowledged move with and without intermediate projection in `live_mixer_identity`. Rerun multi-Send routing coverage.
- [x] 1.3 In blue-host `engine/unix/mixer/routing.rs`, admit only the same token changing taps. Test stale refresh against both the acknowledged Pre and former Post site after a successful move with `stale_send_preview_checks_the_acknowledged_tap_after_a_move`. Run the paced silent `one_send_changes_taps_without_restarting_or_doubling_the_return` test with a qualified engine. Check both lanes at receipts and after settling.
- [x] 1.4 In GPUI `engine/live/mixer.rs` and `workbench/mixer_test/send.rs`, verify refused moves followed by removal and Undo, an independent return edit, cancellation, history, save and reopen. Run both `source_send_changes_tap` cases including the named opt-in silent test.

- [x] 1.5 Compare a held return path with fresh XML replays after a cross-strip transfer, removal and replacement. Check renames, duplicates, invalid feedback, retained ownership, Master fallback and Undo. Keep changes heard on replay distinct from live rearrangement.

## Delivery

- [x] 2.1 Checks — Run focused portable, host and desktop tests, live TypeScript generation comparisons, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`. Distinguish platform build, silent engine and hardware coverage.
- [x] 2.2 Licensing — Confirm original code, unchanged dependencies, notices, packaging, fixture rights and platform boundaries.
- [x] 2.3 Review — Independently challenge writer scope, stale previews, rejected edits, missing owners, receipt ordering, audio comparison and fallback. Check for new Node requirements or expanded helper responsibilities. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record results in `openspec/specs/csd-generation/evidence.md` and `openspec/specs/host-execution/evidence.md`. Update the gesture matrix, parity inventory and roadmap with actual coverage and remaining cases.
