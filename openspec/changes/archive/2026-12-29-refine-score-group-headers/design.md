# Design

## Context

A default single Sound group may have no heading. Other root groups and nested PolyObjects share the append spacer. The group processor shortcut currently competes with that spacer.

## Electron UI reference

At dda3312a9, `packages/blue-app/src/renderer/components/workbench/panels/ScorePanel.tsx` renders Sound or Pattern layer rows then a 36-unit spacer with a 14-unit plus, a PolyObject processor N and a context menu. Hover lightens the surface and reveals the controls. The theme in `packages/blue-app/src/renderer/styles/index.css` defines muted #9aa8c2 and divider #2a2a2a. The retained Phase 235 Electron capture (macOS dark, 2×, sine project, 1200×768 at 100%, resting Score) shows Root, Layer 1 with swatch and M/S/N/A, a blank spacer and dark canvas alongside. Electron lacks the named banner. Its Score Manager provides the closest group editing reference.

## Goals / Non-Goals

Keep names readable, preserve exact group ownership and separate rename, chain and append targets. Retain the existing manager workflow and typed history. Do not change layer controls, model or playback.

## Decisions

- Keep the Rust heading for named groups, multiple groups and populated chains. Show only the Sound name or a readable fallback in muted Callout 12/15 on a dark 22-unit row. Truncate the label before the 20-unit N button. Keep the opposite band canvas-colored. Keep Pattern and Track identification.
- Double-click the Sound label to open the existing manager with that stable group selected, visible and editing. Check frame, revision, mode, generation and path before opening. Manager owns focus, composition, Escape, validation and one typed rename via Enter. Existing group menu remains available.
- Reuse the independently enabled N control and its populated mark on visible Sound and Pattern headings. Keep hidden default access in Root and nested controls in their own breadcrumbs. No group N for Tracks.
- Use matching 20-unit spacers to save vertical room. Hover reveals just the centered plus, preserving the resting dark background. Keep the header context menu and double-click append independent from blank selection on the canvas.

## Risks / Trade-offs

Identical names and scrolling can hide incorrect targeting. Exercise selection by key after scrolling, repeat names, cancellation, savepoint undo/redo, zoom, processor ownership and downstream row alignment. Check protected modes and nested paths. Matched captures and physical input remain separate from headless checks.

## Constitution and license review

Original GPUI changes within Blue's GPL-3.0-or-later desktop scope. Electron is a visual and behavioral reference. No new runtime, build or packaging dependencies, Node helpers, services, assets, licenses, inventories or notices. Existing ProjectHistory, host authority, execution and serialization boundaries remain intact.
