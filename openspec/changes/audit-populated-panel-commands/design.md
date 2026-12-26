## Scope and ownership

Join packages/blue-app/src/shared/workbench-menu.ts to the GPUI workbench registry and extend openspec/specs/desktop-workbench/visual-audit.md.

Use the same project, selection and local service fixtures in both apps. Run center editors, auxiliary panels and tools in separate batches. Record empty, gated or unsupported states explicitly. Never substitute a service login or grant to fill a panel.

Set BLUE_VERIFY_USER_DATA_PATH and BLUE_LIBRARY_LEGACY to separate fresh temporary directories. Use synthetic accounts and no production services.

## Electron UI reference

At 8e9a90310 inspect packages/blue-app/src/main/application-menu.ts. Start from the Phase 178 visual audit. Its captures establish panel layout, leaving these interactions unverified. Before changes capture the running Electron states in tasks.md in a disposable profile. Use dark mode on macOS at 2×, 1200×768 at 100% and 900×650 at 120%. Record actual viewport, platform, control order, icon, size, typography, focus, disabled state and differences against DESIGN.md and docs/typography.md.

Capture Window before reveal, the active menu checkmark and focus destination after reveal, including an overflowed constrained menu. Cross-check shared/workbench-menu.ts.

## Constitution and license review

Original GPL-3.0-or-later verification within Blue. Preserve fixture provenance and existing notices under LICENSING.md. No new runtime, build or packaging dependencies, native integration, Node requirement, bundled assets or helper operations. Preserve Principle IV. Hosts own grants and execution, GPUI Project Play uses a committed snapshot and its private qualified server. Keep standalone execution separate.
