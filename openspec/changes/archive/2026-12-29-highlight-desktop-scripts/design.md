# Design

## Context

The desktop lockfile contains Tree-sitter JSON and Csound. Score, Python processor and library drafts already check Kit's registry and fall back to plain text.

## Goals / Non-Goals

Color typed script source as authors edit. Preserve buffer ownership, Csound services and grant boundaries. No interpreter, new script types or code validation.

## Electron UI reference

Reviewed `packages/blue-app/src/renderer/components/workbench/panels/editors/csound-editor-language.ts`, sibling `score-object/editors/{CodeBackedScoreObjectEditor,MachineEditor,ExternalScoreObjectEditor}.tsx`, `orchestra/{JavaScriptInstrumentEditor,PythonInstrumentEditor}.tsx` and `repl-console/ReplConsolePanel.tsx` at dda3312a9. Retained [desktop capture observations](../../specs/desktop-workbench/evidence.md) include de8c8f666 instrument projects and adjacent script placements at 1200×768/100% and 900×650/120%, dark macOS 2×. Score shows Process on Load and Test above source. Instrument headers and four tabs separate source from Comments. Keep existing control sizes, icons, focus cues, disabled actions, Body 13/16 regular monospaced source, Python gutter and unnumbered JavaScript instrument. Color that JavaScript body even though Electron uses a plain textarea, for consistency across script sources. Fresh matched comparisons remain pending.

## Decisions

Enable only Kit's two language features. Kit owns incremental parsing and theme mapping in each editor. Resolve language from the bound field, never by sniffing user text. Preserve plain console input like Electron because Kit's auto-growing textarea owns history and Shift+Enter. Switching that input to a code editor would change submission and focus behavior. Leave transcripts plain. The model already normalizes an absent External syntaxType to Python. Respect that default and keep explicit unrecognized values plain. An editable library syntax field updates the highlighter on the same source entity. The subscription belongs to the draft and is released with it. Use command-free, permission-free presentation in docked and detached frames.

## Risks / Trade-offs

Exercise stale grammar after switching Machine mode or cells, incomplete source and multibyte edits. Keep Csound completion and snippet eligibility limited to relevant fields. Test actual foreground spans and editor bindings separately.

## Constitution and license review

Original GPL-3.0-or-later desktop work. No portable serialization, history, runtime grants, Node, service or helper changes. Kit's existing C build path compiles two additional grammars. [JavaScript 0.23.1](https://github.com/tree-sitter/tree-sitter-javascript/tree/3a837b6f3658ca3618f2022f8707e29739c91364) and [Python 0.23.6](https://github.com/tree-sitter/tree-sitter-python/tree/bffb65a8cfe4e46290331dfef0dbf0ef3679de11) include JS locals and Python highlights under MIT. Preserve both upstream license texts in desktop notices. [Kit component 1.2.0](https://github.com/longbridge/gpui-kit/tree/418ca9386eed10fc33e1d2bf778fb987180366b5/crates/component/src/highlighter) supplies its JavaScript highlight and injection queries under Apache-2.0. Keep Kit attribution and the existing Apache license. These terms are compatible with the desktop GPLv3 distribution. Review lockfile, desktop inventory and staged notices before delivery.
