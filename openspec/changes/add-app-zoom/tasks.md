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
- [x] 3.2a Automate [installed Linux restarts](../../../scripts/performance/linux-packaged-zoom.py) with disposable profiles, Xvfb and simulated keyboard input. Compare the visible marker area before Quit and after restart at 110%, 120%, 130% and Actual Size. Retain raw observations and [test the diagnostic](../../../scripts/performance/test_linux_packaged_zoom.py) independently of the desktop.
- [x] 3.2b Verify that scrolling [Live Space at 200%](evidence.md#blue-live-source-at-200) reveals the editor caption and two lines of source when the available height barely fits them. Keep the original desktop sizes and exercise the short viewport on macOS too.
- [x] 3.3 Document tested surfaces and attach the same acceptance checks to future floating windows, Settings and editors where unavailable today.

See [Phase 6.5 evidence and pending desktop checks](evidence.md). The earlier native macOS probe passed the restart portion of 3.2. For Phase 399 run `python3 -I scripts/performance/linux-packaged-zoom.py /opt/blue-test/Blue --count 100 > zoom.jsonl` on a disposable Linux host with the [package workload prerequisites](../../../scripts/performance/linux-packaged-workload.py). Use Python 3.11+, xvfb-run with Xvfb and xauth, dbus-run-session and xdotool. Set `VK_DRIVER_FILES` explicitly to the Mesa software Vulkan ICD JSON file. Each running image must match the original binary digest after sampling. Count only successful restarts across five private sessions, excluding each seed launch. Each activation starts just before invoking xdotool. The first of two matching framebuffer samples includes keyboard injection and polling overhead. The [100-restart Debian run](../../specs/desktop-workbench/evidence.md#phase-399-installed-linux-zoom-persistence) passed. Keep first paint, physical keyboard and multi-window display latency checks open.

## Delivery

- [ ] 4.1 Checks — Rerun `pnpm rust:ui:test` and finish the controlled checks in 3.2.
- [x] 4.2 Licensing — Recheck the locked toolkit and font notices for any changes since the probe.
- [ ] 4.3 Review — Review the final acceptance evidence and resolve remaining issues.
- [ ] 4.4 Evidence — Carry the verified results into `openspec/specs/desktop-workbench/evidence.md` before archiving.
- [ ] 4.5 Visual — Compare matched screenshots at representative zoom levels and record physical display conditions.
