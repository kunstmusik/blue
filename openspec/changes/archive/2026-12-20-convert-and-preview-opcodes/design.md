# Phase 78 — Convert and preview project UDOs

## Context

Use the existing project list and typed operation. Compare generated text and conversions against `packages/blue-data/src/opcodes/udo-utilities.ts` and OpcodeDefinition.generateCode. Reuse the model formatter for the preview.

## Electron UI reference

At `5c9321622` inspected `packages/blue-app/src/renderer/components/workbench/panels/udo/UdoEditor.tsx`, udo-snapshot-utils.ts and matching running Electron captures on the unchanged project-udos.blue study. Dark macOS at 2×, 1200×768 and 100%, 900×650 and 120%. After the name comes a Style select with chevron, then a blue play triangle and Test Opcode. The Modern declaration opens in a dark centered dialog measuring 80% of the viewport in both directions. Its User-Defined Opcode title and close glyph sit above a numbered Csound editor. The underlying form remains dimmed. Keep this layout in a floating host too.

## Decisions

Change style through one validated document edit with a reversible replacement. Check selected key, session, revision and pending values. Preserve comments, empty signatures and overloads. Keep unsupported defaults, comment-bearing or ambiguous xin statements intact and explain why conversion cannot proceed. Compare both accepted directions to TypeScript. Avoid its lossy conversions. Test Opcode displays only the selected definition, including unapplied edits, without submitting it, cancelling playback or launching a process. Dismissal returns to the same owner. Keep draft and modal state local.

## Risks / Trade-offs

Misreading xin inside strings, comments or variable names can drop authored lines. Require unambiguous inputs and diagnose malformed declarations. Compare generated XML, body whitespace and CSD independently. Validate pending drafts, IME, history branching, stale selections, detached frames, Escape and playback.

## Constitution and license review

Original GPL-3.0-or-later implementation under existing component terms. Electron and MIT data code serve as behavioral references. No new dependencies, file formats, assets, grants or notice changes.
