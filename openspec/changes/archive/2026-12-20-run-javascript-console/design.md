## Context

The registered JavaScript console lacks an interpreter.

## Goals / Non-Goals

Evaluate one command at a time in an isolated project console and support reset. Drop state on loss of grant and ignore late responses without affecting compilation.

## Electron UI reference

At 7f3279240 compare packages/blue-app/src/renderer/components/workbench/panels/repl-console/ReplConsolePanel.tsx with the saved macOS Electron captures at 1200×768 and 900×650, 2× display, 100% and 120% zoom. Match the dark output, prompt and reset controls. Keep an explicit grant diagnostic for untrusted projects.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

State — When the user evaluates two commands in one authorized console, the second command can read the first command’s definitions.

Reset — When the user resets during evaluation, the previous session cannot publish further results or share bindings with the new session.

## Constitution and license review

Original GPL-3.0-or-later host and desktop changes. Enable the native host’s existing pinned rquickjs 0.15.0 feature, including QuickJS-NG, in the desktop build. Ship both MIT notices from rust/licenses and verify the resolved dependency inventory. No Node dependency, helper operation or new service. Principle IV changes with explicit project-owner approval.
