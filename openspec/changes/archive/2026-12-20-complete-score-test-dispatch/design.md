## Context

Some score families with an Electron Test action still have no reachable command or shortcut in the Rust editor.

## Goals / Non-Goals

Expose the applicable editor Test controls and route the selected draft through isolated note generation or an explicit runtime diagnostic. Preserve the Tracker Tie binding, local timing, private voice allocation, and cancellation on a target change. Do not execute external commands.

## Electron UI reference

At f5795cf55 compare packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/PolyObjectScoreObjectEditor.tsx, MachineEditor.tsx and JMaskEditor.tsx. Use the Electron captures at 1200×768 and 900×650, macOS 2× and 100/120% zoom. Keep the dark Test toolbar, object-specific actions, compact child rows and numbered preview. Retain an isolated detached draft in GPUI.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Local result — When a supported object is tested, the selected notes appear in Generated Score without changing history or starting playback.

Unavailable runtime — When a command requires an ungranted service, an explicit diagnostic replaces any stale output without executing the command.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
