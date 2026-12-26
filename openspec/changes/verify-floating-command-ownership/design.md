## Scope and ownership

Extend apps/blue-gpui/src/workbench/docking_test.rs with two project windows and the 212a panel matrix.

For each eligible panel compare return edge, index, active tab and group size across float, dock and restart. Record nonmovable policies separately. Use real native dialogs on disposable files for prompt checks. Simulated picker replies cover routing only.

## Electron UI reference

At 8e9a90310 inspect packages/blue-app/src/renderer/components/workbench/WorkbenchShell.tsx. Start from the Phase 178 visual audit. Its captures establish panel layout, leaving these interactions unverified. Before changes capture the running Electron states in tasks.md in a disposable profile. Use dark mode on macOS at 2×, 1200×768 at 100% and 900×650 at 120%. Record actual viewport, platform, control order, icon, size, typography, focus, disabled state and differences against DESIGN.md and docs/typography.md.

Compare selected dock tabs before and after floating, native frame title, prompt parent, restored focus and final dock geometry.

## Constitution and license review

Original GPL-3.0-or-later verification within Blue. Preserve fixture provenance and existing notices under LICENSING.md. No new runtime, build or packaging dependencies, native integration, Node requirement, bundled assets or helper operations. Preserve Principle IV. Hosts own grants and execution, GPUI Project Play uses a committed snapshot and its private qualified server. Keep standalone execution separate.
