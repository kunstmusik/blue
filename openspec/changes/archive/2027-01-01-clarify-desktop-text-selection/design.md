## Context

On macOS the selected author appeared around #142250 on a #0A0F1A field, about 1.25:1 contrast. Steven selected mockup A for the Rust desktop.

## Electron UI reference

At f908f5dff, `packages/blue-app/src/renderer/components/settings/ProjectDefaultsSettings.tsx` starts Project Defaults with the Default Author text field, Mixer Enabled and Default Layer Group. The isolated dark Settings captures at 1200 × 900 and 900 × 768 on macOS at 100% zoom and 2× scale show the empty field and the browser’s muted blue selection over a draft author name. No project is open. Keep the Rust Body type, 30-unit field, 10-unit inset, focus ring, disabled state, icons and order. Use the approved opaque highlight in place of platform-dependent selection.

## Goals / Non-Goals

Cover editable and read-only desktop text, leaving authored colors, selected objects, menus, rows and native OS sheets alone.

## Decisions

Kit owns focus, byte ranges, composition, clipboard and editing. Give the theme a text-specific fill. Kit paints its selection beneath shaped glyphs. Use its presentation decorations for foreground only, with no change to text or history. Keep the Output view's existing byte-range projection.

Bind foreground changes to the input lifetime and follow active selections to detached windows. Remove focus listeners when the range collapses. Keep Find matches in a separate layer because Kit uses the selection fill for those too. In Markdown help, map selected source to rendered text after paint and keep only a weak reference to the view in the deferred callback.

GPUI 0.3 dispatches queued creation callbacks through the originating window. Closing that window in the same update can otherwise panic before Blue receives the callback. The selection and opcode scanner hooks share a lifecycle helper. On a close it drops the creation observers and defers their renewal until queued creation effects drain. A later close supersedes that restart. Existing editors retain their subscriptions.

Each Kit root watches active focus changes. After render it checks that the root and focused control are still current and attaches any missing selection and opcode observers to the focused input. This recovers inputs created in surviving windows while the creation observers were paused. Each hook registers once per entity and drops its registration on release. Cache the weak focus handle for non-text controls too so that redraws with unchanged focus skip the lookup.

## Risks / Trade-offs

Check stale decorations on collapse, replacement, composition and blur. Never reveal masked text. Check selected source against syntax colors. Inspect macOS captures and keep Windows and Linux native checks distinct.

## Constitution and license review

Original GPL-3.0-or-later Blue desktop work. No new runtime, build or packaging dependencies, helpers, services, assets or notice changes. The existing isolated renderer audit is test tooling. No changes to serialization, audio, permissions or project ownership.
