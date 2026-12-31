## Context

Standalone opcode editing needs the same style changes as the Electron library editor.

## Goals / Non-Goals

Allow conversion between Classic and Modern syntax in the library draft and derive recursive completion from that draft alone. Exercise invalid signatures, changed draft text, save, reopen, revert, stale replies and independence from the open project.

## Electron UI reference

Use packages/blue-app/src/renderer/components/libraries/editors/UdoLibraryEditor.tsx at 93bbd2bc3. The Phase 84 library editor baseline shows the detached source editor and Save and Revert. Match the existing style selector and tabs. Compare dark macOS screenshots at 1200×768 at 100% zoom and 900×650 at 120% zoom on a 2× display. Record differences and distinguish native focus checks from headless behavior.

## Decisions

Reuse the conservative converter in blue-data and the existing detached draft. No helper operation or schema changes.

## Risks / Trade-offs

Convert in a draft — When a valid signature changes style, the converted source stays in the draft until explicit Save.

Invalid conversion — When conversion would lose a signature or body, the previous style and draft stay available.

Isolated completion — When a project also contains declarations, only the detached library declaration supplies the local UDO context.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
