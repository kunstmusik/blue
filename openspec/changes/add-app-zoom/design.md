## Electron UI reference

Use the [Electron zoom specification](../../../specs/061-app-zooming/spec.md) at Blue revision `d88265794e336344e660acc28a00654d12b55b11` and check `packages/blue-app/src/{shared/app-zoom.ts,main/application-menu.ts,main/app-zoom-controller.ts}`. Preserve command and preference semantics in Rust. Chromium zoom factors and Electron storage are implementation details. No import of prior preferences is assumed.

For remaining acceptance, capture the same project in both apps at matched scale, zoom and window size using the keyboard and display cases in [the evidence](evidence.md). Physical display and latency results are still pending.

## Blue Live source at high zoom

The [existing comparison](../../../apps/blue/audit/control-boundaries.md)
covers idle Live Space at 100% and 120%. At 200%, preserve the grid,
the Callout caption and two Body lines of editable source. Let the bottom
inset shrink when the pane reaches its minimum, so scrolling to the end
can expose the caption and source together. The outer pane still owns
scrolling. No changes to the project, typing groups, playback, zoom
settings or dependencies. This is an original GPL-3.0-or-later fix to
the existing Rust layout.

## Context

The [locked dependencies](../../../apps/blue/Cargo.lock) include gpui-kit 1.0.0 with default gpui-pre. The locked gpui 0.3.0 `src/window.rs` setter only assigns the window rem size. In gpui-component 1.0.0 `src/root.rs`, WindowStateHost::prepare writes it again from the theme font size. An override applied only once is overwritten during the next preparation. In `src/theme/mod.rs`, Theme::update synchronizes base tokens and requests a refresh across windows. GPUI `src/app.rs` queues that refresh. Measure completion at layout and paint. The pinned theme starts at 16 px for the UI and 13 px for monospace. Capture the active theme's actual values, including user overrides. GPUI's display scale override is test-only and device scale remains the platform's responsibility.

## Decisions

- Own a validated percentage in the app, restore before creating windows and dispatch one action per menu or shortcut activation. Serialize preference writes in command order, report failures without reverting and finish pending saves on normal exit. Closing a window cannot discard global state.
- Use the [Phase 6 rem geometry and hit tests](../../specs/project-editing/evidence.md#verification) as the baseline for layout and typography for scalable content. Derive effective theme sizes from unscaled settings after theme initialization and each theme change. Apply through Theme::update, including any separately consumed mono and typography sizes. Actual Size restores the current unscaled theme exactly. Never multiply a previous result. Every content window needs the same root preparation path.
- GPUI `src/geometry.rs` resolves rem lengths against the window baseline while absolute pixels stay fixed. Audit shell text, dock constraints, kit internals, icons, overlays and custom drawing. Use a shared conversion from design units for pixel-only APIs. Start in `src/workbench.rs` (toolbar, pane text and dock sizes), `src/editor.rs` (font and status strip), `src/project.rs` (fields) and `src/panels.rs` (engine output). Leave device hairlines and host window geometry explicit. Avoid scaling resolved bounds twice. Recompute cached text, scroll, paint and pointer geometry together, cancelling stale drags before relayout. Use wrapping, overflow and scrolling to preserve keyboard access.
- Keep code editor, piano roll and timeline magnification as independent inputs to layout. Verify with real shell controls and test fixtures in Phase 6.5. Require each subsequent production surface to repeat the same checks when introduced.

The workbench registers Java Blue’s Roboto faces. Preserve the [font and geometry checks](../../specs/desktop-workbench/evidence.md) at every zoom level. Keep the authored family, style bits and size in the document. Scale the resolved display geometry once. The UI readability floor applies only to application text.

## Risks and verification

Kit defaults may retain fixed sizes even after theme changes. Inspect measured bounds and pointer targets after repeated frames and theme switches. If necessary adapt affected controls locally. Verify native shortcut handling, keyboard focus and mixed display scales on supported desktops. Source inspection alone cannot establish platform behavior.

## Constitution and license review

Zoom lives in program settings. Window and input state stay disposable. No XML, script, history or engine changes. The design uses behavior from the existing Blue specification and published APIs. Recheck dependency notices before changing the locked toolkit. Run `pnpm rust:ui:test` plus the recorded manual checks.
