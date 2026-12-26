## Scope and ownership

Extend apps/blue-gpui/src/workbench/files_test.rs around ProjectFile in apps/blue-gpui/src/project/file.rs.

Use disposable files and deterministic barriers around staging and publication. Preserve the final disk conflict comparison and commit-before-conflict semantics. Distinguish pending text from committed unsaved changes. Use independent windows or a controlled external writer if duplicate opens are prevented.

## Electron UI reference

At 8e9a90310 inspect packages/blue-app/src/main/application-menu.ts. Start from the Phase 178 visual audit. Its captures establish panel layout, leaving these interactions unverified. Before changes capture the running Electron states in tasks.md in a disposable profile. Use dark mode on macOS at 2×, 1200×768 at 100% and 900×650 at 120%. Record actual viewport, platform, control order, icon, size, typography, focus, disabled state and differences against DESIGN.md and docs/typography.md.

Capture dirty title, conflict prompt, draft after cancellation and clean title after recovery. Document any missing conflict UI in Electron.

## Constitution and license review

Original GPL-3.0-or-later verification within Blue. Preserve fixture provenance and existing notices under LICENSING.md. No new runtime, build or packaging dependencies, native integration, Node requirement, bundled assets or helper operations. Preserve Principle IV. Hosts own grants and execution, GPUI Project Play uses a committed snapshot and its private qualified server. Keep standalone execution separate.
