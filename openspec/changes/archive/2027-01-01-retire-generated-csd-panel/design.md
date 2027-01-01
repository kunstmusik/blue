## Context and decisions

Remove the generated project tab and its Window action, lazy source editor and dock observers. Keep standalone source, compilation, Project History, playback and the permission-gated modal inspection lifecycle independent. Focus Score in editable layouts and Project Properties in read-only layouts. Show load failures in the properties area when properties cannot be loaded. Preserve warnings and generation diagnostics. Ignore the old GeneratedCsd identifier during layout restore, retaining surviving tabs and falling back to Project Properties for the oldest preview layouts. Never write a replacement project or grant script access on open.

Keep the three opt-in edit benchmarks and measure command and frame time without a pane. Compare new samples only with equivalent historical hidden-tab cases. A modal blocks editing.

## Electron UI reference

The historical reference is packages/blue-app/src/renderer/components/workbench/panels/GeneratedCsdModal.tsx at f993fd332. Phase 130 in desktop-workbench/evidence.md records matched Electron and GPUI sine project screenshots on macOS at 2×, 1200×768 at 100% and 900×650 at 120%. The dark centered dialog occupies 80% of the viewport, with title, X control and numbered read-only source. Reuse that comparison and the existing Kit dialog, keyboard dismissal, focus and typography. The supplied macOS capture of manual-check.blue shows the extra tab beside Project Properties. The CLI read-only layout is specific to Blue Rust. Reuse its existing properties controls, disabled states and Body text. No new controls, assets or zoom rules.

## Constitution and license review

Original Rust changes within the GPL-3.0-or-later desktop and existing test tooling. No code or assets copied from Electron, new dependencies, Node helpers, platform services, inventory or distribution changes. No change to XML, host execution, saves or permission checks. The existing inspection owns cancellation, stale results and permission revocation. Verify readiness on macOS and track any untested platform differences.
