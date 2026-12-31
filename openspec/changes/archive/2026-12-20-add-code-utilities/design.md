## Context

Composers need access to reusable snippets, Csound text tools and interactive scripting without changing project history.

## Goals / Non-Goals

Add the FTable Converter and a guarded .csound7rc editor under Tools. Add a Code Repository Editor for the Electron SQLite tree. Protect the root and reject stale writes. Register the three project console panels and support explicit Java interpreter sessions where the configured runtime allows. Keep unavailable runtimes diagnosed. Exercise dismissal, stale file saves, malformed tables, repository persistence and interpreter isolation. Preserve unrelated workflows and execution boundaries.

## Electron UI reference

Compared `packages/blue-app/src/renderer/components/workbench/panels/repl-console/ReplConsolePanel.tsx`, `tools/FTableConverterModal.tsx`, `tools/CsoundRCEditorModal.tsx` and `code-repository/CodeRepositoryEditorModal.tsx`. The lower consoles have a status bar above a dark transcript, while the three Tools dialogs center over the workbench. Code Repository uses a left tree and a right editor. Compared captures of the dark macOS renderer at 2× using advanced.blue with two adjacent phrases at 1200 × 768 (100%) and 900 × 650 (120%). The Electron reference is the maintained source at 1f4bd3d7a.

## Decisions

Keep helper access inside native hosts with explicit project Java grants. Keep GPUI JavaScript execution disabled. Never use the Node library helper for these services. File saves require explicit action and optimistic concurrency checks. Do not execute configuration as part of viewing or editing it.

## Risks / Trade-offs

Guard commands by document and frame. Check dismissal, stale selections and saved state when changing layouts.

## Constitution and license review

The native host and Electron repository share the GPL-3.0-or-later v1 SQL contract in `packages/blue-app/src/main/code-repository/schema.ts`. The SQLite dependency stays outside the data model and WASM. Use [rusqlite 0.37.0](https://crates.io/crates/rusqlite/0.37.0) and [libsqlite3-sys 0.35.0](https://crates.io/crates/libsqlite3-sys/0.35.0) under MIT. Bundling public-domain SQLite 3.50.2 avoids a system SDK requirement on desktop platforms and gives one tested database version. Maintain the C build toolchain and review upstream updates with each release. Checked actual crate texts for the eight new packages. Include the MIT and Zlib licenses and source links in `rust/licenses/code-repository.txt` and stage in the app notices. No additional Node services. Existing explicit Java runtime terms still apply.
