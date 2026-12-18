## 1. Phase 6.5 prerequisites and state

- [x] 1.1 Confirm Phase 6 sizing conventions and recheck locked root, theme and geometry behavior. Inventory fixed dimensions in shell and kit controls.
- [x] 1.2 Implement and unit test all 26 values, invalid inputs, endpoint no-ops and exact reset from every value.
- [x] 1.3 Restore before first paint. Test ordered rapid writes, shutdown, failed writes and recovery.

## 2. Shell integration

- [x] 2.1 Bind View and platform shortcuts to shared actions. Verify focused input, shifted plus and single dispatch.
- [x] 2.2 Apply baseline-derived sizes to existing and new roots, including theme reload. Adapt fixed dimensions, overflow and drag cancellation.
- [x] 2.3 Confirm project history, saved layout, code editor, piano roll and timeline scales remain independent.
- [x] 2.4 Check Roboto and unavailable family fallback, sizes below the UI minimum and all four BSB styles. Compare measured bounds, paint and pointer targets at multiple zoom levels. Preserve authored XML.

## 3. Acceptance before production editors

- [x] 3.1 Run deterministic GPUI geometry and interaction tests across all levels, including multiple roots, repeated frames, reset cycles, focus, hit targets and constrained windows.
- [ ] 3.2 Record desktop keyboard and display checks, 100 restarts across at least three non-default levels and controlled activation-to-visible latency within 250 ms per open window.
- [x] 3.3 Document tested surfaces and attach the same acceptance checks to future floating windows, Settings and editors where unavailable today.

See [Phase 6.5 evidence and pending desktop checks](evidence.md). The restart portion of 3.2 passed.

## Delivery

- [ ] 4.1 Checks — Rerun `pnpm rust:ui:test` and finish the controlled checks in 3.2.
- [ ] 4.2 Licensing — Recheck the locked toolkit and font notices for any changes since the probe.
- [ ] 4.3 Review — Review the final acceptance evidence and resolve remaining issues.
- [ ] 4.4 Evidence — Carry the verified results into `openspec/specs/desktop-workbench/evidence.md` before archiving.
- [ ] 4.5 Visual — Compare matched screenshots at representative zoom levels and record physical display conditions.
