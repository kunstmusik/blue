## Implementation

- [x] 1.1 Record current Electron and pre-change GPUI captures and measurements in the design. Recheck source and role assignments.
- [x] 1.2 Probe script and MCP permissions, render, freeze, export, forms, discard and Linux prompts. Verify visible and accessible titles and default and cancel actions.
- [ ] 1.2f Inspect individual title glyphs on the remaining permission and export forms with a native display. Kit’s plain strings bypass the observed-label recorder.
- [x] 1.2g Inspect [native macOS CSD export and previews](../../specs/desktop-workbench/evidence.md#native-macos-export-and-preview-checks) with the sine fixture. Verify the finished export title, dismissal and both preview commands.
- [x] 1.2a Check [permission and offline dialog actions](design.md#phase-351-permission-and-offline-dialog-actions) in constrained simulated windows, including default refusal, cancellation and return to the invoking pane.
- [x] 1.2b Check [Code Repository discard actions](design.md#code-repository-discard-actions) in the nested prompt at 200% zoom, including safe focus, Enter, Escape, pointer choices and draft preservation.
- [x] 1.2c Check the [simulated Linux prompt](design.md#simulated-linux-prompt) with a long file path, including accessible focus, title and detail metrics, selected button bounds and keyboard cancellation.
- [x] 1.2d Check [populated audio repair](design.md#phase-374-populated-audio-repair) headings, row-specific accessible controls, staged replacements, bounds and cancellation at both audit sizes.
- [x] 1.2e Exercise [Score ruler choices](design.md#phase-374-score-ruler-form) with identical values, secondary enabled, staged SMPTE changes and Escape in a constrained window.
- [x] 1.3 Apply shared content treatment and test Generated CSD loading, failure and content transitions with synthetic state and no host execution.
- [x] 1.4 Check previews, tooltips, notifications, completion matches and documentation, dropdown values, focus restoration and cancellation.

- [x] 1.4a Correct MIDI Import template clipping, verify the full default value and nearby controls at 900 and 1200 units and retain access at higher zoom.
- [x] 1.4b Keep opcode categories legible in the completion list without changing inserted text, help or catalog data. Compare the same osc menu at both widths.
- [x] 1.4c Expose custom titles as named headings, identify the Score Manager removal alert and check the Effect Definition title and footer at constrained height. See [simulated coverage](../../specs/desktop-workbench/evidence.md#phase-344-dialog-headings).
- [x] 1.4d Center instrument IDs and note templates vertically and check other compact textareas for the same padding issue. Preserve tab-aware paste and multiline layout.
- [x] 1.4e Exercise [managed popup bounds and dismissal](../../specs/desktop-workbench/evidence.md#phase-351-managed-overlays) with actual Kit completion, opcode hover and transport hint surfaces.
- [x] 1.4f Check drag cancellation, the recovery notification at maximum zoom, dropdown Escape, tooltip re-entry and the completion row and documentation card independently.
- [ ] 1.5 Resolve the Kit plain-title constraint without losing the dialog name. Supply missing dialog names where headings are content. Exercise screen reader output, long forms, managed tooltips and completion matches and documentation on an unmodified runtime.

- [x] 1.5a Inspect the Kit 1.2 name constraint and cover the migrated plain-title forms separately from the nested removal alert and assistive technology.
- [x] 1.5b Give the two MCP headings and the shared OSC heading explicit names. [Verify level and name](../../specs/desktop-workbench/evidence.md#settings-service-headings) in the rendered accessibility tree and check the native Mac result with services disabled.
- [x] 1.5c Expose the visible script and MCP permission messages to assistive technology. [Verify the last wrapped command argument and refusal at 300%](../../specs/desktop-workbench/evidence.md#permission-message-access-at-high-zoom).
- [x] 1.6 Pair the converter at two window sizes and four zoom levels. Check command capture coverage for all 26 panel IDs and distinguish scroll reachability from initial visibility.

## Delivery

- [x] 2.1 Checks — Run focused `pnpm rust:ui:test` cases, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm fonts, imports, Node boundary, dependencies and notices match the design.
- [x] 2.3 Review — Obtain independent adversarial review of integrated metrics, accessibility and behavior. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and `openspec/electron-parity.md` with measurements, differences and open checks. Update `docs/typography.md` for any exception or policy changes.
- [ ] 2.5 Visual — Compare matched Electron and GPUI screenshots at normal and constrained sizes, 50%, 100%, 200% and 300% zoom. Check 1× and 2×, contrast, clipping, focus, keyboard and pointer alignment. Record unavailable cases separately. [Compared Sine dialogs](../../../apps/blue/audit/dialogs.md) at 1× and 100% or 120% zoom. Other conditions remain open.
- [x] 2.5a Inspect [three GPUI permission titles and the paired MIDI validation diagnostic](../../../apps/blue/audit/dialogs.md#permissions-and-import-errors) at both 100% widths on macOS 1×, including initial refusal focus and action visibility.
