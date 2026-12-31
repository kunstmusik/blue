## Context

Python and JavaScript assignments can be retained but composers cannot create and edit them in Orchestra. The project must stay usable without the corresponding runtime.

## Goals / Non-Goals

Add each instrument from Orchestra. Edit source, comments, embedded UDOs and global code. Transfer standalone instruments and preserve source through history and save. Provide explicit Python testing within the existing Java authorization boundary.

## Electron UI reference

Compare packages/blue-app/src/renderer/components/workbench/panels/orchestra/PythonInstrumentEditor.tsx and JavaScriptInstrumentEditor.tsx at 09d6598da. Compare dark screenshots at 1200×768 at 100% and 900×650 at 120%, macOS 2×. Check the four inner tabs, comments, Python runtime status and Test, generated output and error presentation. JavaScript has no Test action.

## Decisions

Reuse the existing text patch, stable arrangement and opcode targets. Keep JavaScript execution outside GPUI. Bind a Python Test to the current project, assignment, editor content, request and frame. Use only an explicitly configured Java helper. A fresh worker evaluates one instrument and is retired on completion, cancellation or teardown. Do not compile the entire project or run on-load scripts to preview source.

## Risks / Trade-offs

Guard stale replies and preserve partial drafts and redo on failure. An unavailable helper must leave the source editable. Opening, selecting and changing source never authorize execution. Report the difference between a fresh preview and shared on-load globals.

## Constitution and license review

Use original implementations within the existing Rust and GPUI license scopes. Use Electron as the behavior and visual reference. Instrument starter strings follow Blue’s MIT TypeScript `python-instrument.ts` and `javascript-instrument.ts` at 09d6598da, under the existing blue-data licensing and attribution. No new third-party assets, dependencies, notices or distribution changes. Keep canonical XML, typed document history and independent portable and desktop builds.
