## Implementation

Compare apps/blue-gpui/src/workbench/timeline.rs score_wheel and zoom_at with Electron and document the persistence decision.

- [ ] 1.1 Record the running Electron baseline for score gesture routing and persistence decision in design.md before implementation.
- [ ] 1.2 Simulate line and precise deltas below, at and above the threshold for both platform branches. Measure the pointer beat before and after at interior positions and clamped edges, follow state and unchanged layer heights on zoom.
- [ ] 1.3 Compare physical mouse wheel, Ctrl, trackpad pinch and platform height modifiers in both apps. Record actual delivered events, OS interception and unavailable devices. Check dirty state, saved zoomIterations and reopen. Document the choice and rationale before changing persistence.
- [ ] 1.4 Keep application zoom, keyboard, display and per-window latency observations in add-app-zoom task 3.2. Verify Score gestures do not alter application scale.
- [ ] 1.5 Prove zoom actually changes before checking its pointer anchor. Exercise cumulative precise Ctrl deltas below, at and above 60 px, including three 20 px events, direction reversal and a canceled resize. Keep the 50 px non-macOS event classification check separate.

## Delivery

- [ ] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, runtime and physical results on macOS, Linux and Windows. Keep unavailable checks open with a next step in platforms.md.
- [ ] 2.2 Licensing — Verify provenance, notices and unchanged distribution inventories against design.md.
- [ ] 2.3 Review — Obtain independent adversarial review of failures, scope, evidence, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, electron-parity.md and the roadmap with results and limits. Run `pnpm spec:ready qualify-score-wheel-gestures` before archive.
- [ ] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes and record differences and unavailable states.
