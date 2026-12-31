# Design

## Context

Output already handles focused Copy, Select All and Clear. The engine log combines replaceable notices with a bounded, lossy UTF-8 tail.

## Goals / Non-Goals

Select and copy one stream at a time without disturbing other inputs, engine activity or project history. Keep existing toolbar commands and full-log Copy fallback.

## Electron UI reference

Reviewed `packages/blue-app/src/renderer/components/workbench/panels/output/OutputPanel.tsx` at dda3312a9. The paired isolated dark macOS renderer captures use 1200×768 at 100% and 900×650 at 120%, 2×. In the wide Sine assignment notice the blue highlight starts after “Some ” and ends after “Held notes” on the second line. The top row has a blue-engine tab and Clear at the right above 13/16 monospaced text. Keep GPUI's Body source, status and separate Project Messages view, Notice, Copy All and Clear buttons, Callout labels, existing disabled and focus cues and no extra icons. GPUI uses the application selection color and its own text layout for accurate hit testing.

## Decisions

Output owns one range and at most one drag. Bind the drag to a stream and window. Read byte positions from the painted layout and keep half-open UTF-8 ranges. Finish on release and cancel on stale content, view replacement or dismissal. Rebase the log by delivery identity and retained bytes. Keep status, diagnostics, syntax and project messages independently selectable and outside the engine Copy All scope. Route both shortcut and menu Copy through focused Output.

The in-window Edit menu captures a weak reference to the focused Output preview before normal dismissal. Copy addresses only that owner. Detached windows have no separate in-window menu, so check action dispatch and shortcuts there. Cancel live presses on pane hiding, blur, host changes, window closure and activation loss. Use the release point even without a preceding motion, but preserve the original range if content moved under a stationary pointer.

## Risks / Trade-offs

Repeated lines and notices defeat text searches. Check rollover, multibyte boundaries, mixed stream changes and fresh focus. Simulated clipboard tests cannot establish native platform behavior.

## Constitution and license review

Original GPL-3.0-or-later desktop work using existing GPUI APIs. Make the already-linked [unicode-segmentation 1.14.0](https://github.com/unicode-rs/unicode-segmentation/tree/35ee5c10a5ff119d9e9197a475bd27fbe260978f) a direct desktop dependency to keep combining marks and joined emoji intact. The standard library does not expose Unicode grapheme and word boundaries. The desktop retains the existing Apache-2.0 text and selects that option for this crate (Copyright 2012–2018 The Rust Project Developers). No new package, version, feature, inventory entry, build helper, Node service or native integration. No changes to grants, serialization or project mutations. The existing engine log remains authoritative.
