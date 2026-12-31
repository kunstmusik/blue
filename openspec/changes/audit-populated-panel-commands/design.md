## Scope and ownership

Join packages/blue-app/src/shared/workbench-menu.ts to the GPUI workbench registry and extend openspec/specs/desktop-workbench/visual-audit.md.

Use the same project, selection and local service fixtures in both apps. Run center editors, auxiliary panels and tools in separate batches. Record empty, gated or unsupported states explicitly. Never substitute a service login or grant to fill a panel.

Set BLUE_VERIFY_USER_DATA_PATH and BLUE_LIBRARY_LEGACY to separate fresh temporary directories. Use synthetic accounts and no production services.

## Electron UI reference

At 8e9a90310 inspect packages/blue-app/src/main/application-menu.ts. Start from the Phase 178 visual audit. Its captures establish panel layout, leaving these interactions unverified. Before changes capture the running Electron states in tasks.md in a disposable profile. Use dark mode on macOS at 2×, 1200×768 at 100% and 900×650 at 120%. Record actual viewport, platform, control order, icon, size, typography, focus, disabled state and differences against DESIGN.md and docs/typography.md.

Capture Window before reveal, the active menu checkmark and focus destination after reveal, including an overflowed constrained menu. Cross-check shared/workbench-menu.ts.

## Constitution and license review

Original GPL-3.0-or-later verification within Blue. Preserve fixture provenance and existing notices under LICENSING.md. No new runtime, build or packaging dependencies, native integration, Node requirement, bundled assets or helper operations. Preserve Principle IV. Hosts own grants and execution, GPUI Project Play uses a committed snapshot and its private qualified server. Keep standalone execution separate.

## Recorded baseline

Before instrumenting GPUI, captured the existing Electron 3.0.0-beta.7 desktop in an isolated profile at checkout `88ddfe8d2`. The project was Exchange study with Pulse selected. Dark macOS at 2× gave 1200×768 and 900×650 content inside 1200×800 and 900×682 windows. At 100% and 120% the renderer reported 1200×768 and 750×541 CSS pixels respectively. The transport sits above the editor tabs. The constrained transport wraps. Properties tools open on the right, Output and REPL below. Mixer and Output started on the bottom rail.

Inspected the application Menu model before reveal and after each command. Editors, Properties, Output and REPL contained 9, 9, 5 and 3 items in registry order. All were visible enabled normal text items with no accelerator or active checkmark. A constrained tab strip showed a double-chevron overflow control. Its dropdown listed hidden tabs. This was a workbench dropdown, separate from the native menu. The Score tab used 13 px Roboto with 16 px line height and about 27 px height. CodeMirror used a 13 px SFMono-Regular stack at 18.2 px line height. Stop playback and All Notes Off were disabled. Focus usually reached the dock group before Tab.

Use the [paired audit](../../specs/desktop-workbench/visual-audit.md#phase-212a-populated-panel-commands) to distinguish keyboard routing from content parity. Keep the existing GPUI shortcuts and dock defaults visible as differences. No UI change was made.

## Phase 350 command regression

The [Phase 212a audit](../../specs/desktop-workbench/visual-audit.md#phase-212a-populated-panel-commands) recorded a focus exception for Libraries recovery. The ordinary command test reproduced it before the fix. The tree and its selectable rows normally own the Libraries focus handle. A storage failure replaces both with recovery controls, leaving Window → Properties → Libraries targeting an unmounted handle. The mutually exclusive recovery group now mounts that same handle, names the group after the existing recovery title and uses the tree's keyboard focus color. Keep the existing recovery actions and their confirmation requirements. Showing the panel does not authorize a repair.

Use the real GPUI Window menu model and a disposable two-phrase project per group. Reveal a sibling before removing a tab so the active editor always has a valid replacement. Check the hidden tab first, then remove it through the dock API, confirm absence and dispatch the menu action to reopen it. Check keyboard focus inside the original pane and exactly one docked copy after each reveal. Observe the selected tab through the simulated accessibility tree. Keep the general command cases free of user storage. Exercise populated Libraries separately using synthetic data in a disposable native SQLite profile. No new dependencies, helper sites, assets or distribution changes.

## Phase 350 populated navigation

Exercise the constrained Exchange study setup through GPUI's rendered dispatch tree. Start both with focus in the Global Orchestra field and with the Score surface focused. Check each actual shortcut where available, and otherwise dispatch the corresponding menu action. Verify focused owner, tab identity and traversal without assuming that a code editor's Tab performs focus navigation. Use only synthetic contents and current simulated availability. Retain the earlier Electron audit as the reference. No UI or permission change.

## Phase 402 rendered traversal

Phase 397 already establishes the originating handle and dispatched action. A pane-relative check can still pass when focus lands on a different button in that pane. Resolve GPUI's focused node from each freshly drawn simulated AccessKit frame and compare its own role and name after Tab and the following Shift-Tab. Check the keyboard handle independently. The first probe found no corresponding accessibility node for the Clips and Blue Live panel roots. Give the existing focus owners named Group roles. Preserve tab order, key handlers and layout. Keep the direct field values separate from accessible names. A label alone cannot distinguish a populated editor from an empty one.

Use the Phase 350 study and constrained viewport. Exercise both editor and inspector strip overflow and the earlier Electron Edit Scratch Pad case. Check actual history clicks, the reopened text and which actions the buttons expose. GPUI's tree dump reports supported actions and omits the native disabled flag. Check unloaded preview controls without opening a file. The accessibility metadata is the only production change. No new dependencies, fixtures or licensing obligations.

## Phase 421 focus under zoom

Exercise project shortcuts from the Score canvas and Global Score editor while changing application zoom. Resize the nested Missing Audio decision with staged replacements. Verify focus, access names, content, button bounds and the safe Escape path. Reuse only the existing local fixtures and simulated GPUI harness. Native input, screen readers and high-density presentation remain separate.
