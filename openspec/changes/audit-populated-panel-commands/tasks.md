## Implementation

Join packages/blue-app/src/shared/workbench-menu.ts to the GPUI workbench registry and extend openspec/specs/desktop-workbench/visual-audit.md.

- [x] 1.1 Record the running Electron baseline for populated panel commands in design.md before implementation.
- [ ] 1.2 For all 26 IDs capture Window menu order, enabled state, accelerators or absence, populated content and constrained overflow. Compare reveal from closed and hidden states.
- [x] 1.2a Exercise all 26 GPUI Window commands from hidden and closed states with simulated menu actions and the 16 available shortcuts. Verify window ownership, stable identity and a single docked copy in the [command regression](../../specs/desktop-workbench/visual-audit.md#phase-350-window-commands).
- [x] 1.2b Pin the 26 historical IDs in GPUI Window order and check enabled, unchecked actions and exact accelerators or absence in the [populated command matrix](../../specs/desktop-workbench/visual-audit.md#phase-397-window-command-routing).
- [x] 1.2c Check seven rendered values and the constrained Editors and Properties strips in the [populated traversal study](../../specs/desktop-workbench/visual-audit.md#phase-402-populated-traversal-and-history). Exercise Edit Scratch Pad through visible Undo and Redo buttons.
- [x] 1.2d [Close and reopen each populated panel](../../specs/desktop-workbench/visual-audit.md#reopening-populated-panels) at constrained zoom through its shortcut or Window action. Check panel identity, focus, duplication, available content and project history.
- [x] 1.2e [Repeat the closed-panel sweep on native macOS](../../specs/desktop-workbench/visual-audit.md#native-macos-panel-retest) at 120%. Check tab absence, selection after reopening and the clean project indicator.
- [ ] 1.3 Exercise shortcut routing from text and canvas, Tab traversal, accessible name, role, focus and disabled state. Separate native menu, accessibility inspection and keyboard evidence from simulated actions. Record per-panel follow-ups.
- [x] 1.3a Check selected tab names and roles in simulated AccessKit, focus after repeat invocation following Tab, and Libraries recovery and populated tree focus with disposable storage.
- [x] 1.3b Exercise [populated navigation](../../specs/desktop-workbench/visual-audit.md#phase-350-populated-navigation) at constrained zoom from text and Score, including forward and reverse traversal and the overflowing editor strip.
- [x] 1.3c Observe the resolved action on each simulated shortcut from text and Score, dispatch unbound menu actions, and verify the focused pane and selected named tab after each route.
- [x] 1.3d Resolve the [52 named focus destinations](../../specs/desktop-workbench/visual-audit.md#phase-402-populated-traversal-and-history) after simulated traversal. Check the available Click actions on history and unloaded audio controls.
- [x] 1.3e Expose the focused Clips and Blue Live panel roots as named groups and verify both simulated traversal steps.
- [ ] 1.3f Check native focus and disabled announcements on each platform.
- [x] 1.3g Require the [platform-specific first button](../../specs/desktop-workbench/visual-audit.md#platform-specific-focus-wrap) when Tab wraps from Audio File Player, Undo History and Project SoundObjects. Keep the exact Shift-Tab return roles and names.
- [x] 1.3h Verify [populated Score shortcuts and nested audio repair](../../specs/desktop-workbench/visual-audit.md#phase-421-zoomed-shortcuts-and-repair) across zoom levels, including exact canvas focus and the safe decision after resize.
- [x] 1.4 Set BLUE_VERIFY_USER_DATA_PATH and BLUE_LIBRARY_LEGACY to separate fresh temporary directories. Use synthetic accounts and no production services.

- [ ] 1.5 Check Score toolbar focus on a physical keyboard, activation, alignment and overflow at constrained zoom. Check native clipboard and pointer selection in Output.
- [x] 1.5a Exercise [Output selection, Copy and rollover](../../specs/desktop-workbench/evidence.md#phase-344-output-during-playback) during sustained silent playback and with deterministic simulated input.
- [x] 1.5b Check [pointer selection and Ctrl+C](../../specs/desktop-workbench/evidence.md#phase-405-linux-decision-prompts-and-output) on an Output project warning via private X11. Engine logs and other platforms remain open.
- [x] 1.5c Check [macOS Project Messages copy](../../specs/desktop-workbench/evidence.md#macos-project-messages-copy) with automated native pointer input, Cmd+C and paste into an AppKit text view.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, runtime and physical results on macOS, Linux and Windows. Keep unavailable checks open with a next step in platforms.md.
- [x] 2.2 Licensing — Verify provenance, notices and unchanged distribution inventories against design.md.
- [x] 2.3 Review — Obtain independent adversarial review of failures, scope, evidence, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, electron-parity.md and the roadmap with results and limits. Run `pnpm spec:ready audit-populated-panel-commands` before archive.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes and record differences and unavailable states.
