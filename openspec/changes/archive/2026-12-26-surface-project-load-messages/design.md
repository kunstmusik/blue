# Design

## Context

ProjectSession retains formatted load diagnostics followed by replaceable generation diagnostics. A successful load establishes the boundary. Output previously displayed both inline but copied only engine text.

## Goals / Non-Goals

Expose compatibility results without prompting, changing document history, or interrupting playback. Preserve existing error handling for unreadable or invalid documents. Other Project Messages producers such as Clips checks are outside this change.

## Decisions

- Use the committed editor's successful warning prefix. Keep failed loads and generation errors on their existing path. Derive warning state from the owner on publication. Avoid asynchronous delivery and global storage.
- Give the owning project a persistent View Messages action with the warning count. Reserve its 28 logical pixels below the transport in both dock sizing and rail layout. Scale with application zoom. Reveal Output only on request. Ignore actions for replaced documents. Keep the notification independent of modal recovery, temporary CSD and missing media work.
- Within Output switch between the existing engine log and wrapped Project Messages when warnings exist. Keep independent scroll and copy state. Engine Clear cannot erase warnings. Preserve log selection and follow behavior across switches. Reset the warning view on document replacement.

## Risks / Trade-offs

A hidden Output can obscure urgent engine notices. Retain the existing engine reveal path for errors. A long XML path must stay readable at increased zoom and copy exactly.

## Electron UI reference

At 8f5f621d0, packages/blue-app/src/renderer/hooks/use-ipc-listeners.ts displays a warning toast with count and View messages. packages/blue-app/src/renderer/components/workbench/panels/output/OutputPanel.tsx wraps Project Messages. The retained Electron screenshot from the Phase 178 refresh (small-offline-2GgSku/OutputTopComponent.png, sine project, dark macOS, 900 × 650 at 2× and 120% zoom) shows an empty bottom slideout with Output, pin and close, then italic No output. It does not exercise a migration. Keep Rust's existing engine status, Copy All and Clear, use a persistent warning action instead of a timed toast and reuse existing dock chrome and focus styles. Use Body for messages and compact Callout buttons at the existing Output toolbar size, no added icons. Omit warning controls for clean loads. Check populated and clean views at 100% and constrained 120% zoom.

## Constitution and license review

Original GPL-3.0-or-later desktop code. No new runtime, build or packaging dependencies, Node requirements, helpers, platform bindings, assets, inventory or notice changes. Reuse GPUI focus and clipboard on all desktop platforms. No model, file, permission or playback changes.
